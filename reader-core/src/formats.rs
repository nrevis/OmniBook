//! Local FB2 and EPUB import. Never extract paths supplied by a book or
//! dereference URLs. All readers consume the same paragraph stream.
use super::SourceParagraph;
use encoding_rs::{Encoding, UTF_16BE, UTF_16LE, UTF_8, WINDOWS_1251};
use roxmltree::{Document, Node, ParsingOptions};
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

#[path = "artwork.rs"]
mod artwork;
#[path = "epub.rs"]
mod epub;
#[path = "flow.rs"]
mod flow;
#[cfg(test)]
#[path = "format_tests.rs"]
mod tests;

pub use epub::{book_members, read_member};

const MIB: usize = 1024 * 1024;
const MAX_BOOK: usize = 64 * MIB;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Metadata,
    Text,
    Illustrated,
}

/// Styles, destinations and images refer to paragraph numbers. Convert them
/// to byte positions together with the text via Document::from_paragraphs.
#[derive(Default, Debug)]
pub struct Extracted {
    pub title: String,
    pub author: String,
    pub series: String,
    pub number: String,
    pub publisher: String,
    pub language: String,
    pub year: String,
    pub description: String,
    pub cover: Option<Vec<u8>>,
    pub paragraphs: Vec<SourceParagraph>,
    pub blocks: Vec<(usize, String)>,
    pub targets: HashMap<String, usize>,
    pub images: Vec<(usize, String, String)>,
}

pub fn read(path: &Path, format: &str, mode: Mode) -> Result<Extracted, String> {
    let source = File::open(path).map_err(|e| format!("Не удалось открыть книгу · {e}"))?;
    let mut book = match format {
        "fb2" => {
            let mut data = Vec::new();
            source
                .take(MAX_BOOK as u64 + 1)
                .read_to_end(&mut data)
                .map_err(|e| e.to_string())?;
            if data.len() > MAX_BOOK {
                return Err("FB2 больше 64 МБ".into());
            }
            fb2(data, mode)?
        }
        "epub" => epub::read(source, mode)?,
        _ => return Err("Ожидается FB2 или EPUB".into()),
    };
    if mode != Mode::Metadata {
        let last = book
            .paragraphs
            .len()
            .checked_sub(1)
            .ok_or("Не найден текст книги")?;
        for (at, _, _) in &mut book.images {
            *at = (*at).min(last);
        }
    }
    Ok(book)
}

fn declared(bytes: &[u8]) -> Option<&'static Encoding> {
    let head = bytes.get(..bytes.len().min(512))?.strip_prefix(b"<?xml")?;
    let attr = std::str::from_utf8(&head[..head.iter().position(|&b| b == b'>')?]).ok()?;
    let value = attr
        .split_once("encoding")?
        .1
        .split_once('=')?
        .1
        .trim_start();
    let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    Encoding::for_label(value[1..].split_once(quote)?.0.as_bytes())
}

fn decode(data: Vec<u8>) -> Result<String, String> {
    let (encoding, skip) = Encoding::for_bom(&data).unwrap_or_else(|| {
        let guessed = if data.starts_with(b"<\x00") {
            UTF_16LE
        } else if data.starts_with(b"\x00<") {
            UTF_16BE
        } else if std::str::from_utf8(&data).is_ok() {
            UTF_8
        } else {
            WINDOWS_1251
        };
        (declared(&data).unwrap_or(guessed), 0)
    });
    let bad = "Не удалось распознать кодировку XML";
    let mut text = if encoding == UTF_8 && skip == 0 {
        String::from_utf8(data).map_err(|_| bad)?
    } else {
        encoding
            .decode_without_bom_handling_and_without_replacement(&data[skip..])
            .ok_or(bad)?
            .into_owned()
    };
    // EPUB 2 often declares an external XHTML DTD. It is only a declaration:
    // ignore it, reject internal subsets, and keep the parser's DTD support off.
    if let Some(start) = text.find("<!DOCTYPE") {
        let end = start + text[start..].find('>').ok_or("Неполное объявление XML")?;
        if text[start + 1..end].contains(['[', '<']) {
            return Err("Объявления сущностей XML запрещены".into());
        }
        text.replace_range(start..=end, "");
    }
    if text.contains("&nbsp;") {
        text = text.replace("&nbsp;", "&#160;");
    }
    Ok(text)
}

fn xml(text: &str) -> Result<Document<'_>, String> {
    Document::parse_with_options(
        text,
        ParsingOptions {
            nodes_limit: 1_000_000,
            ..Default::default()
        },
    )
    .map_err(|e| format!("Ошибка XML в книге · {e}"))
}

fn tag<'a>(node: Node<'a, '_>) -> &'a str {
    node.tag_name().name()
}

fn href<'a>(node: Node<'a, '_>) -> &'a str {
    node.attributes()
        .find(|a| a.name() == "href")
        .map_or("", |a| a.value())
}

fn normalized(input: &str) -> String {
    let mut out = String::new();
    for word in input.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

fn plain(node: Node<'_, '_>, limit: usize) -> String {
    // Limit while walking, even if a malformed link encloses the whole book.
    let mut text = String::new();
    let mut space = false;
    let mut remaining = limit;
    for c in node
        .descendants()
        .filter(Node::is_text)
        .filter_map(|n| n.text())
        .flat_map(str::chars)
    {
        if c.is_whitespace() {
            space = !text.is_empty();
            continue;
        }
        if space && remaining > 1 {
            text.push(' ');
            remaining -= 1;
        }
        space = false;
        text.push(c);
        remaining -= 1;
        if remaining == 0 {
            break;
        }
    }
    text
}

fn first(root: Node<'_, '_>, name: &str, limit: usize) -> String {
    root.descendants()
        .find(|&n| tag(n).eq_ignore_ascii_case(name))
        .map_or_else(String::new, |n| plain(n, limit))
}

fn attr(node: Node<'_, '_>, name: &str, limit: usize) -> String {
    node.attribute(name)
        .unwrap_or_default()
        .chars()
        .take(limit)
        .collect()
}

fn fb2(data: Vec<u8>, mode: Mode) -> Result<Extracted, String> {
    let text = decode(data)?;
    let doc = xml(&text)?;
    let root = doc.root_element();
    let meta = root
        .descendants()
        .find(|&n| tag(n) == "title-info")
        .unwrap_or(root);
    let mut out = Extracted {
        title: first(meta, "book-title", 300),
        language: first(meta, "lang", 80),
        description: first(meta, "annotation", 4000),
        ..Default::default()
    };
    if let Some(publish) = root.descendants().find(|&n| tag(n) == "publish-info") {
        out.publisher = first(publish, "publisher", 300);
        out.year = first(publish, "year", 32);
    }
    if let Some(author) = meta.children().find(|&n| tag(n) == "author") {
        out.author = ["first-name", "middle-name", "last-name"]
            .map(|key| first(author, key, 300))
            .into_iter()
            .filter(|v| !v.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if out.author.is_empty() {
            out.author = first(author, "nickname", 300);
        }
    }
    if let Some(seq) = meta.children().find(|&n| tag(n) == "sequence") {
        out.series = attr(seq, "name", 300);
        out.number = attr(seq, "number", 32);
    }
    let entries: HashMap<_, _> = root
        .children()
        .filter(|&n| tag(n) == "binary")
        .filter_map(|n| Some((n.attribute("id")?, n.text()?)))
        .collect();
    let mut load = |reference: &str, limit: usize| {
        let source = entries.get(reference.strip_prefix('#')?)?;
        artwork::binary(source, limit)
    };
    if let Some(page) = meta.children().find(|&n| tag(n) == "coverpage") {
        out.cover = page
            .descendants()
            .map(href)
            .find(|src| src.starts_with('#'))
            .and_then(|src| load(src, 12 * MIB))
            .and_then(artwork::cover);
    }
    if mode != Mode::Metadata {
        let mut flow = flow::Flow::new(&mut out, mode);
        for body in root.children().filter(|&n| tag(n) == "body") {
            flow.section(body, "", &mut load)?;
        }
    }
    Ok(out)
}
