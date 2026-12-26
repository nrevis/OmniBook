//! One canonical UTF-8 byte stream and chapter map for both readers.
use super::*;
use std::io::Read;
#[derive(Default)]
pub struct ContentText {
    pub body: String,
    pub chapters: Vec<(String, usize)>,
    pub links: Vec<(usize, String, usize)>,
    pub info: Info,
}
pub fn read(
    b: &Book,
    file: &Path,
    dir: &Path,
    cached_pdf: impl FnOnce(&Path) -> Option<Data>,
) -> Result<ContentText, String> {
    let mut d = ContentText::default();
    if b.only_text() {
        let mut s = String::new();
        fs::File::open(file)
            .and_then(|f| f.take(16 * 1024 * 1024 + 1).read_to_string(&mut s))
            .map_err(|_| "Нужен текст UTF-8")?;
        if s.len() > 16 * 1024 * 1024 {
            return Err("Текст больше 16 МБ".into());
        }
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
