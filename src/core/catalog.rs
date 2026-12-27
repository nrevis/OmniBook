use super::*;
use omni_book_core::formats;
use std::collections::{hash_map::DefaultHasher, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::process::{Command, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Instant;

#[derive(Default, Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Info {
    pub title: String,
    pub author: String,
    pub series: String,
    pub number: String,
}
#[derive(Default, Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Mark {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout_origin: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub area: Option<region::Area>,
    pub end: usize,
    pub page: u32,
    pub pos: usize,
    pub text: bool,
    pub label: String,
    pub comment: String,
    pub source_id: String,
    pub color: Option<u32>,
    pub kind: String,
    pub excerpt: String,
    pub updated_ms: u64,
}
#[derive(Default, Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Book {
    #[serde(skip_serializing_if = "dialogue::Cast::unused")]
    pub cast: dialogue::Cast,
    #[serde(skip_serializing_if = "typeset::Style::is_default")]
    pub typography: typeset::Style,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout_origin: Option<u64>,
    pub path: PathBuf,
    pub member: String,
    pub page: u32,
    pub bookmark: Option<u32>,
    pub total: u32,
    pub pos: usize,
    pub text_bytes: usize,
    pub text: bool,
    pub marks: Vec<Mark>,
    pub info: Info,
    pub folders: Vec<String>,
    pub groups: Vec<String>,
    pub description: String,
    pub publisher: String,
    pub language: String,
    pub year: String,
    pub content_hash: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<Settings>,
    pub seconds: u64,
    pub last: u64,
    pub added: u64,
    pub source_folder: String,
    pub graphic_page: u32,
    pub graphic_total: u32,
    pub context: String,
    pub fingerprint: String,
}
impl Book {
    pub fn new(path: PathBuf) -> Self {
        let text = matches!(ext(&path).as_str(), "txt" | "md" | "markdown");
        Self {
            path,
            added: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            text,
            page: 1,
            ..Default::default()
        }
    }
    pub fn same(&self, b: &Self) -> bool {
        self.path == b.path && self.member == b.member
    }
    pub fn file(&self) -> &Path {
        if self.member.is_empty() {
            &self.path
        } else {
            Path::new(&self.member)
        }
    }
    pub fn format(&self) -> String {
        ext(self.file())
    }
    pub fn title(&self) -> String {
        if self.info.title.trim().is_empty() {
            self.file()
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string()
        } else {
            self.info.title.clone()
        }
    }
    pub fn subtitle(&self) -> String {
        let series = format!("{} {}", self.info.series, self.info.number);
        [
            self.info.author.trim(),
            series.trim(),
            self.folders.first().map_or("", String::as_str),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
    }
    pub fn percent(&self) -> u32 {
        if self.text && self.text_bytes > 0 {
            return (self.pos.saturating_mul(100) / self.text_bytes).min(100) as u32;
        }
        self.page
            .saturating_mul(100)
            .checked_div(self.total)
            .unwrap_or(0)
            .min(100)
    }
    pub fn cover(&self) -> Option<PathBuf> {
        let mut h = DefaultHasher::new();
        self.path.hash(&mut h);
        self.member.hash(&mut h);
        Some(
            state_path()?
                .parent()?
                .join("covers")
                .join(format!("{:016x}.png", h.finish())),
        )
    }
    pub fn can_text(&self) -> bool {
        !matches!(self.format().as_str(), "cbz" | "cbr")
    }
    pub fn only_text(&self) -> bool {
        matches!(self.format().as_str(), "md" | "markdown" | "txt")
    }
    pub fn has_mark(&self) -> bool {
        self.marks
            .iter()
            .any(|m| m.text == self.text && m.page == self.page)
    }
}

pub fn ext(path: &Path) -> String {
    path.extension()
        .and_then(OsStr::to_str)
        .unwrap_or_default()
        .to_ascii_lowercase()
}
pub fn supported(path: &Path) -> bool {
    matches!(
        ext(path).as_str(),
        "pdf" | "fb2" | "epub" | "cbz" | "cbr" | "md" | "txt" | "markdown" | "zip"
    )
}
#[cfg(test)]
thread_local! {
    pub(crate) static TEST_CATALOG: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}
pub fn state_path() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(path) = TEST_CATALOG.with(|p| p.borrow().clone()) {
        return Some(path);
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA").map(|h| PathBuf::from(h).join("Omni Book/books.json"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state/omni-book/books.json"))
    }
}

pub(super) fn read_library(file: &Path) -> io::Result<Vec<Book>> {
    let data = match fs::read(file) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e),
    };
    let mut books: Vec<Book> = serde_json::from_slice(&data)?;
    for b in &mut books {
        b.page = b.page.max(1);
        if b.only_text() {
            b.text = true;
        }
        if let Some(page) = b.bookmark.take() {
            b.marks.push(Mark {
                page,
                text: b.text,
                label: format!("Страница {page}"),
                ..Default::default()
            });
        }
    }
    Ok(books)
}
pub fn library() -> io::Result<Vec<Book>> {
    state_path().map_or(Ok(vec![]), |p| read_library(&p))
}
pub fn update(change: impl FnOnce(&mut Vec<Book>)) -> io::Result<Vec<Book>> {
    update_library(|books, _| change(books)).map(|(books, _)| books)
}
pub(super) fn explicit_folders() -> io::Result<Vec<String>> {
    let Some(path) = state_path() else {
        return Ok(Vec::new());
    };
    match fs::read(path.with_file_name("library-folders.json")) {
        Ok(data) => Ok(serde_json::from_slice(&data)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}
pub(super) fn update_library(
    change: impl FnOnce(&mut Vec<Book>, &mut Vec<String>),
) -> io::Result<(Vec<Book>, Vec<String>)> {
    let path = state_path().ok_or_else(|| io::Error::other("Нет домашней папки"))?;
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    let guard = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(dir.join("books.lock"))?;
    guard.lock()?;
    let mut books = read_library(&path)?;
    let mut folders = explicit_folders()?;
    let old_folders = folders.clone();
    change(&mut books, &mut folders);
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut temp, &books)?;
    let folders_path = dir.join("library-folders.json");
    let write_folders = |names: &[String]| -> io::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut file, names)?;
        file.persist(&folders_path)?;
        Ok(())
    };
    if folders != old_folders {
        write_folders(&folders)?
    }
    if let Err(e) = temp.persist(&path) {
        if folders != old_folders {
            write_folders(&old_folders)?
        }
        return Err(e.error);
    }
    Ok((books, folders))
}
pub fn remember(book: &Book) -> io::Result<()> {
    update(|books| {
        books.retain(|b| !b.same(book));
        books.insert(0, book.clone())
    })
    .map(drop)
}
type SourceParagraph = (String, bool, Vec<(String, String)>);
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Data {
    pub info: Info,
    pub description: String,
    pub language: String,
    pub publisher: String,
    pub year: String,
    pub paragraphs: Vec<SourceParagraph>,
    pub blocks: Vec<(usize, String)>,
    pub images: Vec<(usize, String, String)>,
    pub targets: std::collections::HashMap<String, usize>,
    pub error: String,
    pub members: Vec<String>,
    pub flux: Option<android::Archive>,
}

pub(super) fn read_native(
    b: &Book,
    path: &Path,
    dir: &Path,
    mode: formats::Mode,
    cover_only: bool,
) -> Result<Data, String> {
    let book = formats::read(path, &b.format(), mode)?;
    if let Some(png) = book.cover {
        let thumb = dir.join("cover.png");
        if cover_only {
            fs::write(thumb, png).map_err(|e| e.to_string())?;
        } else if let Some(dest) = b.cover().filter(|p| !p.exists()) {
            if fs::write(&thumb, png).is_ok() {
                let _ = cache_cover(&dest, &thumb);
            }
        }
    }
    Ok(Data {
        info: Info {
            title: book.title,
            author: book.author,
            series: book.series,
            number: book.number,
        },
        description: book.description,
        publisher: book.publisher,
        language: book.language,
        year: book.year,
        paragraphs: book.paragraphs,
        blocks: book.blocks,
        images: book.images,
        targets: book.targets,
        ..Default::default()
    })
}

pub fn helper(b: &Book, action: &str, dir: &Path) -> Result<Data, String> {
    if action == "list" {
        return Ok(Data {
            members: formats::book_members(&b.path)?,
            ..Default::default()
        });
    }
    if matches!(b.format().as_str(), "fb2" | "epub") {
        let mode = match action {
            "info" | "cover" => Some(formats::Mode::Metadata),
            "text" => Some(formats::Mode::Text),
            "rich-text" => Some(formats::Mode::Illustrated),
            "unpack" if !b.member.is_empty() => {
                let data = formats::read_member(&b.path, &b.member)?;
                fs::write(dir.join(format!("entry.{}", b.format())), data)
                    .map_err(|e| e.to_string())?;
                return Ok(Data::default());
            }
            _ => None,
        };
        if let Some(mode) = mode {
            return read_native(b, &resolve(b, dir)?, dir, mode, action == "cover");
        }
    }
    #[cfg(windows)]
    let python = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("runtime/python.exe")))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("python.exe"));
    #[cfg(not(windows))]
    let python = std::env::var_os("TFIND_PREVIEW_PYTHON")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_file())
        .or_else(omni_reader::books_python)
        .unwrap_or_else(|| PathBuf::from("python3"));
    let file = dir.join("result.json");
    let _ = fs::remove_file(&file);
    let mut cmd = Command::new(python);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .args([
            "-I",
            "-B",
            "-c",
            concat!(
                include_str!("page_images.py"),
                "\n",
                include_str!("extract.py")
            ),
        ])
        .arg(&b.path)
        .arg(action)
        .arg(dir)
        .arg(&b.member)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Python 3 · {e}"))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(s)) if s.success() => break,
            Ok(None) if start.elapsed() < Duration::from_secs(30) => {
                std::thread::sleep(Duration::from_millis(12))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Не удалось подготовить книгу за 30 с".into());
            }
        }
    }
    if fs::metadata(&file).map_or(true, |m| m.len() > 96 * 1024 * 1024) {
        return Err("Превышен размер текстового индекса".into());
    }
    let data: Data = serde_json::from_slice(&fs::read(&file).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&file);
    if !data.error.is_empty() {
        return Err(data.error);
    }
    if let Some(dest) = b
        .cover()
        .filter(|_| action != "cover" && dir.join("cover.png").is_file())
    {
        if !dest.exists() {
            let _ = cache_cover(&dest, &dir.join("cover.png"));
        }
    }
    Ok(data)
}
pub fn cache_cover(dest: &Path, source: &Path) -> io::Result<()> {
    let parent = dest
        .parent()
        .ok_or_else(|| io::Error::other("Нет папки обложек"))?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    io::copy(&mut fs::File::open(source)?, temp.as_file_mut())?;
    temp.persist(dest)?;
    Ok(())
}
pub fn resolve(b: &Book, dir: &Path) -> Result<PathBuf, String> {
    if b.member.is_empty() {
        return Ok(b.path.clone());
    }
    let path = dir.join(format!("entry.{}", b.format()));
    if !path.is_file() {
        helper(b, "unpack", dir)?;
    }
    Ok(path)
}

#[derive(Default)]
pub struct Report {
    pub roots: Vec<PathBuf>,
    pub added: usize,
    pub duplicate: usize,
    pub relinked: Vec<Relink>,
    pub skipped: usize,
    pub error: String,
}
// Renames are discovered off the UI thread. Only move a catalog entry if
// a missing file and one new file in the same folder match unambiguously.
// Do not replace metadata or notes from a concurrent reading session.
pub struct Relink {
    old: PathBuf,
    new: PathBuf,
    fingerprint: String,
}

pub fn merge_import(list: &mut Vec<Book>, added: Vec<Book>, links: &[Relink]) -> usize {
    let identity = |b: &Book| (b.path.clone(), b.member.clone());
    let mut known = list.iter().map(identity).collect::<HashSet<_>>();
    let by_old: HashMap<_, _> = links.iter().map(|l| (&l.old, l)).collect();
    for b in list.iter_mut().filter(|b| b.member.is_empty()) {
        if let Some(link) = by_old.get(&b.path) {
            if link.fingerprint == b.fingerprint && known.insert((link.new.clone(), String::new()))
            {
                b.path.clone_from(&link.new);
            }
        }
    }
    let before = list.len();
    list.extend(added.into_iter().filter(|b| known.insert(identity(b))));
    list.len() - before
}

pub enum Progress {
    Scanning(usize, usize, String),
    Done(Vec<Book>, Report),
}
pub struct Import {
    pub rx: mpsc::Receiver<Progress>,
    cancel: Arc<AtomicBool>,
}
impl Drop for Import {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
impl Import {
    pub fn start(paths: Vec<PathBuf>, known: &[Book]) -> Self {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let mut seen: HashSet<_> = known
            .iter()
            .map(|b| (b.path.clone(), b.member.clone()))
            .collect();
        let mut hashes: HashSet<_> = known
            .iter()
            .filter(|b| !b.fingerprint.is_empty())
            .map(|b| b.fingerprint.clone())
            .collect();
        let mut originals = HashMap::new();
        for b in known
            .iter()
            .filter(|b| b.member.is_empty() && !b.fingerprint.is_empty())
        {
            originals
                .entry(b.fingerprint.clone())
                .and_modify(|candidate| *candidate = None)
                .or_insert_with(|| Some(b.path.clone()));
        }
        std::thread::spawn(move || {
            let mut matches: HashMap<String, Option<PathBuf>> = HashMap::new();
            let mut queue = paths
                .into_iter()
                .map(|p| (p, PathBuf::new(), 0))
                .collect::<Vec<_>>();
            let mut books = vec![];
            let mut report = Report::default();
            let mut scanned = 0;
            let mut candidates = Vec::new();
            let _ = tx.send(Progress::Scanning(0, 0, "Поиск книг".into()));
            while let Some((path, relative, depth)) = queue.pop() {
                if flag.load(Ordering::Relaxed) {
                    return;
                }
                scanned += 1;
                if scanned % 128 == 0 {
                    let _ = tx.send(Progress::Scanning(candidates.len(), 0, "Поиск книг".into()));
                }
                if scanned > 30_000 {
                    report.error = "Достигнут предел одной операции".into();
                    break;
                }
                if depth == 0 && (!path.exists() || path.is_symlink()) {
                    report.error = format!("Недоступно · {}", path.display());
                    report.skipped += 1;
                    continue;
                }
                if path.is_symlink() || depth > 32 {
                    report.skipped += 1;
                    continue;
                }
                if path.is_dir() {
                    let relative = relative.join(path.file_name().unwrap_or_default());
                    let Ok(entries) = fs::read_dir(&path) else {
                        report.error = format!("Нет доступа · {}", path.display());
                        report.skipped += 1;
                        continue;
                    };
                    if depth == 0 {
                        if let Ok(root) = fs::canonicalize(&path) {
                            report.roots.push(root)
                        }
                    }
                    for entry in entries.take(30_001) {
                        if flag.load(Ordering::Relaxed) {
                            return;
                        }
                        let Ok(e) = entry else {
                            report.skipped += 1;
                            continue;
                        };
                        if queue.len() >= 30_000 {
                            report.error = "Слишком много объектов".into();
                            break;
                        }
                        if !e.file_name().to_string_lossy().starts_with('.') {
                            queue.push((e.path(), relative.clone(), depth + 1))
                        }
                    }
                    continue;
                }
                if !supported(&path) || !path.is_file() {
                    report.skipped += 1;
                    continue;
                }
                candidates.push((path, relative));
            }
            // Expand archives before counting work so the progress bar also
            // advances for a single ZIP containing hundreds of books.
            let mut pending = Vec::new();
            'files: for (path, relative) in candidates {
                if flag.load(Ordering::Relaxed) {
                    return;
                }
                let path = fs::canonicalize(&path).unwrap_or(path);
                let mut src = Book::new(path);
                src.source_folder = relative.to_string_lossy().to_string();
                let members = if src.format() == "zip" {
                    let _ = tx.send(Progress::Scanning(pending.len(), 0, src.title()));
                    let Ok(dir) = tempfile::tempdir() else { break };
                    match helper(&src, "list", dir.path()) {
                        Ok(data) if !data.members.is_empty() => data.members,
                        result => {
                            report.skipped += 1;
                            report.error =
                                result.err().unwrap_or("В ZIP нет доступных книг".into());
                            continue;
                        }
                    }
                } else {
                    vec![String::new()]
                };
                for member in members {
                    if flag.load(Ordering::Relaxed) {
                        return;
                    }
                    let mut b = src.clone();
                    b.member = member;
                    b.text = b.only_text();
                    if !seen.insert((b.path.clone(), b.member.clone())) {
                        report.duplicate += 1;
                        continue;
                    }
                    if !b.member.is_empty() {
                        let folder = b.file().parent().unwrap_or(Path::new(""));
                        b.source_folder = Path::new(&b.source_folder)
                            .join(folder)
                            .to_string_lossy()
                            .into_owned();
                    }
                    if pending.len() >= 5000 {
                        report.error = "Достигнут предел одной операции".into();
                        break 'files;
                    }
                    pending.push(b);
                }
            }
            let total = pending.len();
            // The serial collector preserves traversal order and duplicate
            // selection. Only metadata and thumbnail extraction are parallel.
            let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(3));
            let mut jobs = pending.into_iter().enumerate();
            while jobs.len() > 0 {
                if flag.load(Ordering::Relaxed) {
                    return;
                }
                let results = std::thread::scope(|scope| {
                    let mut batch = Vec::new();
                    for (i, b) in jobs.by_ref().take(workers) {
                        if i == 0 && tx.send(Progress::Scanning(0, total, b.title())).is_err() {
                            return vec![];
                        }
                        batch.push((i, scope.spawn(move || prepare(b))));
                    }
                    batch
                        .into_iter()
                        .map(|(i, job)| (i, job.join().unwrap_or_default()))
                        .collect::<Vec<_>>()
                });
                for (i, result) in results {
                    let title = result.as_ref().map(Book::title).unwrap_or_default();
                    if tx.send(Progress::Scanning(i + 1, total, title)).is_err() {
                        return;
                    }
                    match result {
                        None => report.skipped += 1,
                        Some(b)
                            if !b.fingerprint.is_empty()
                                && !hashes.insert(b.fingerprint.clone()) =>
                        {
                            if b.member.is_empty() && originals.contains_key(&b.fingerprint) {
                                matches
                                    .entry(b.fingerprint)
                                    .and_modify(|candidate| *candidate = None)
                                    .or_insert(Some(b.path));
                            }
                            report.duplicate += 1
                        }
                        Some(b) => books.push(b),
                    }
                }
            }
            for (fingerprint, next) in matches {
                if flag.load(Ordering::Relaxed) {
                    return;
                }
                let (Some(Some(old)), Some(new)) = (originals.remove(&fingerprint), next) else {
                    continue;
                };
                if old.parent() != new.parent()
                    || ext(&old) != ext(&new)
                    || !fs::symlink_metadata(&old)
                        .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
                    || !fs::symlink_metadata(&new).is_ok_and(|m| m.is_file())
                {
                    continue;
                }
                report.relinked.push(Relink {
                    old,
                    new,
                    fingerprint,
                });
                report.duplicate -= 1;
            }
            report.added = books.len();
            let _ = tx.send(Progress::Done(books, report));
        });
        Self { rx, cancel }
    }
}

fn prepare(mut b: Book) -> Option<Book> {
    let dir = if b.only_text() && b.member.is_empty() {
        None
    } else {
        Some(tempfile::tempdir().ok()?)
    };
    let path = if let Some(dir) = &dir {
        if !b.only_text() {
            if let Ok(data) = helper(&b, "info", dir.path()) {
                b.info = data.info;
                b.publisher = data.publisher;
                b.language = data.language;
                b.year = data.year;
                b.description = data.description;
            }
        }
        resolve(&b, dir.path()).ok()?
    } else {
        b.path.clone()
    };
    if fs::metadata(&path).is_ok_and(|m| m.len() <= 16 * 1024 * 1024) {
        if let Ok(data) = fs::read(&path) {
            let mut h = DefaultHasher::new();
            data.hash(&mut h);
            b.fingerprint = format!("{}-{:x}", data.len(), h.finish());
        }
    }
    if !b.source_folder.is_empty() {
        b.folders.push(b.source_folder.clone())
    }
    Some(b)
}

#[cfg(test)]
mod import_tests {
    use super::*;
    #[test]
    fn rename_keeps_position_and_notes_without_merging_copies_or_stale_records() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("А.txt");
        let b = dir.path().join("Б.txt");
        let c = dir.path().join("В.txt");
        fs::write(&a, "Книга про море").unwrap();
        let scan = |known: &[Book]| {
            let job = Import::start(vec![dir.path().to_owned()], known);
            loop {
                if let Progress::Done(books, report) = job
                    .rx
                    .recv_timeout(std::time::Duration::from_secs(8))
                    .unwrap()
                {
                    return (books, report);
                }
            }
        };
        // Import normally: on macOS a temporary folder can be reached as
        // both /var and /private/var, and on Windows the importer normalizes drives.
        let (mut initial, _) = scan(&[]);
        assert_eq!(initial.len(), 1);
        let mut original = initial.pop().unwrap();
        let initial_path = original.path.clone();
        original.pos = 7;
        original.marks.push(Mark {
            comment: "Море".into(),
            ..Mark::default()
        });
        fs::copy(&a, &b).unwrap();
        let mut list = vec![original.clone()];
        assert!(scan(&list).1.relinked.is_empty());
        fs::rename(&a, &c).unwrap();
        assert!(scan(&list).1.relinked.is_empty());
        fs::remove_file(&b).unwrap();
        let (added, r) = scan(&list);
        assert!(added.is_empty());
        assert_eq!((r.relinked.len(), r.duplicate), (1, 0));
        list[0].pos = 9;
        merge_import(&mut list, added, &r.relinked);
        assert_eq!(list[0].pos, 9);
        assert_eq!(list[0].path, fs::canonicalize(c).unwrap());
        assert_eq!(list[0].marks[0].comment, "Море");
        original.fingerprint = "different edition".into();
        let mut stale = vec![original];
        merge_import(&mut stale, vec![], &r.relinked);
        assert_eq!(stale[0].path, initial_path);
        assert!(scan(&stale).1.relinked.is_empty());
    }
    #[test]
    fn progress_counts_processed_books_including_duplicates() {
        let root = tempfile::tempdir().unwrap();
        for n in 0..12 {
            fs::write(
                root.path().join(format!("{n}.txt")),
                format!("Том {}", n % 8),
            )
            .unwrap();
        }
        let scan = Import::start(vec![root.path().to_owned()], &[]);
        let mut ticks = Vec::new();
        loop {
            match scan.rx.recv_timeout(Duration::from_secs(8)).unwrap() {
                Progress::Scanning(done, total, _) if total > 0 => {
                    assert_eq!(total, 12);
                    ticks.push(done);
                }
                Progress::Scanning(..) => (),
                Progress::Done(books, report) => {
                    assert_eq!((books.len(), report.duplicate), (8, 4));
                    break;
                }
            }
        }
        assert_eq!(ticks, (0..=12).collect::<Vec<_>>());
    }
}
