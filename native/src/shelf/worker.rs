//! Filesystem work never blocks rendering. A cancelled import cannot commit
//! after a race with the final scan message.
use super::index::Index;
use crate::catalog::{self, Book, Import, Progress};
use crate::source_paths::Sources;
use eframe::egui::Context;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

// These preferences belong to the native library window only. Reading
// profiles, annotations and virtual collections continue to use the catalog.
#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, Debug)]
#[serde(default)]
pub(super) struct Preferences {
    pub layout: usize,
    pub size: Option<usize>,
    pub sort: usize,
    pub collapsed: bool,
    pub start: usize,
    pub dark: Option<bool>,
}

impl Preferences {
    fn path() -> io::Result<PathBuf> {
        catalog::state_path()
            .map(|p| p.with_file_name("native-library.json"))
            .ok_or_else(|| io::Error::other("Нет папки библиотеки"))
    }

    fn load() -> Option<Self> {
        let path = Self::path().ok()?;
        if std::fs::metadata(&path).ok()?.len() > 4096 {
            return None;
        }
        let prefs: Self = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        (prefs.layout < 3
            && prefs.size.unwrap_or(1) < 3
            && prefs.sort < super::index::SORTS.len()
            && prefs.start < 4)
            .then_some(prefs)
    }

    pub fn save(self) -> io::Result<()> {
        let path = Self::path()?;
        let root = path.parent().unwrap();
        std::fs::create_dir_all(root)?;
        let mut f = tempfile::NamedTempFile::new_in(root)?;
        serde_json::to_writer(&mut f, &self)?;
        f.persist(path)?;
        Ok(())
    }
}

pub(super) enum Job {
    Read,
    Import(Vec<PathBuf>),
    Forget(PathBuf),
    Collection { id: String, name: String, add: bool },
}

pub(super) struct Snapshot {
    pub index: Index,
    pub notice: String,
    pub open: Option<String>,
    pub native_start: bool,
    pub prefs: Preferences,
}

pub(super) enum Event {
    Stage(usize, usize, String),
    Ready(io::Result<Snapshot>),
}

const SCANNING: u8 = 0;
const CANCELLED: u8 = 1;
const SAVING: u8 = 2;

pub(super) struct Task {
    pub rx: mpsc::Receiver<Event>,
    pub reading: bool,
    state: Arc<AtomicU8>,
}

impl Drop for Task {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl Task {
    pub fn start(job: Job, ctx: &Context) -> Self {
        let reading = matches!(job, Job::Read);
        let state = Arc::new(AtomicU8::new(if matches!(job, Job::Import(_)) {
            SCANNING
        } else {
            SAVING
        }));
        let guard = state.clone();
        let wake = ctx.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = run(job, &guard, |event| {
                let _ = tx.send(event);
                wake.request_repaint();
            });
            let _ = tx.send(Event::Ready(result));
            wake.request_repaint();
        });
        Self { rx, state, reading }
    }

    pub fn can_cancel(&self) -> bool {
        self.state.load(Ordering::Acquire) == SCANNING
    }

    pub fn cancel(&self) -> bool {
        self.state
            .compare_exchange(SCANNING, CANCELLED, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }
}

fn sources() -> io::Result<Sources> {
    catalog::state_path()
        .map(|p| Sources(p.with_file_name("sources.json")))
        .ok_or_else(|| io::Error::other("Не удалось найти папку библиотеки"))
}

fn collection(id: &str, name: &str, add: bool) -> io::Result<Vec<Book>> {
    let name = name.trim();
    if name.is_empty() || name.contains(['\n', '\r']) || name.len() > 1024 {
        return Err(io::Error::other("Проверьте название коллекции"));
    }
    let mut found = false;
    let books = catalog::update(|list| {
        if let Some(book) = list.iter_mut().find(|b| crate::identity(b) == id) {
            found = true;
            if !add {
                book.folders.retain(|n| n != name);
            } else if !book.folders.iter().any(|n| n == name) {
                book.folders.push(name.to_owned());
            }
        }
    })?;
    if !found {
        return Err(io::Error::other("Книга уже удалена. Обновите библиотеку."));
    }
    Ok(books)
}

fn cancelled() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "Добавление отменено")
}

fn run(job: Job, state: &AtomicU8, send: impl Fn(Event)) -> io::Result<Snapshot> {
    let roots = sources()?;
    let mut notice = String::new();
    let mut open = None;
    let books = match job {
        Job::Read => catalog::library()?,
        Job::Forget(path) => {
            roots.change(|list| list.retain(|p| *p != path))?;
            notice = "Папка отключена. Книги остались в библиотеке.".into();
            catalog::library()?
        }
        Job::Collection { id, name, add } => {
            let books = collection(&id, &name, add)?;
            notice = format!("Коллекция «{}» обновлена", name.trim());
            books
        }
        Job::Import(paths) => {
            let single = (paths.len() == 1 && paths[0].is_file())
                .then(|| paths[0].canonicalize().unwrap_or_else(|_| paths[0].clone()));
            let saved = catalog::library()?;
            if state.load(Ordering::Acquire) == CANCELLED {
                return Err(cancelled());
            }
            let scan = Import::start(paths, &saved);
            let delay = Duration::from_millis(75);
            let mut last = None;
            let (new, report) = loop {
                if state.load(Ordering::Acquire) == CANCELLED {
                    return Err(cancelled());
                }
                match scan.rx.recv_timeout(delay) {
                    Ok(Progress::Scanning(done, total, label)) => {
                        let now = Instant::now();
                        if last.is_none_or(|t| now.duration_since(t) >= delay)
                            || (done == total && total > 0)
                        {
                            send(Event::Stage(done, total, label));
                            last = Some(now);
                        }
                    }
                    Ok(Progress::Done(books, report)) => break (books, report),
                    Err(mpsc::RecvTimeoutError::Timeout) => (),
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        return Err(io::Error::other("Поиск книг прерван"))
                    }
                }
            };
            state
                .compare_exchange(SCANNING, SAVING, Ordering::AcqRel, Ordering::Acquire)
                .map_err(|_| cancelled())?;
            send(Event::Stage(0, 0, "Сохранение библиотеки".into()));
            let mut count = 0;
            let books = if new.is_empty() && report.relinked.is_empty() {
                catalog::library()?
            } else {
                catalog::update(|list| count = catalog::merge_import(list, new, &report.relinked))?
            };
            notice = format!(
                "Добавлено {count} · совпадений {} · пропущено {}",
                report.duplicate, report.skipped
            );
            if !report.relinked.is_empty() {
                notice.push_str(&format!(" · обновлено путей {}", report.relinked.len()));
            }
            if !report.error.is_empty() {
                notice.push_str(&format!(" · {}", report.error));
            }
            if let Err(e) = roots.add(report.roots) {
                notice.push_str(&format!(" · не удалось подключить папки: {e}"));
            }
            open = single.and_then(|path| {
                let mut matching = books.iter().filter(|b| b.path == path);
                let first = matching.next()?;
                matching.next().is_none().then(|| crate::identity(first))
            });
            books
        }
    };
    let roots = roots.load().unwrap_or_else(|e| {
        notice = format!("Не удалось прочитать список папок · {e}");
        vec![]
    });
    let collections = catalog::explicit_folders().unwrap_or_else(|e| {
        notice = format!("Не удалось прочитать список коллекций · {e}");
        vec![]
    });
    Ok(Snapshot {
        index: Index::new(books, roots, collections),
        notice,
        open,
        native_start: crate::prefer_native(),
        prefs: Preferences::load().unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancelled_scan_does_not_add_roots_or_books() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("books.json");
        catalog::TEST_CATALOG.with(|p| *p.borrow_mut() = Some(path.clone()));
        let folder = dir.path().join("books");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("test.txt"), "Страница").unwrap();
        let state = AtomicU8::new(SCANNING);
        let result = run(Job::Import(vec![folder.clone()]), &state, |_| {
            state.store(CANCELLED, Ordering::Release);
        });
        assert!(matches!(result, Err(e) if e.kind() == io::ErrorKind::Interrupted));
        assert!(!path.exists());
        let prefs = Preferences {
            layout: 2,
            dark: Some(true),
            sort: 3,
            ..Preferences::default()
        };
        prefs.save().unwrap();
        assert_eq!(Preferences::load(), Some(prefs));
        std::fs::write(Preferences::path().unwrap(), r#"{"sort":900}"#).unwrap();
        assert!(Preferences::load().is_none());
        assert!(sources().unwrap().load().unwrap().is_empty());
        state.store(SCANNING, Ordering::Release);
        let result = run(Job::Import(vec![folder.clone()]), &state, |_| {}).unwrap();
        let id = &result.index.books[0].id;
        assert_eq!(result.index.roots, [folder.canonicalize().unwrap()]);
        assert!(collection(id, "Выбор", true).unwrap()[0]
            .folders
            .contains(&"Выбор".to_string()));
        collection(id, "Выбор", false).unwrap();
        let result = run(Job::Forget(folder.canonicalize().unwrap()), &state, |_| {}).unwrap();
        assert_eq!(result.index.books.len(), 1);
        assert!(result.index.roots.is_empty());
        assert!(folder.join("test.txt").is_file());
        catalog::TEST_CATALOG.with(|p| *p.borrow_mut() = None);
    }
}
