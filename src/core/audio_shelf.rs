//! Local media queue, natural ordering and atomic updates shared by both interfaces.
use super::*;
use std::collections::{BTreeMap, HashSet};
use std::time::Instant;
pub const MAX_FILES: usize = 5000;
pub fn supported(path: &Path) -> bool {
    matches!(
        ext(path).as_str(),
        "mp3" | "m4a" | "m4b" | "aac" | "ogg" | "oga" | "flac" | "wav" | "opus"
    )
}
pub fn name(p: &Path) -> String {
    p.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .replace(char::is_control, " ")
}
pub fn natural(a: &Path, b: &Path) -> std::cmp::Ordering {
    let a = a.to_string_lossy().to_lowercase();
    let b = b.to_string_lossy().to_lowercase();
    let (mut x, mut y) = (a.as_str(), b.as_str());
    while !x.is_empty() && !y.is_empty() {
        let digit = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
        let (l, r) = (digit(x), digit(y));
        if l > 0 && r > 0 {
            let (left, right) = (
                x[..l].trim_start_matches('0'),
                y[..r].trim_start_matches('0'),
            );
            let cmp = (left.len(), left).cmp(&(right.len(), right));
            if !cmp.is_eq() {
                return cmp;
            }
            x = &x[l..];
            y = &y[r..];
        } else {
            let (i, j) = (x.chars().next().unwrap(), y.chars().next().unwrap());
            if i != j {
                return i.cmp(&j);
            }
            x = &x[i.len_utf8()..];
            y = &y[j.len_utf8()..];
        }
    }
    x.len().cmp(&y.len()).then_with(|| a.cmp(&b))
}
pub fn collect(paths: Vec<PathBuf>) -> (Vec<PathBuf>, usize) {
    let mut files = vec![];
    let mut pending = paths;
    let mut seen = HashSet::new();
    let mut skipped = 0;
    while let Some(p) = pending.pop() {
        if files.len() >= MAX_FILES || seen.len() >= 30000 {
            skipped += 1 + pending.len();
            break;
        }
        if p.is_symlink() {
            skipped += 1;
            continue;
        }
        let Ok(p) = p.canonicalize() else {
            skipped += 1;
            continue;
        };
        if !seen.insert(p.clone()) {
            continue;
        }
        if p.is_dir() {
            if let Ok(entries) = p.read_dir() {
                for e in entries.flatten() {
                    if pending.len() >= 30000 {
                        skipped += 1;
                        break;
                    }
                    if !e.file_name().to_string_lossy().starts_with('.') {
                        pending.push(e.path())
                    }
                }
            } else {
                skipped += 1
            }
        } else if supported(&p) && p.is_file() && p.to_str().is_some() {
            files.push(p)
        }
    }
    files.sort_by(|a, b| natural(a, b));
    (files, skipped)
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Shelf {
    pub revision: u64,
    pub folders: Vec<PathBuf>,
    pub tracks: Vec<PathBuf>,
    pub index: usize,
    pub times: BTreeMap<PathBuf, f64>,
    pub marks: BTreeMap<PathBuf, Vec<u64>>,
    pub rate: u16,
    /// False also for saved queues from versions predating per-folder playback.
    pub all_tracks: bool,
}
impl Shelf {
    pub fn load(path: &Path) -> io::Result<Self> {
        let mut book = match fs::read(path) {
            Ok(b) => serde_json::from_slice::<Self>(&b)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(e),
        };
        book.folders.retain(|p| p.is_absolute());
        book.folders.sort();
        book.folders.dedup();
        book.tracks.retain(|p| p.is_absolute() && supported(p));
        book.index = book.index.min(book.tracks.len().saturating_sub(1));
        if !(50..=300).contains(&book.rate) {
            book.rate = 100
        }
        Ok(book)
    }
    pub fn save(&mut self, path: &Path) -> io::Result<()> {
        let dir = path
            .parent()
            .ok_or_else(|| io::Error::other("Нет каталога"))?;
        fs::create_dir_all(dir)?;
        // A second reading window must never replace a newer queue or its marks.
        let guard = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(path.with_extension("lock"))?;
        let until = Instant::now() + Duration::from_millis(40);
        loop {
            match guard.try_lock() {
                Ok(()) => break,
                Err(fs::TryLockError::WouldBlock) if Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(2))
                }
                Err(e) => return Err(io::Error::other(format!("Список занят · {e}"))),
            }
        }
        if Self::load(path)?.revision != self.revision {
            return Err(io::Error::other("Список изменён в другом окне"));
        }
        let mut temp = tempfile::NamedTempFile::new_in(dir)?;
        self.revision = self.revision.wrapping_add(1);
        let result = (|| -> io::Result<()> {
            serde_json::to_writer(&mut temp, &*self)?;
            temp.as_file().sync_all()?;
            temp.persist(path)?;
            Ok(())
        })();
        let _ = guard.unlock();
        if result.is_err() {
            self.revision = self.revision.wrapping_sub(1);
        }
        result
    }
    pub fn current(&self) -> Option<&PathBuf> {
        self.tracks.get(self.index)
    }
    /// Return an index in the full list. Imports can append individual files
    /// out of order, so adjacent chapters need not occupy adjacent rows.
    pub fn adjacent(&self, forward: bool) -> Option<usize> {
        let current = self.current()?;
        if self.all_tracks {
            return if forward {
                (self.index + 1 < self.tracks.len()).then_some(self.index + 1)
            } else {
                self.index.checked_sub(1)
            };
        }
        let order = |a: &Path, b: &Path| {
            let cmp = natural(a, b).then_with(|| a.cmp(b));
            if forward {
                cmp
            } else {
                cmp.reverse()
            }
        };
        self.tracks
            .iter()
            .enumerate()
            .filter(|(_, file)| file.parent() == current.parent() && order(current, file).is_lt())
            .min_by(|(_, a), (_, b)| order(a, b))
            .map(|(index, _)| index)
    }
    pub fn position(&self) -> f64 {
        self.current()
            .and_then(|p| self.times.get(p).copied())
            .unwrap_or_default()
            .max(0.)
    }
    pub fn set_position(&mut self, sec: f64) {
        if let Some(path) = self.current().cloned() {
            self.times.insert(path, sec.max(0.));
        }
    }
}
