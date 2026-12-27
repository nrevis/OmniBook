//! A display-only snapshot. Virtual collections can never become scan roots.
use crate::{catalog::Book, identity, native_format};
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
pub(super) enum Section {
    #[default]
    All,
    Reading,
    Marks,
    Authors,
    Collections,
    Folders,
    Series,
}

impl Section {
    pub const ALL: [Self; 7] = [
        Self::All,
        Self::Reading,
        Self::Marks,
        Self::Authors,
        Self::Collections,
        Self::Folders,
        Self::Series,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Все книги",
            Self::Reading => "Продолжаю",
            Self::Marks => "Закладки",
            Self::Authors => "Авторы",
            Self::Collections => "Коллекции",
            Self::Folders => "Папки",
            Self::Series => "Серии",
        }
    }
}

pub(super) const FILTERS: [&str; 5] = ["Все форматы", "FB2 и EPUB", "PDF", "Текст", "Комиксы"];
pub(super) const SORTS: [&str; 6] = [
    "Недавние",
    "Название",
    "Автор",
    "Прогресс",
    "Серия и номер",
    "Дата добавления",
];

#[derive(Default, Debug)]
pub(super) struct View {
    pub section: Section,
    pub facet: Option<String>,
    pub folders: Vec<PathBuf>,
    pub filter: usize,
    pub sort: usize,
    pub query: String,
}

impl View {
    pub fn select(&mut self, section: Section) {
        self.section = section;
        self.folders.clear();
        self.facet = None;
    }

    pub fn back(&mut self) -> bool {
        self.folders.pop().is_some() || self.facet.take().is_some()
    }

    pub fn location(&self) -> String {
        if let Some(path) = self.folders.last() {
            path.display().to_string()
        } else {
            self.facet
                .clone()
                .unwrap_or_else(|| self.section.label().into())
        }
    }

    pub fn at_top(&self) -> bool {
        self.folders.is_empty() && self.facet.is_none()
    }
}

#[derive(Debug)]
pub(super) struct Item {
    pub id: String,
    pub title: String,
    pub author: String,
    pub series: String,
    pub number: String,
    pub fmt: String,
    pub marks: usize,
    pub pct: u32,
    pub path: PathBuf,
    pub member: String,
    pub thumb: Option<PathBuf>,
    pub native: bool,
    pub collections: Vec<String>,
    last: u64,
    added: u64,
    title_key: String,
    author_key: String,
    series_key: String,
    search: String,
}

fn fold(s: &str) -> String {
    s.to_lowercase().replace('ё', "е")
}

// Compare digit runs without parsing unbounded series numbers into integers.
fn natural(mut a: &str, mut b: &str) -> Ordering {
    while !a.is_empty() && !b.is_empty() {
        let x = a.chars().next().unwrap();
        let y = b.chars().next().unwrap();
        if x.is_ascii_digit() && y.is_ascii_digit() {
            let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
            let (n, m) = (digits(a), digits(b));
            let (l, r) = (
                a[..n].trim_start_matches('0'),
                b[..m].trim_start_matches('0'),
            );
            let order = l.len().cmp(&r.len()).then_with(|| l.cmp(r));
            if order != Ordering::Equal {
                return order;
            }
            a = &a[n..];
            b = &b[m..];
        } else {
            if x != y {
                return x.cmp(&y);
            }
            a = &a[x.len_utf8()..];
            b = &b[y.len_utf8()..];
        }
    }
    a.len().cmp(&b.len())
}

impl From<Book> for Item {
    fn from(b: Book) -> Self {
        let title = b.title();
        let fmt = b.format();
        let mut search = [
            &title[..],
            &b.info.author,
            &b.info.series,
            &b.info.number,
            &fmt,
            &b.path.to_string_lossy(),
            &b.member,
            &b.publisher,
            &b.year,
            &b.language,
        ]
        .join("\n");
        for name in b.folders.iter().chain(&b.groups) {
            search.push('\n');
            search.push_str(name);
        }
        Self {
            id: identity(&b),
            pct: b.percent(),
            thumb: b.cover(),
            native: native_format(&b),
            fmt,
            title_key: fold(&title),
            title,
            author_key: fold(&b.info.author),
            author: b.info.author,
            series_key: fold(&b.info.series),
            series: b.info.series,
            number: b.info.number,
            marks: b.marks.len() + usize::from(b.bookmark.is_some()),
            path: b.path,
            member: b.member,
            collections: b.folders,
            last: b.last,
            added: b.added,
            search: fold(&search),
        }
    }
}

impl Item {
    fn matches(&self, filter: usize, words: &[&str]) -> bool {
        let ok = match filter {
            1 => matches!(self.fmt.as_str(), "fb2" | "epub"),
            2 => self.fmt == "pdf",
            3 => matches!(self.fmt.as_str(), "txt" | "md" | "markdown"),
            4 => matches!(self.fmt.as_str(), "cbz" | "cbr"),
            _ => true,
        };
        ok && words.iter().all(|w| self.search.contains(w))
    }

    fn cmp(&self, b: &Self, sort: usize) -> Ordering {
        match sort {
            1 => natural(&self.title_key, &b.title_key),
            2 => natural(&self.author_key, &b.author_key)
                .then_with(|| natural(&self.title_key, &b.title_key)),
            3 => b.pct.cmp(&self.pct),
            4 => natural(&self.series_key, &b.series_key)
                .then_with(|| natural(&self.number, &b.number))
                .then_with(|| natural(&self.title_key, &b.title_key)),
            5 => b.added.cmp(&self.added),
            _ => b.last.cmp(&self.last),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Row {
    Book(usize),
    Branch {
        title: String,
        path: Option<PathBuf>,
        count: usize,
    },
}

#[derive(Default)]
pub(super) struct Index {
    pub books: Vec<Item>,
    pub roots: Vec<PathBuf>,
    pub collections: Vec<String>,
}

impl Index {
    pub fn new(books: Vec<Book>, mut roots: Vec<PathBuf>, mut collections: Vec<String>) -> Self {
        roots.sort_by_key(|p| p.components().count());
        collections.extend(books.iter().flat_map(|b| b.folders.iter().cloned()));
        collections.retain(|n| !n.is_empty());
        collections.sort();
        collections.dedup();
        collections.sort_by_cached_key(|s| fold(s));
        Self {
            books: books.into_iter().map(Item::from).collect(),
            roots,
            collections,
        }
    }

    fn branch(&self, dir: &Path, current: Option<&PathBuf>) -> Option<PathBuf> {
        if let Some(parent) = current {
            let relative = dir.strip_prefix(parent).ok()?;
            Some(parent.join(relative.components().next()?))
        } else {
            Some(
                self.roots
                    .iter()
                    .find(|r| dir.starts_with(r))
                    .cloned()
                    .unwrap_or_else(|| dir.to_owned()),
            )
        }
    }

    pub fn last_read(&self) -> Option<usize> {
        self.books
            .iter()
            .enumerate()
            .filter(|(_, b)| b.native && b.last > 0 && b.pct < 100)
            .max_by_key(|(_, b)| b.last)
            .map(|(i, _)| i)
    }

    pub fn rows(&self, view: &View) -> Vec<Row> {
        let query = fold(&view.query);
        let words: Vec<_> = query.split_whitespace().collect();
        let mut branches = BTreeMap::new();
        let mut names = BTreeMap::new();
        let mut books = Vec::new();
        if view.section == Section::Collections
            && view.facet.is_none()
            && words.is_empty()
            && view.filter == 0
        {
            for name in &self.collections {
                names.insert(name, 0usize);
            }
        }
        for (i, b) in self.books.iter().enumerate() {
            if !b.matches(view.filter, &words) {
                continue;
            }
            match view.section {
                Section::Reading if b.last == 0 || b.pct == 100 => continue,
                Section::Marks if b.marks == 0 => continue,
                Section::Folders => {
                    let dir = b.path.parent().unwrap_or(Path::new(""));
                    let parent = view.folders.last();
                    if !dir.as_os_str().is_empty() && parent.map(PathBuf::as_path) != Some(dir) {
                        if let Some(p) = self.branch(dir, parent) {
                            *branches.entry(p).or_insert(0usize) += 1;
                        }
                        continue;
                    }
                    if dir.as_os_str().is_empty() && parent.is_some() {
                        continue;
                    }
                }
                Section::Authors | Section::Collections | Section::Series => {
                    let choices = match view.section {
                        Section::Authors => std::slice::from_ref(&b.author),
                        Section::Series => std::slice::from_ref(&b.series),
                        _ => b.collections.as_slice(),
                    };
                    if let Some(key) = &view.facet {
                        if !choices.contains(key) {
                            continue;
                        }
                    } else {
                        for value in choices.iter().filter(|s| !s.is_empty()) {
                            *names.entry(value).or_default() += 1;
                        }
                        continue;
                    }
                }
                _ => {}
            }
            books.push(i);
        }
        let mut rows: Vec<_> = names
            .into_iter()
            .map(|(name, count)| Row::Branch {
                title: name.clone(),
                path: None,
                count,
            })
            .chain(branches.into_iter().map(|(path, count)| {
                Row::Branch {
                    title: path
                        .file_name()
                        .unwrap_or(path.as_os_str())
                        .to_string_lossy()
                        .into(),
                    path: Some(path),
                    count,
                }
            }))
            .collect();
        let key = |row: &Row| match row {
            Row::Branch { title, .. } => fold(title),
            Row::Book(_) => String::new(),
        };
        rows.sort_by(|a, b| natural(&key(a), &key(b)));
        books.sort_by(|&a, &b| self.books[a].cmp(&self.books[b], view.sort));
        rows.extend(books.into_iter().map(Row::Book));
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(path: &str, title: &str, number: &str) -> Book {
        let mut b = Book::new(PathBuf::from(path));
        b.info.title = title.into();
        b.info.series = "Трилогия".into();
        b.info.number = number.into();
        b.info.author = "Семён".into();
        b.folders.push("Сказки".into());
        b
    }

    #[test]
    fn search_facets_and_series_order() {
        let mut a = sample("10.epub", "Ёж 10", "10");
        a.last = 20;
        let mut b = sample("2.epub", "Ёж 2", "02");
        b.bookmark = Some(3);
        let idx = Index::new(vec![a, b, sample("7.pdf", "Ёж 7", "7")], vec![], vec![]);
        let mut view = View {
            query: "еж семен".into(),
            filter: 1,
            sort: 4,
            ..View::default()
        };
        assert_eq!(idx.rows(&view), [Row::Book(1), Row::Book(0)]);
        view.select(Section::Reading);
        assert_eq!(idx.rows(&view), [Row::Book(0)]);
        view.select(Section::Marks);
        assert_eq!(idx.rows(&view), [Row::Book(1)]);
        view.select(Section::Collections);
        assert_eq!(
            idx.rows(&view),
            [Row::Branch {
                title: "Сказки".into(),
                path: None,
                count: 2
            }]
        );
        view.facet = Some("Сказки".into());
        view.filter = 2;
        assert_eq!(idx.rows(&view), [Row::Book(2)]);
        assert!(view.back());
    }

    #[test]
    fn browse_uses_only_registered_roots_and_complete_path_segments() {
        let root = PathBuf::from("books");
        let idx = Index::new(
            vec![
                sample("books/a.epub", "А", "1"),
                sample("books/deep/b.fb2", "Б", "2"),
                sample("bookshelf/c.fb2", "В", "3"),
            ],
            vec![root.join("deep"), root.clone()],
            vec![],
        );
        let mut view = View::default();
        view.select(Section::Folders);
        assert_eq!(idx.rows(&view).len(), 2);
        view.folders.push(root.clone());
        assert_eq!(
            idx.rows(&view),
            [
                Row::Branch {
                    title: "deep".into(),
                    path: Some(root.join("deep")),
                    count: 1
                },
                Row::Book(0)
            ]
        );
        view.folders.push(root.join("deep"));
        assert_eq!(idx.rows(&view), [Row::Book(1)]);
    }
}
