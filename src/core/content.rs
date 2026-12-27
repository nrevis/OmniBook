//! One canonical UTF-8 byte stream and chapter map for both readers.
use super::*;
use std::io::Read;

const TEXT_LIMIT: usize = 16 * 1024 * 1024;

fn decode_text(bytes: Vec<u8>, txt: bool) -> Result<String, String> {
    // A single-byte codec can turn almost any file into nominal text. Keep
    // UTF-8 authoritative, reject binary input and never guess for Markdown.
    if bytes
        .iter()
        .any(|b| b.is_ascii_control() && !matches!(*b, b'\t' | b'\r' | b'\n' | 12))
    {
        return Err("Файл содержит двоичные данные".into());
    }
    let bad = match String::from_utf8(bytes) {
        Ok(text) => return Ok(text),
        Err(_) if !txt => return Err("Для Markdown нужен текст UTF-8".into()),
        Err(e) => e,
    };
    let bytes = bad.as_bytes();
    let invalid = "Не удалось распознать TXT. Сохраните книгу в UTF-8";
    if bytes.starts_with(b"\xef\xbb\xbf")
        || bytes.starts_with(b"\xff\xfe")
        || bytes.starts_with(b"\xfe\xff")
        || bytes.contains(&0x98)
    {
        return Err(invalid.into());
    }
    let cyrillic = |c: char| ('\u{0400}'..='\u{04ff}').contains(&c) && c.is_alphabetic();
    // Do not reinterpret a UTF-8 Russian book because of a damaged byte.
    let prefix = &bytes[..bad.utf8_error().valid_up_to()];
    if std::str::from_utf8(prefix)
        .is_ok_and(|s| s.chars().filter(|&c| cyrillic(c)).take(2).count() == 2)
    {
        return Err(invalid.into());
    }
    let text = encoding_rs::WINDOWS_1251
        .decode_without_bom_handling_and_without_replacement(bytes)
        .ok_or(invalid)?;
    let word = text.split(|c| !cyrillic(c)).any(|part| {
        let Some(first) = part.chars().next() else {
            return false;
        };
        part.chars().any(|c| c != first)
            && part.contains([
                'а', 'е', 'ё', 'и', 'о', 'у', 'ы', 'э', 'ю', 'я', 'і', 'ї', 'є', 'ў', 'А', 'Е',
                'Ё', 'И', 'О', 'У', 'Ы', 'Э', 'Ю', 'Я', 'І', 'Ї', 'Є', 'Ў',
            ])
    });
    if !word {
        return Err(invalid.into());
    }
    Ok(text.into_owned())
}
#[derive(Default)]
pub struct ContentText {
    pub body: String,
    pub chapters: Vec<(String, usize)>,
    pub links: Vec<(usize, String, usize)>,
    // Source paragraph indices become UTF-8 byte offsets, just like chapters.
    pub blocks: Vec<(usize, String)>,
    pub images: Vec<(usize, String, String)>,
    pub info: Info,
}
pub fn read(
    b: &Book,
    file: &Path,
    dir: &Path,
    cached_pdf: impl FnOnce(&Path) -> Option<Data>,
) -> Result<ContentText, String> {
    read_with_media(b, file, dir, cached_pdf, false)
}

pub fn read_with_media(
    b: &Book,
    file: &Path,
    dir: &Path,
    cached_pdf: impl FnOnce(&Path) -> Option<Data>,
    illustrations: bool,
) -> Result<ContentText, String> {
    let mut d = ContentText::default();
    if b.only_text() {
        let mut bytes = Vec::new();
        fs::File::open(file)
            .and_then(|f| f.take(TEXT_LIMIT as u64 + 1).read_to_end(&mut bytes))
            .map_err(|e| format!("Не удалось прочитать книгу · {e}"))?;
        if bytes.len() > TEXT_LIMIT {
            return Err("Текст больше 16 МБ".into());
        }
        let s = decode_text(bytes, b.format() == "txt")?;
        // Keep persisted positions in the same canonical UTF-8 stream for
        // Windows, classic Mac and Unix line endings.
        let s = if s.contains('\r') {
            s.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            s
        };
        for raw in s.lines() {
            let t = raw.trim_start_matches('\u{feff}');
            let lower = t.chars().take(24).collect::<String>().to_lowercase();
            let heading = t.starts_with('#')
                || ["глава ", "часть ", "chapter ", "part ", "пролог", "эпилог"]
                    .iter()
                    .any(|prefix| lower.starts_with(prefix));
            let line = omni_markdown::clean_chat_marks(t);
            if heading {
                d.chapters.push((
                    line.trim_start_matches('#')
                        .trim()
                        .chars()
                        .take(140)
                        .collect(),
                    d.body.len(),
                ))
            }
            d.body.push_str(&line);
            d.body.push('\n');
        }
    } else {
        let data = match b.format().as_str() {
            "pdf" => match cached_pdf(file) {
                Some(index) => index,
                None => helper(b, "text", dir)?,
            },
            "epub" | "fb2" if illustrations => helper(b, "rich-text", dir)?,
            _ => helper(b, "text", dir)?,
        };
        d.info = data.info;
        let mut positions = vec![];
        let mut links = vec![];
        for (p, heading, refs) in data.paragraphs {
            positions.push(d.body.len());
            if heading {
                d.chapters
                    .push((p.chars().take(140).collect(), d.body.len()))
            }
            for (title, name) in refs {
                if let Some(target) = data.targets.get(&name) {
                    links.push((d.body.len(), title, *target))
                }
            }
            d.body.push_str(&p);
            d.body.push('\n');
        }
        for (index, kind) in data.blocks {
            if let Some(&offset) = positions.get(index) {
                d.blocks.push((offset, kind));
            }
        }
        d.blocks.sort_by_key(|(offset, _)| *offset);
        for (index, url, alt) in data.images {
            if let Some(&offset) = positions.get(index) {
                if url.starts_with("data:image/png;base64,") {
                    d.images.push((offset, url, alt));
                }
            }
        }
        for (from, title, target) in links {
            if let Some(&to) = positions.get(target) {
                d.links.push((from, title, to))
            }
        }
    }
    d.body.pop();
    if d.body.trim().is_empty() {
        return Err("Пустая книга".into());
    }
    if d.chapters.first().is_none_or(|(_, at)| *at != 0) {
        d.chapters.insert(0, ("Начало".into(), 0))
    }
    Ok(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_txt_and_utf8_have_identical_canonical_chapter_offsets() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("Книга.TXT");
        let book = Book::new(path.clone());
        let legacy = b"\xc3\xeb\xe0\xe2\xe0 1\r\n\xce\xeb\xfc\xe3\xe0 \x97 \xb91!\r\xc3\xeb\xe0\xe2\xe0 2\r\n\xaf\xe6\xe0\xea \xb3 \xa8\xe6.";
        fs::write(&path, legacy).unwrap();
        let decoded = read(&book, &path, temp.path(), |_| None).unwrap();
        let standard = "Глава 1\nОльга — №1!\nГлава 2\nЇжак і Ёж.";
        assert_eq!(decoded.body, standard);
        assert_eq!(fs::read(&path).unwrap(), legacy);
        let at = standard.find("Глава 2").unwrap();
        assert_eq!(decoded.chapters[1], ("Глава 2".into(), at));
        assert_eq!(&decoded.body[at..], "Глава 2\nЇжак і Ёж.");
        fs::write(&path, standard).unwrap();
        let utf8 = read(&book, &path, temp.path(), |_| None).unwrap();
        assert_eq!(decoded.body, utf8.body);
        assert_eq!(decoded.chapters, utf8.chapters);
    }

    #[test]
    fn legacy_guess_rejects_binary_ambiguous_and_damaged_utf8() {
        for data in [
            &b"PK\x03\x04\xef\xf0\xe8\xe2\xe5\xf2"[..],
            b"abc\0def",
            b"caf\xe9",
            b"\xff\xff\xff",
            b"\x98\xef\xf0\xe8\xe2\xe5\xf2",
            b"\xef\xbb\xbf\xef\xf0\xe8\xe2\xe5\xf2",
            b"\xd0\x94\xd0\xb0\xff\xef\xf0\xe8",
        ] {
            assert!(decode_text(data.to_vec(), true).is_err());
        }
        assert!(decode_text(b"\xef\xf0\xe8\xe2\xe5\xf2".to_vec(), false).is_err());
    }

    #[test]
    fn markdown_and_unicode_remain_utf8_including_literal_replacement_character() {
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("sample.md");
        fs::write(&path, "\u{feff}# Лето 🌊\r\nСтрока �\n").unwrap();
        let data = read(&Book::new(path.clone()), &path, t.path(), |_| None).unwrap();
        assert_eq!(data.body, "# Лето 🌊\nСтрока �");
        assert_eq!(data.chapters, [("Лето 🌊".to_string(), 0)]);
    }
}
