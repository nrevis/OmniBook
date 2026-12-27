//! Layout-independent book content. Every persisted position is a byte offset
//! into the same UTF-8 body, independent of wrapping, font and display mode.
mod decode;
pub mod formats;
mod position;
pub use decode::{decode_text, TEXT_LIMIT};
pub use position::{byte_boundary, restore_position, search, TextIndex};

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;

/// Extractors provide text, a heading flag, and (label, destination ID) pairs.
pub type SourceParagraph = (String, bool, Vec<(String, String)>);

/// Optional caller metadata is opaque to the core.
#[derive(Debug, Default)]
pub struct Document<I = ()> {
    pub body: String,
    pub chapters: Vec<(String, usize)>,
    pub links: Vec<(usize, String, usize)>,
    pub blocks: Vec<(usize, String)>,
    pub images: Vec<(usize, String, String)>,
    /// False for the synthetic "Начало" entry, true even when the real first
    /// chapter happens to bear that exact title.
    pub first_is_heading: bool,
    pub info: I,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Heading,
    List,
    Quote,
    Verse,
    Code,
    Table,
    Text,
    Blank,
}

/// The range excludes the newline. Blank lines have a zero-length range.
#[derive(Debug, PartialEq, Eq)]
pub struct Paragraph<'a> {
    pub range: Range<usize>,
    pub text: &'a str,
    pub role: Role,
}

impl Document {
    /// Set `txt` to false for Markdown, where UTF-8 is required.
    pub fn plain(bytes: Vec<u8>, txt: bool) -> Result<Self, String> {
        Self::plain_with(bytes, txt, |s| Cow::Borrowed(s))
    }

    /// The optional line filter runs before assigning positions, so legacy
    /// markup cleanup and the reader always operate on the same text.
    pub fn plain_with(
        bytes: Vec<u8>,
        txt: bool,
        clean: impl Fn(&str) -> Cow<'_, str>,
    ) -> Result<Self, String> {
        let s = decode_text(bytes, txt)?;
        let mut doc = Self {
            // finish() drops the temporary separator after the last line.
            body: String::with_capacity(s.len() + 1),
            ..Default::default()
        };
        let mut fence = None;
        // Consume CRLF, LF and classic Mac CR in one pass without allocating
        // whole-book copies for newline conversion.
        let lines = s.split_inclusive('\n').flat_map(|chunk| {
            let chunk = chunk.strip_suffix('\n').unwrap_or(chunk);
            chunk.strip_suffix('\r').unwrap_or(chunk).split('\r')
        });
        for raw in lines {
            let t = raw.trim_start_matches('\u{feff}');
            let line = clean(t);
            let at = doc.body.len();
            if !txt && in_code(t.trim_start(), &mut fence) {
                doc.blocks.push((at, "code".into()));
            } else if heading(t) {
                doc.chapters.push((
                    line.trim_start_matches('#')
                        .trim()
                        .chars()
                        .take(140)
                        .collect(),
                    at,
                ));
            } else if !txt && t.trim_start().starts_with('>') {
                doc.blocks.push((at, "quote".into()));
            }
            doc.body.push_str(&line);
            doc.body.push('\n');
        }
        doc.finish()
    }

    /// Resolve extractor paragraph indices to byte offsets only once. Invalid
    /// optional annotations do not invalidate otherwise readable content.
    pub fn from_paragraphs(
        paragraphs: Vec<SourceParagraph>,
        targets: &HashMap<String, usize>,
        blocks: Vec<(usize, String)>,
        images: Vec<(usize, String, String)>,
    ) -> Result<Self, String> {
        let size = paragraphs.iter().map(|(line, _, _)| line.len() + 1).sum();
        let mut doc = Self {
            body: String::with_capacity(size),
            ..Default::default()
        };
        let mut positions = Vec::with_capacity(paragraphs.len());
        let mut links = vec![];
        for (text, heading, refs) in paragraphs {
            let at = doc.body.len();
            positions.push(at);
            if heading {
                doc.chapters.push((text.chars().take(140).collect(), at));
            }
            for (title, name) in refs {
                if let Some(&target) = targets.get(&name) {
                    links.push((at, title, target));
                }
            }
            doc.body.push_str(&text);
            doc.body.push('\n');
        }
        for (index, kind) in blocks {
            if let Some(&at) = positions.get(index) {
                doc.blocks.push((at, kind));
            }
        }
        doc.blocks.sort_by_key(|(at, _)| *at);
        doc.blocks.dedup_by_key(|(at, _)| *at);
        for (index, url, alt) in images {
            if let Some(&at) = positions.get(index) {
                if url.starts_with("data:image/png;base64,") {
                    doc.images.push((at, url, alt));
                }
            }
        }
        for (from, title, index) in links {
            if let Some(&to) = positions.get(index) {
                doc.links.push((from, title, to));
            }
        }
        doc.finish()
    }

    fn finish(mut self) -> Result<Self, String> {
        self.body.pop();
        if self.body.trim().is_empty() {
            return Err("Пустая книга".into());
        }
        self.first_is_heading = self.chapters.first().is_some_and(|(_, at)| *at == 0);
        if !self.first_is_heading {
            self.chapters.insert(0, ("Начало".into(), 0));
        }
        Ok(self)
    }
}

impl<I> Document<I> {
    /// Attach or discard caller metadata without copying the book.
    pub fn with_info<T>(self, info: T) -> Document<T> {
        Document {
            body: self.body,
            chapters: self.chapters,
            links: self.links,
            blocks: self.blocks,
            images: self.images,
            first_is_heading: self.first_is_heading,
            info,
        }
    }

    /// Walk the sparse annotations together with the text, without copying
    /// the body or retaining a second paragraph array.
    pub fn paragraphs(&self) -> impl Iterator<Item = Paragraph<'_>> {
        let mut start = 0;
        let mut chapters = self.chapters.iter().peekable();
        let mut blocks = self.blocks.iter().peekable();
        self.body.split('\n').map(move |text| {
            let end = start + text.len();
            let range = start..end;
            let heading = chapters
                .next_if(|(_, at)| *at == start)
                .is_some_and(|_| start != 0 || self.first_is_heading);
            let kind = blocks
                .next_if(|(at, _)| *at == start)
                .map(|(_, kind)| kind.as_str());
            start = end + 1;
            let role = match kind {
                _ if text.trim().is_empty() => Role::Blank,
                _ if heading => Role::Heading,
                Some("code") => Role::Code,
                Some("quote") => Role::Quote,
                Some("verse") => Role::Verse,
                Some("table" | "table-head") => Role::Table,
                Some("list") => Role::List,
                _ if list_prefix(text).is_some() => Role::List,
                _ => Role::Text,
            };
            Paragraph { range, text, role }
        })
    }
}

fn heading(t: &str) -> bool {
    let prefix = match t.chars().next() {
        Some('#') => return true,
        Some('г' | 'Г') => "глава ",
        Some('ч' | 'Ч') => "часть ",
        Some('п' | 'П') => "пролог",
        Some('э' | 'Э') => "эпилог",
        Some('c' | 'C') => "chapter ",
        Some('p' | 'P') => "part ",
        _ => return false,
    };
    let mut lower = t.chars().flat_map(char::to_lowercase);
    prefix.chars().all(|c| lower.next() == Some(c))
}

fn in_code<'a>(line: &'a str, fence: &mut Option<&'a str>) -> bool {
    if let Some(marker) = *fence {
        if line.starts_with(marker) && line.trim_end().bytes().all(|b| b == marker.as_bytes()[0]) {
            *fence = None;
        }
        return true;
    }
    if line.starts_with("```") || line.starts_with("~~~") {
        let width = line
            .bytes()
            .take_while(|b| *b == line.as_bytes()[0])
            .count();
        *fence = Some(&line[..width]);
        return true;
    }
    false
}

/// Number of UTF-8 bytes before a list item's text, including indentation.
/// A pause in dialogue and scene separators are not list items.
pub fn list_prefix(line: &str) -> Option<usize> {
    let rest = line.trim_start_matches([' ', '\t']);
    let (marker, content) = rest.split_once([' ', '\t'])?;
    let content = content.trim_start_matches([' ', '\t']);
    let numbered = marker
        .strip_suffix(['.', ')'])
        .is_some_and(|s| !s.is_empty() && s.len() <= 6 && s.bytes().all(|b| b.is_ascii_digit()));
    if content.is_empty()
        || !(numbered || matches!(marker, "-" | "+" | "*" | "•" | "‣" | "◦" | "▪"))
    {
        return None;
    }
    if matches!(marker, "-" | "+" | "*")
        && (content.starts_with('…')
            || content
                .strip_prefix('.')
                .is_some_and(|s| s.trim_start_matches([' ', '\t']).starts_with('.'))
            || content
                .chars()
                .all(|c| matches!(c, '*' | '-' | '+' | ' ' | '\t')))
    {
        return None;
    }
    Some(line.len() - content.len())
}

#[cfg(test)]
mod tests;
