// A desktop window does not interpret TUI layout or OCR
// regions. Preserve these structured values through catalog updates.
pub type Settings = Value;
pub mod region {
    pub type Area = serde_json::Value;
}
pub mod android {
    pub type Archive = serde_json::Value;
}
#[path = "core/voices.rs"]
pub mod dialogue;
#[path = "core/source_identity.rs"]
pub mod source_identity;
#[path = "core/source_paths.rs"]
pub mod source_paths;

pub fn prefer_native() -> bool {
    state_path().is_some_and(|p| p.with_file_name("native-start").is_file())
}
pub fn set_native(enabled: bool) -> io::Result<()> {
    let path = state_path()
        .ok_or_else(|| io::Error::other("Каталог недоступен"))?
        .with_file_name("native-start");
    if enabled {
        fs::create_dir_all(path.parent().unwrap())?;
        if !path.is_file() {
            fs::File::create_new(path)?;
        }
    } else if let Err(e) = fs::remove_file(path) {
        if e.kind() != io::ErrorKind::NotFound {
            return Err(e);
        }
    }
    Ok(())
}
pub mod typeset {
    use super::*;
    #[derive(Debug, Clone, Default, Deserialize, Serialize)]
    #[serde(transparent)]
    pub struct Style(Value);
    impl Style {
        pub fn is_default(&self) -> bool {
            self.0.is_null()
        }
    }
}
#[path = "core/catalog.rs"]
pub mod catalog;
use catalog::*;
#[path = "core/content.rs"]
pub mod content;
#[path = "core/marks.rs"]
pub mod omni_markdown;
#[path = "core/python.rs"]
pub mod omni_reader;

#[cfg(not(windows))]
fn bundled_python() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let path = exe
        .parent()?
        .parent()?
        .join("Resources/runtime/bin/python3");
    path.is_file().then_some(path)
}

fn identity(b: &Book) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    (&b.path, &b.member).hash(&mut h);
    if !b.content_hash.is_empty() {
        b.content_hash.hash(&mut h);
    }
    format!("{:016x}", h.finish())
}

fn native_format(book: &Book) -> bool {
    matches!(
        book.format().as_str(),
        "txt" | "md" | "markdown" | "epub" | "fb2"
    )
}

// Compare under the catalog lock. Editing metadata or adding notes elsewhere
// must not discard a reading position, and vice versa.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ReadingPoint {
    pos: usize,
    text: bool,
    page: u32,
    last: u64,
    context: String,
}
impl From<&Book> for ReadingPoint {
    fn from(b: &Book) -> Self {
        Self {
            pos: b.pos,
            text: b.text,
            page: b.page,
            last: b.last,
            context: b.context.clone(),
        }
    }
}

fn set_text_position(b: &mut Book, text: &str, position: usize) {
    b.text = true;
    b.pos = omni_book_core::byte_boundary(text, position);
    b.text_bytes = text.len();
    b.context = text[b.pos..].chars().take(64).collect();
    b.total = (b.text_bytes.div_ceil(2500) as u32).max(1);
    b.page = (1 + b.pos as u32 / 2500).min(b.total);
}

// Both desktop clients use byte offsets here. The WebView converts its UTF-16
// selection before entering this transaction. Never replace the marks vector
// from a window snapshot: another reader may have just appended a note.
struct QuoteEdit<'a> {
    range: std::ops::Range<usize>,
    note: &'a str,
    color: Option<Option<u32>>,
    previous: Option<&'a str>,
    previous_color: Option<Option<u32>>,
    remove: bool,
}

impl QuoteEdit<'_> {
    fn apply(self, b: &mut Book, text: &str) -> io::Result<()> {
        let changed = || io::Error::other("Цитата уже изменилась. Откройте книгу заново");
        let (pos, end) = (self.range.start, self.range.end);
        let excerpt = text
            .get(self.range)
            .filter(|s| s.len() <= 32000 && !s.trim().is_empty())
            .ok_or_else(|| io::Error::other("Уменьшите выделение или выберите другой фрагмент"))?;
        let note = self.note.trim().chars().take(4000).collect::<String>();
        let index = b
            .marks
            .iter()
            .position(|m| m.kind == "desktop-quote" && m.text && m.pos == pos && m.end == end);
        if let Some(i) = index {
            let mark = &mut b.marks[i];
            if mark.excerpt != excerpt
                || self.previous != Some(&mark.comment)
                || self.previous_color.is_some_and(|c| c != mark.color)
            {
                return Err(changed());
            }
            if self.remove {
                b.marks.remove(i);
            } else {
                mark.comment = note;
                if let Some(color) = self.color {
                    mark.color = color;
                }
            }
        } else if self.previous.is_none() && !self.remove {
            b.marks.push(Mark {
                text: true,
                pos,
                end,
                kind: "desktop-quote".into(),
                color: self.color.flatten(),
                label: excerpt.chars().take(90).collect(),
                excerpt: excerpt.to_string(),
                comment: note,
                page: b.page,
                ..Mark::default()
            });
        } else {
            return Err(changed());
        }
        Ok(())
    }
}
