//! Local media queue, natural ordering and atomic updates shared by both interfaces.
use super::*;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::Read;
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
// Cache only a complete read of a stable regular file. Including Unix inode
// and change time invalidates the cache for e.g. a same-size copy preserving mtime.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Stamp {
    size: u64,
    modified: (u64, u32),
    #[cfg(unix)]
    #[serde(default)]
    unix: (u64, u64, i64, i64),
}
impl Stamp {
    fn read(meta: fs::Metadata) -> Option<Self> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        if !meta.is_file() {
            return None;
        }
        let modified = meta
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?;
        Some(Self {
            size: meta.len(),
            modified: (modified.as_secs(), modified.subsec_nanos()),
            #[cfg(unix)]
            unix: (meta.dev(), meta.ino(), meta.ctime(), meta.ctime_nsec()),
        })
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Identity {
    stamp: Stamp,
    hash: String,
}
fn identify(
    path: &Path,
    cached: Option<&Identity>,
    buffer: &mut [u8],
    mut keep_going: impl FnMut() -> bool,
) -> Option<Identity> {
    let stamp = Stamp::read(path.symlink_metadata().ok()?)?;
    if let Some(hit) = cached.filter(|entry| entry.stamp == stamp) {
        return Some(hit.clone());
    }
    let mut file = fs::File::open(path).ok()?;
    let mut digest = Sha256::new();
    let mut bytes = 0;
    loop {
        if !keep_going() {
            return None;
        }
        let n = file.read(buffer).ok()?;
        if n == 0 {
            break;
        }
        digest.update(&buffer[..n]);
        bytes += n as u64;
    }
    if bytes != stamp.size
        || Stamp::read(file.metadata().ok()?)? != stamp
        || Stamp::read(path.symlink_metadata().ok()?)? != stamp
    {
        return None;
    }
    Some(Identity {
        stamp,
        hash: format!("{:x}", digest.finalize()),
    })
}

pub struct Scanner {
    known: Vec<PathBuf>,
    cached: BTreeMap<PathBuf, Identity>,
}
#[derive(Default)]
pub struct Scan {
    pub tracks: Vec<PathBuf>,
    pub refresh: bool,
    pub(super) folders: Vec<PathBuf>,
    pub(super) offline: usize,
    pub(super) skipped: usize,
    pub(super) found: BTreeMap<PathBuf, Identity>,
    pub(super) missing: BTreeSet<PathBuf>,
}
impl Scanner {
    /// Only call on the import worker. Opening the saved queue never reads audio.
    pub fn scan(
        self,
        paths: Vec<PathBuf>,
        refresh: bool,
        mut progress: impl FnMut(usize, usize) -> bool,
    ) -> Option<Scan> {
        let folders: Vec<_> = paths
            .iter()
            .filter(|p| !p.is_symlink() && p.read_dir().is_ok())
            .filter_map(|p| p.canonicalize().ok())
            .filter(|p| p.to_str().is_some())
            .collect();
        let offline = if refresh {
            paths.len() - folders.len()
        } else {
            0
        };
        let (tracks, skipped) = collect(paths);
        let mut scan = Scan {
            tracks,
            folders,
            offline,
            refresh,
            skipped,
            ..Default::default()
        };
        let paths: BTreeSet<_> = self
            .known
            .into_iter()
            .chain(scan.tracks.iter().cloned())
            .collect();
        let total = paths.len();
        let mut buffer = vec![0; 256 * 1024];
        for (i, path) in paths.into_iter().enumerate() {
            if !progress(i, total) {
                return None;
            }
            if let Some(id) = identify(&path, self.cached.get(&path), &mut buffer, || {
                progress(i, total)
            }) {
                scan.found.insert(path, id);
            } else {
                scan.missing.insert(path);
            }
        }
        progress(total, total).then_some(scan)
    }
}
pub struct Update {
    pub first: Option<usize>,
    pub selected: usize,
    pub replaced_current: bool,
    pub notice: String,
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct History {
    path: PathBuf,
    time: Option<f64>,
    marks: Option<Vec<u64>>,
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
    pub(super) identities: BTreeMap<PathBuf, Identity>,
    pub missing: BTreeSet<PathBuf>,
    // A replacement at the old name must not inherit another recording's marks.
    pub(super) replaced: BTreeMap<String, Vec<History>>,
    pub rate: u16,
    /// False also for saved queues from versions predating per-folder playback.
    pub all_tracks: bool,
}
impl Shelf {
    pub fn scanner(&self) -> Scanner {
        Scanner {
            known: self.tracks.clone(),
            cached: self.identities.clone(),
        }
    }

    /// Apply file facts to *live* positions: playback and edits can continue
    /// during the worker's scan. Never guess between identical recordings.
    pub fn merge_scan(&mut self, mut scan: Scan, cursor: usize) -> Update {
        let before = self.tracks.len();
        let mut seen: HashSet<_> = self.tracks.iter().cloned().collect();
        let mut candidates = BTreeMap::<_, Vec<_>>::new();
        for (path, id) in &scan.found {
            candidates.entry(&id.hash).or_default().push(path);
        }
        let mut absent = BTreeMap::<_, Vec<_>>::new();
        let mut replaced_current = false;
        for (i, path) in self.tracks.iter().enumerate() {
            let Some(old) = self.identities.get(path) else {
                continue;
            };
            if scan.missing.contains(path) {
                absent.entry(old.hash.clone()).or_default().push(i);
            } else if scan.found.get(path).is_some_and(|id| id.hash != old.hash) {
                replaced_current |= self.index == i;
                let time = self.times.remove(path);
                let marks = self.marks.remove(path);
                if time.is_some() || marks.is_some() {
                    self.replaced
                        .entry(old.hash.clone())
                        .or_default()
                        .push(History {
                            path: path.clone(),
                            time,
                            marks,
                        });
                }
            }
        }
        let mut moved = 0;
        // Move the row before adding files so a rename also works at MAX_FILES.
        for (hash, rows) in &absent {
            let [index] = rows.as_slice() else { continue };
            let Some(&[new]) = candidates.get(hash).map(Vec::as_slice) else {
                continue;
            };
            if self.replaced.contains_key(hash)
                || seen.contains(new)
                || self.times.contains_key(new)
                || self.marks.contains_key(new)
            {
                continue;
            }
            let old = std::mem::replace(&mut self.tracks[*index], new.clone());
            seen.remove(&old);
            seen.insert(new.clone());
            self.identities.remove(&old);
            if let Some(time) = self.times.remove(&old) {
                self.times.insert(new.clone(), time);
            }
            if let Some(marks) = self.marks.remove(&old) {
                self.marks.insert(new.clone(), marks);
            }
            moved += 1;
        }
        let mut limited = false;
        for path in &scan.tracks {
            if seen.contains(path) {
                continue;
            }
            if self.tracks.len() >= MAX_FILES {
                limited = true;
                scan.skipped += 1;
                continue;
            }
            seen.insert(path.clone());
            self.tracks.push(path.clone());
        }
        self.replaced.retain(|hash, copies| {
            let Some(&[path]) = candidates.get(hash).map(Vec::as_slice) else {
                return true;
            };
            if !seen.contains(path)
                || absent.contains_key(hash)
                || self.times.contains_key(path)
                || self.marks.contains_key(path)
            {
                return true;
            }
            let Some(index) = copies
                .iter()
                .position(|old| &old.path == path)
                .or_else(|| (copies.len() == 1).then_some(0))
            else {
                return true;
            };
            let old = copies.remove(index);
            if let Some(time) = old.time {
                self.times.insert(path.clone(), time);
            }
            if let Some(marks) = old.marks {
                self.marks.insert(path.clone(), marks);
            }
            !copies.is_empty()
        });
        self.identities.extend(scan.found);
        self.identities.retain(|p, _| seen.contains(p));
        self.missing = scan
            .missing
            .into_iter()
            .filter(|p| seen.contains(p))
            .collect();
        if !scan.refresh {
            self.folders.extend(scan.folders);
            self.folders.sort();
            self.folders.dedup();
        }
        let current = self.current().cloned();
        let selected = self.tracks.get(cursor).cloned();
        if scan.refresh {
            self.tracks.sort_by(|a, b| natural(a, b));
        }
        let locate = |p: &PathBuf| self.tracks.iter().position(|q| q == p);
        self.index = current.as_ref().and_then(locate).unwrap_or_default();
        let first = if scan.refresh || moved > 0 {
            None
        } else {
            scan.tracks.first().and_then(locate)
        };
        let mut notice = format!("Добавлено {}", self.tracks.len() - before);
        if moved > 0 {
            notice.push_str(&format!(" · обновлено путей {moved}"));
        }
        if limited {
            notice.push_str(" · предел 5000 дорожек");
        }
        if scan.skipped > 0 {
            notice.push_str(&format!(" · пропущено {}", scan.skipped));
        }
        if scan.offline > 0 || !self.missing.is_empty() {
            notice = format!(
                "Недоступно дорожек {} · папок {} · {notice}",
                self.missing.len(),
                scan.offline
            );
        }
        Update {
            first,
            selected: selected.as_ref().and_then(locate).unwrap_or_default(),
            replaced_current,
            notice,
        }
    }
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
                (self.index + 1..self.tracks.len())
                    .find(|&i| !self.missing.contains(&self.tracks[i]))
            } else {
                (0..self.index)
                    .rev()
                    .find(|&i| !self.missing.contains(&self.tracks[i]))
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
            .filter(|(_, file)| !self.missing.contains(*file))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(shelf: &mut Shelf, root: &Path) -> Update {
        let scan = shelf
            .scanner()
            .scan(vec![root.to_owned()], true, |_, _| true)
            .unwrap();
        shelf.merge_scan(scan, shelf.index)
    }

    #[test]
    fn old_queue_is_upgraded_on_scan_and_unchanged_files_are_never_reread() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        let path = root.join("1.mp3");
        fs::write(&path, b"recording").unwrap();
        let store = root.join("shelf.json");
        fs::write(
            &store,
            serde_json::json!({"tracks":[path],"rate":120}).to_string(),
        )
        .unwrap();
        let mut shelf = Shelf::load(&store).unwrap();
        assert!(shelf.identities.is_empty());
        shelf.set_position(65.25);
        scan(&mut shelf, &root);
        shelf.save(&store).unwrap();
        let shelf = Shelf::load(&store).unwrap();
        let old = &shelf.identities[&path];
        let hit = identify(&path, Some(old), &mut [0; 20], || panic!("cache miss")).unwrap();
        assert_eq!(hit.hash, old.hash);
        assert_eq!(shelf.position(), 65.25);
        assert_eq!(shelf.rate, 120);
        fs::write(&path, b"an entirely different recording").unwrap();
        assert!(identify(&path, Some(old), &mut [0; 2], || false).is_none());
    }

    #[test]
    fn relink_retains_live_edits_and_both_selection_indices_across_folders() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        let source = root.join("A");
        let target = root.join("B");
        fs::create_dir(&source).unwrap();
        fs::create_dir(&target).unwrap();
        let old = source.join("01.mp3");
        let new = target.join("12.mp3");
        fs::write(&old, b"chapter one").unwrap();
        fs::write(target.join("3.mp3"), b"chapter two").unwrap();
        let mut shelf = Shelf::default();
        scan(&mut shelf, &root);
        shelf.set_position(3.);
        fs::rename(&old, &new).unwrap();
        let files = shelf
            .scanner()
            .scan(vec![source, target], true, |_, _| true)
            .unwrap();
        shelf.set_position(87.5);
        shelf.marks.insert(old.clone(), vec![34, 87]);
        let update = shelf.merge_scan(files, 1);
        assert_eq!(update.selected, 0);
        assert_eq!(shelf.index, 1);
        assert_eq!(shelf.current(), Some(&new));
        assert_eq!(shelf.position(), 87.5);
        assert_eq!(shelf.marks[&new], [34, 87]);
        assert!(!shelf.times.contains_key(&old));
        assert!(!shelf.marks.contains_key(&old));
        assert_eq!(shelf.tracks.len(), 2);
        assert!(shelf.missing.is_empty());
    }

    #[test]
    fn duplicate_candidates_do_not_take_marks_and_offline_rows_do_not_stop_playback() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        let old = root.join("2.mp3");
        fs::write(&old, b"chapter").unwrap();
        let mut shelf = Shelf::default();
        scan(&mut shelf, &root);
        shelf.set_position(8.);
        shelf.marks.insert(old.clone(), vec![8]);
        fs::rename(&old, root.join("1.mp3")).unwrap();
        fs::write(root.join("3.mp3"), b"chapter").unwrap();
        scan(&mut shelf, &root);
        assert!(shelf.missing.contains(&old));
        assert_eq!(shelf.current(), Some(&old));
        assert_eq!(shelf.position(), 8.);
        assert_eq!(shelf.marks.len(), 1);
        assert_eq!(shelf.marks[&old], [8]);
        shelf.index = 0;
        assert_eq!(shelf.adjacent(true), Some(2));
        shelf.all_tracks = true;
        shelf.index = 2;
        assert_eq!(shelf.adjacent(false), Some(0));
        fs::write(&old, b"chapter").unwrap();
        scan(&mut shelf, &root);
        assert!(shelf.missing.is_empty());
        assert_eq!(shelf.adjacent(false), Some(1));
    }

    #[test]
    fn same_name_replacement_keeps_each_recordings_own_history() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        let path = root.join("book.m4b");
        fs::write(&path, b"edition one").unwrap();
        let mut shelf = Shelf::default();
        scan(&mut shelf, &root);
        shelf.set_position(72.);
        shelf.marks.insert(path.clone(), vec![10, 70]);
        fs::write(&path, b"edition number two").unwrap();
        assert!(scan(&mut shelf, &root).replaced_current);
        assert_eq!(shelf.position(), 0.);
        assert!(shelf.marks.is_empty());
        shelf.set_position(9.);
        fs::write(&path, b"edition one").unwrap();
        scan(&mut shelf, &root);
        assert_eq!(shelf.position(), 72.);
        assert_eq!(shelf.marks[&path], [10, 70]);
    }
}
