//! EPUB package metadata, spine order and local ZIP resources. A member name
//! is always an archive key, never a path passed to the operating system.
use super::{
    artwork, attr, decode, first, flow::Flow, href, plain, tag, xml, Extracted, File, HashMap,
    Mode, Node, Path, Read, MAX_BOOK, MIB,
};
use percent_encoding::percent_decode_str;
use std::io::{BufReader, Seek};
use zip::ZipArchive;

fn safe(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 4096
        && !name.starts_with('/')
        && !name.contains(['\\', ':'])
        && !name.chars().any(char::is_control)
        && !name.split('/').any(|part| part == "..")
}

/// Resolve in the package namespace only. Decode before checking traversal;
/// EPUB frequently uses ../Images relative to an XHTML or OPF directory.
pub(super) fn reference(base: &str, raw: &str) -> Option<String> {
    if raw.len() > 4096 {
        return None;
    }
    let (path, id) = raw.split_once('#').unwrap_or((raw, ""));
    let path = percent_decode_str(path.split('?').next()?)
        .decode_utf8()
        .ok()?;
    let id = percent_decode_str(id).decode_utf8().ok()?;
    let mut name = if path.is_empty() {
        base.to_owned()
    } else {
        if path.starts_with('/') {
            return None;
        }
        let mut parts: Vec<_> = base.split('/').collect();
        parts.pop();
        for part in path.split('/') {
            match part {
                "" | "." => (),
                ".." => {
                    parts.pop()?;
                }
                _ => parts.push(part),
            }
        }
        let name = parts.join("/");
        if !safe(&name) {
            return None;
        }
        name
    };
    if !id.is_empty() {
        name.push('#');
        name.push_str(&id);
    }
    Some(name)
}

fn resource(base: &str, src: &str) -> Result<String, String> {
    let name = reference(base, src).ok_or("Недопустимый путь к ресурсу EPUB")?;
    Ok(name.split('#').next().unwrap_or_default().into())
}

fn archive<R: Read + Seek>(mut input: R, max_entries: usize) -> Result<ZipArchive<R>, String> {
    let bytes = input
        .seek(std::io::SeekFrom::End(0))
        .map_err(|e| e.to_string())?;
    if bytes > 512 * MIB as u64 {
        return Err("ZIP больше 512 МБ".into());
    }
    let zip = ZipArchive::new(input).map_err(|e| format!("Не удалось прочитать ZIP · {e}"))?;
    if zip.len() > max_entries {
        return Err("В ZIP слишком много файлов".into());
    }
    Ok(zip)
}

fn entry<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    name: &str,
    limit: usize,
) -> Result<Vec<u8>, String> {
    if !safe(name) {
        return Err("Небезопасный путь в архиве".into());
    }
    let item = zip
        .by_name(name)
        .map_err(|e| format!("Не удалось открыть файл ZIP · {e}"))?;
    let size = item.size();
    if !item.is_file()
        || item.encrypted()
        || size > limit as u64
        || item.compressed_size() > (limit + MIB) as u64
    {
        return Err("Недоступный или слишком большой файл в ZIP".into());
    }
    let mut bytes = Vec::new();
    item.take(size + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Ошибка чтения ZIP · {e}"))?;
    if bytes.len() as u64 != size {
        return Err("Неверный размер файла в ZIP".into());
    }
    Ok(bytes)
}

fn collection(path: &Path) -> Result<ZipArchive<BufReader<File>>, String> {
    archive(
        BufReader::new(File::open(path).map_err(|e| e.to_string())?),
        5000,
    )
}

fn book_name(name: &str) -> bool {
    let ext = Path::new(name)
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    safe(name)
        && name.chars().count() <= 1024
        && matches!(
            ext.as_str(),
            "fb2" | "epub" | "txt" | "md" | "markdown" | "pdf" | "cbz" | "cbr"
        )
}

/// List a .fb2.zip or mixed collection without opening members.
pub fn book_members(path: &Path) -> Result<Vec<String>, String> {
    let mut zip = collection(path)?;
    let mut names = vec![];
    let mut total = 0;
    for i in 0..zip.len() {
        let item = zip.by_index_raw(i).map_err(|e| e.to_string())?;
        if !book_name(item.name())
            || !item.is_file()
            || item.encrypted()
            || item.size() > MAX_BOOK as u64
        {
            continue;
        }
        total += item.size();
        if names.len() >= 256 || total > 512 * MIB as u64 {
            return Err("В ZIP больше 256 книг или 512 МБ данных".into());
        }
        names.push(item.name().to_owned());
    }
    names.sort();
    Ok(names)
}

pub fn read_member(path: &Path, name: &str) -> Result<Vec<u8>, String> {
    if !book_name(name) {
        return Err("Недопустимое имя книги в ZIP".into());
    }
    entry(&mut collection(path)?, name, MAX_BOOK)
}

pub(super) fn read(source: File, mode: Mode) -> Result<Extracted, String> {
    package(BufReader::new(source), mode)
}

pub(super) fn package<R: Read + Seek>(input: R, mode: Mode) -> Result<Extracted, String> {
    let mut zip = archive(input, 16_000)?;
    let container = decode(entry(&mut zip, "META-INF/container.xml", MIB)?)?;
    let manifest = xml(&container)?;
    let base = manifest
        .descendants()
        .find(|&n| tag(n) == "rootfile")
        .and_then(|n| n.attribute("full-path"))
        .ok_or("Не указан пакет EPUB")?;
    let opf = decode(entry(&mut zip, base, 4 * MIB)?)?;
    let package = xml(&opf)?;
    let root = package.root_element();
    let mut book = Extracted {
        title: first(root, "title", 300),
        author: first(root, "creator", 300),
        language: first(root, "language", 80),
        publisher: first(root, "publisher", 300),
        year: first(root, "date", 32)
            .split('-')
            .next()
            .unwrap_or_default()
            .into(),
        description: first(root, "description", 4000),
        ..Default::default()
    };
    let mut items = HashMap::new();
    let mut cover_id = None;
    let mut cover_image = None;
    for n in root.descendants().filter(Node::is_element) {
        match tag(n) {
            "meta" => {
                match n.attribute("name") {
                    Some("cover") => cover_id = n.attribute("content"),
                    Some("calibre:series") => book.series = attr(n, "content", 300),
                    Some("calibre:series_index") => book.number = attr(n, "content", 32),
                    _ => (),
                }
                match n.attribute("property") {
                    Some("belongs-to-collection") => book.series = plain(n, 300),
                    Some("group-position") => book.number = plain(n, 32),
                    _ => (),
                }
            }
            "item" if !href(n).is_empty() => {
                if let Some(id) = n.attribute("id") {
                    items.insert(id, n);
                }
                if n.attribute("properties")
                    .is_some_and(|s| s.split_whitespace().any(|v| v == "cover-image"))
                {
                    cover_image = Some(n);
                }
            }
            _ => (),
        }
    }
    if let Some(item) = cover_image.or_else(|| cover_id.and_then(|id| items.get(id).copied())) {
        book.cover = resource(base, href(item))
            .ok()
            .and_then(|name| entry(&mut zip, &name, 12 * MIB).ok())
            .and_then(artwork::cover);
    }
    if mode == Mode::Metadata {
        return Ok(book);
    }
    let mut flow = Flow::new(&mut book, mode);
    let mut remaining = MAX_BOOK;
    let mut chapters = 0;
    for n in root.descendants().filter(|&n| tag(n) == "itemref") {
        let Some(&item) = n.attribute("idref").and_then(|id| items.get(id)) else {
            continue;
        };
        if !matches!(
            item.attribute("media-type"),
            Some("application/xhtml+xml" | "text/html")
        ) {
            continue;
        }
        chapters += 1;
        if chapters > 3000 {
            return Err("Слишком много разделов EPUB".into());
        }
        let name = resource(base, href(item))?;
        let data = entry(&mut zip, &name, remaining.min(8 * MIB))?;
        remaining -= data.len();
        let chapter = decode(data)?;
        let doc = xml(&chapter)?;
        flow.section(doc.root_element(), &name, &mut |src, limit| {
            let key = resource(&name, src).ok()?;
            entry(&mut zip, &key, limit).ok()
        })?;
    }
    Ok(book)
}
