// A desktop window does not interpret TUI layout, voice assignments or OCR
// regions. Preserve these structured values through catalog updates.
pub type Settings = Value;
pub mod region {
    pub type Area = serde_json::Value;
}
pub mod android {
    pub type Archive = serde_json::Value;
}
pub mod dialogue {
    use super::*;
    #[derive(Debug, Clone, Default, Deserialize, Serialize)]
    #[serde(transparent)]
    pub struct Cast(Value);
    impl Cast {
        pub fn unused(&self) -> bool {
            self.0.is_null()
        }
    }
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
