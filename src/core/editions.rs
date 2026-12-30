//! Match files in a background scan, then apply those facts to the live
//! catalog. Readers are free to change notes and positions during a scan.
use super::{ext, Book, Report};
use crate::source_identity::{identify, identify_book, Stamp};
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

type Slot = (PathBuf, String);
fn slot(b: &Book) -> Slot {
    (b.path.clone(), b.member.clone())
}

#[derive(Clone, PartialEq, Eq)]
struct Revision {
    sha: String,
    fingerprint: String,
    stamp: Option<Stamp>,
}
impl From<&Book> for Revision {
    fn from(b: &Book) -> Self {
        Self {
            sha: b.content_hash.clone(),
            fingerprint: b.fingerprint.clone(),
            stamp: b.source_stamp.clone(),
        }
    }
}

impl Book {
    pub fn same_source(&self, b: &Self) -> bool {
        self.path == b.path && self.member == b.member
    }

    pub fn same(&self, b: &Self) -> bool {
        self.same_source(b) && self.compatible(b)
    }

    fn compatible(&self, b: &Self) -> bool {
        if !self.content_hash.is_empty() && !b.content_hash.is_empty() {
            return self.content_hash == b.content_hash;
        }
        if !self.previous_editions.is_empty()
            && b.content_hash.is_empty()
            && b.fingerprint.is_empty()
        {
            return false;
        }
        self.fingerprint.is_empty() || b.fingerprint.is_empty() || self.fingerprint == b.fingerprint
    }

    /// The stamp belongs to the outer file. The digest is always of the
    /// book itself, even when several books share a ZIP.
    pub(crate) fn identify_file(&mut self, file: &Path, flag: &AtomicBool) -> Option<()> {
        let stamp = Stamp::at(&self.path)?;
        let (id, fingerprint) = identify_book(file, || !flag.load(Ordering::Relaxed))?;
        if Stamp::at(&self.path)? != stamp {
            return None;
        }
        self.source_stamp = Some(stamp);
        self.cover_id = if !self.content_hash.is_empty() || !self.fingerprint.is_empty() {
            Some(self.cover_key())
        } else {
            u64::from_str_radix(&id.hash[..16], 16).ok()
        };
        self.content_hash = id.hash;
        self.fingerprint = fingerprint;
        Some(())
    }

    /// A file replaced since the last scan must not open with the old
    /// edition's positions, quotes or voice overrides. A timestamp change
    /// alone is not evidence that the book changed.
    pub(super) fn check_edition(&self, file: &Path) -> Result<(), String> {
        if self.content_hash.is_empty() && self.fingerprint.is_empty() {
            return Ok(());
        }
        if self.source_stamp.is_some() && self.source_stamp == Stamp::at(&self.path) {
            return Ok(());
        }
        let matches = if self.content_hash.is_empty() {
            identify_book(file, || true).is_some_and(|(_, key)| key == self.fingerprint)
        } else {
            identify(file, None, &mut vec![0; 65536], || true)
                .is_some_and(|id| id.hash == self.content_hash)
        };
        if !matches {
            return Err("Файл книги изменился или недоступен. Обновите библиотеку (F5) или добавьте файл заново.".into());
        }
        Ok(())
    }

    /// Move only source fields. Do not copy stale reading data back from a worker.
    fn attach(&mut self, new: &Book) {
        if !self.same_source(new) || !new.source_folder.is_empty() {
            if !self.source_folder.is_empty() && self.source_folder != new.source_folder {
                self.folders.retain(|v| v != &self.source_folder);
            }
            if !new.source_folder.is_empty() && !self.folders.contains(&new.source_folder) {
                self.folders.push(new.source_folder.clone());
            }
            self.source_folder.clone_from(&new.source_folder);
        }
        if self.cover_id.is_none() {
            self.cover_id = Some(self.cover_key());
        }
        self.path.clone_from(&new.path);
        self.member.clone_from(&new.member);
        self.source_stamp.clone_from(&new.source_stamp);
        self.content_hash.clone_from(&new.content_hash);
        self.fingerprint.clone_from(&new.fingerprint);
    }

    fn replace_edition(&mut self, new: &Book) {
        let mut history = std::mem::take(&mut self.previous_editions);
        let mut next = match history.iter().position(|old| old.compatible(new)) {
            Some(i) => {
                let mut saved = history.remove(i);
                saved.attach(new);
                saved
            }
            None => new.clone(),
        };
        std::mem::swap(self, &mut next);
        history.push(next);
        self.previous_editions = history;
    }
}

pub(super) struct Change {
    expected: Revision,
    found: Book,
}

#[derive(Default)]
pub(super) struct Changes(HashMap<Slot, Change>);

impl Changes {
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn merge(&self, list: &mut Vec<Book>, added: Vec<Book>) -> usize {
        let mut occupied = list.iter().map(slot).collect::<HashSet<_>>();
        for b in list.iter_mut() {
            let Some(change) = self.0.get(&slot(b)) else {
                continue;
            };
            let new = &change.found;
            if change.expected != Revision::from(&*b)
                || (!b.same_source(new) && !occupied.insert(slot(new)))
            {
                continue;
            }
            if b.compatible(new) {
                b.attach(new);
            } else {
                b.replace_edition(new);
            }
        }
        // The user may have kept a separate copy of the previous edition.
        // Recover its own reading data when it is added under another name.
        let mut history = HashMap::new();
        for (i, book) in list.iter().enumerate() {
            for old in &book.previous_editions {
                if !old.content_hash.is_empty() {
                    history
                        .entry((old.content_hash.clone(), old.format()))
                        .and_modify(|candidate| *candidate = None)
                        .or_insert(Some(i));
                }
            }
        }
        let before = list.len();
        for b in added {
            if !occupied.insert(slot(&b)) {
                continue;
            }
            if let Some(Some(i)) = history.remove(&(b.content_hash.clone(), b.format())) {
                let editions = &mut list[i].previous_editions;
                if let Some(j) = editions.iter().position(|old| {
                    old.content_hash == b.content_hash && old.format() == b.format()
                }) {
                    let mut old = editions.remove(j);
                    old.attach(&b);
                    list.push(old);
                    continue;
                }
            }
            list.push(b);
        }
        list.len() - before
    }
}

// One old edition and one new source are both required. Do not infer moves
// from access errors, different formats, or duplicate copies on disk.
pub(super) struct Index {
    known: HashMap<Slot, Revision>,
    by_hash: HashMap<String, Vec<Slot>>,
    legacy: HashMap<String, Vec<Slot>>,
    copies: HashMap<Slot, Option<Book>>,
    archived: HashSet<String>,
    recovered: HashMap<String, Option<Book>>,
    new_hashes: HashSet<String>,
}
impl Index {
    pub(super) fn new(known: &[Book]) -> Self {
        let mut by_hash = HashMap::<_, Vec<_>>::new();
        let mut legacy = HashMap::<_, Vec<_>>::new();
        for b in known {
            if !b.content_hash.is_empty() {
                by_hash
                    .entry(b.content_hash.clone())
                    .or_default()
                    .push(slot(b));
            } else if !b.fingerprint.is_empty() {
                legacy
                    .entry(b.fingerprint.clone())
                    .or_default()
                    .push(slot(b));
            }
        }
        Self {
            known: known.iter().map(|b| (slot(b), Revision::from(b))).collect(),
            by_hash,
            legacy,
            copies: HashMap::new(),
            archived: known
                .iter()
                .flat_map(|b| &b.previous_editions)
                .map(|b| b.content_hash.clone())
                .collect(),
            recovered: HashMap::new(),
            new_hashes: HashSet::new(),
        }
    }

    pub(super) fn unchanged(&self, b: &Book) -> bool {
        self.known.get(&slot(b)).is_some_and(|r| {
            !r.sha.is_empty() && r.stamp.is_some() && r.stamp == Stamp::at(&b.path)
        })
    }

    pub(super) fn record(&mut self, b: Book, added: &mut Vec<Book>, report: &mut Report) {
        let key = slot(&b);
        if let Some(old) = self.known.get(&key) {
            let replaced = if old.sha.is_empty() {
                !old.fingerprint.is_empty() && old.fingerprint != b.fingerprint
            } else {
                old.sha != b.content_hash
            };
            if replaced {
                report.editions += 1;
            } else {
                report.duplicate += 1;
            }
            self.new_hashes.insert(b.content_hash.clone());
            report.changes.0.insert(
                key,
                Change {
                    expected: old.clone(),
                    found: b,
                },
            );
            return;
        }

        let mut matches = self
            .by_hash
            .get(&b.content_hash)
            .into_iter()
            .flatten()
            .chain(self.legacy.get(&b.fingerprint).into_iter().flatten());
        if let Some(old) = matches.next() {
            report.duplicate += 1;
            if matches.next().is_none() {
                self.copies
                    .entry(old.clone())
                    .and_modify(|pair| *pair = None)
                    .or_insert(Some(b));
            } else {
                report.ambiguous += 1;
            }
        } else if self.archived.contains(&b.content_hash) {
            report.duplicate += 1;
            self.recovered
                .entry(b.content_hash.clone())
                .and_modify(|candidate| *candidate = None)
                .or_insert(Some(b));
        } else if self.new_hashes.insert(b.content_hash.clone()) {
            added.push(b);
        } else {
            report.duplicate += 1;
        }
    }

    pub(super) fn finish(self, added: &mut Vec<Book>, report: &mut Report, flag: &AtomicBool) {
        for (hash, candidate) in self.recovered {
            if self.new_hashes.contains(&hash) {
                continue;
            }
            if let Some(b) = candidate {
                added.push(b);
                report.duplicate -= 1;
            } else {
                report.ambiguous += 1;
            }
        }
        for (old, found) in self.copies {
            if flag.load(Ordering::Relaxed) {
                return;
            }
            let replaced = report.changes.0.get(&old).is_some_and(|change| {
                !change.expected.sha.is_empty() && change.expected.sha != change.found.content_hash
            });
            if !replaced
                && !old
                    .0
                    .symlink_metadata()
                    .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
            {
                continue;
            }
            let Some(found) = found else {
                report.ambiguous += 1;
                continue;
            };
            let original = &self.known[&old];
            let file = if old.1.is_empty() {
                &old.0
            } else {
                Path::new(&old.1)
            };
            if ext(file) != found.format()
                || (!original.fingerprint.is_empty() && original.fingerprint != found.fingerprint)
                || Stamp::at(&found.path) != found.source_stamp
            {
                continue;
            }
            if replaced {
                added.push(found);
            } else {
                report.changes.0.insert(
                    old,
                    Change {
                        expected: original.clone(),
                        found,
                    },
                );
                report.relinked += 1;
            }
            report.duplicate -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{merge_import, Import, Mark, Progress};
    use std::fs;
    use std::hash::{DefaultHasher, Hash, Hasher};
    use std::time::Duration;

    fn scan(list: &mut Vec<Book>, paths: &[&Path]) -> Report {
        let job = Import::start(paths.iter().map(|p| p.to_path_buf()).collect(), list);
        loop {
            if let Progress::Done(added, report) =
                job.rx.recv_timeout(Duration::from_secs(30)).unwrap()
            {
                merge_import(list, added, &report);
                return report;
            }
        }
    }

    #[test]
    fn small_book_fingerprint_survives_incremental_hashing_and_migration() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("first.txt");
        let text = "Маяк".repeat(18_423).into_bytes();
        fs::write(&file, &text).unwrap();
        let mut h = DefaultHasher::new();
        text.hash(&mut h);
        let mut book = Book::new(file.canonicalize().unwrap());
        book.fingerprint = format!("{}-{:x}", text.len(), h.finish());
        book.pos = 7;
        let old_cover = book.cover();
        let mut list = vec![book];
        let r = scan(&mut list, &[root.path()]);
        assert_eq!((r.editions, r.added), (0, 0));
        assert_eq!(list[0].content_hash.len(), 64);
        assert_eq!(list[0].pos, 7);
        assert_eq!(list[0].cover(), old_cover);
        assert!(!scan(&mut list, &[root.path()]).has_changes());
    }

    #[test]
    fn replacement_and_restore_keep_editions_separate_and_reject_stale_writes() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("маяк.txt");
        fs::write(&path, "Лето").unwrap();
        let mut list = vec![];
        scan(&mut list, &[d.path()]);
        list[0].pos = 3;
        list[0].marks.push(Mark {
            comment: "Про лето".into(),
            ..Default::default()
        });
        let summer = list[0].clone();
        fs::write(&path, "Зима!").unwrap();
        assert!(summer.check_edition(&path).is_err());
        assert_eq!(scan(&mut list, &[d.path()]).editions, 1);
        assert!(!list[0].same(&summer));
        assert_eq!(list[0].pos, 0);
        assert!(list[0].marks.is_empty());
        assert_ne!(list[0].cover(), summer.cover());
        list[0].pos = 5;
        let data = serde_json::to_string(&list).unwrap();
        let mut restored: Vec<Book> = serde_json::from_str(&data).unwrap();
        fs::write(&path, "Лето").unwrap();
        assert_eq!(scan(&mut restored, &[d.path()]).editions, 1);
        assert_eq!(restored[0].pos, 3);
        assert_eq!(restored[0].marks[0].comment, "Про лето");
        assert_eq!(restored[0].cover(), summer.cover());
        assert_eq!(restored[0].previous_editions.len(), 1);
        assert_eq!(restored[0].previous_editions[0].pos, 5);
        assert!(restored[0].previous_editions[0]
            .previous_editions
            .is_empty());
    }

    #[test]
    fn uniquely_moved_large_book_keeps_live_reading_data_and_user_folders() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let old = a.path().join("large.txt");
        fs::File::create(&old)
            .unwrap()
            .set_len(17 * 1024 * 1024)
            .unwrap();
        let mut list = vec![];
        scan(&mut list, &[a.path(), b.path()]);
        list[0].pos = 12;
        list[0].folders.push("Мои книги".into());
        let next = b.path().join("renamed.txt");
        let copy = b.path().join("copy.txt");
        fs::rename(&old, &next).unwrap();
        fs::copy(&next, &copy).unwrap();
        let r = scan(&mut list, &[a.path(), b.path()]);
        assert_eq!((r.ambiguous, r.relinked, r.added), (1, 0, 0));
        assert_eq!(scan(&mut list, &[&next]).relinked, 1);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].pos, 12);
        assert_eq!(list[0].path, next.canonicalize().unwrap());
        assert!(list[0].folders.iter().any(|f| f == "Мои книги"));
    }

    #[test]
    fn ambiguous_historical_files_require_an_explicit_choice() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("новая.txt");
        fs::write(&path, "Издание I").unwrap();
        let mut list = vec![];
        scan(&mut list, &[d.path()]);
        list[0].pos = 4;
        fs::write(&path, "Издание II").unwrap();
        scan(&mut list, &[d.path()]);
        let chosen = d.path().join("первая.txt");
        fs::write(&chosen, "Издание I").unwrap();
        fs::copy(&chosen, d.path().join("вторая.txt")).unwrap();
        assert_eq!(scan(&mut list, &[d.path()]).ambiguous, 1);
        assert_eq!(list.len(), 1);
        scan(&mut list, &[&chosen]);
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].pos, 4);
        assert_eq!(list[1].path, chosen.canonicalize().unwrap());
        assert!(list[0].previous_editions.is_empty());
    }

    #[test]
    fn old_edition_can_be_found_under_a_new_name_during_the_same_scan() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("маяк.txt");
        let moved = d.path().join("маяк старый.txt");
        fs::write(&path, "Издание I").unwrap();
        let mut list = vec![];
        scan(&mut list, &[d.path()]);
        list[0].pos = 2;
        fs::rename(&path, &moved).unwrap();
        fs::write(&path, "Издание II").unwrap();
        scan(&mut list, &[d.path()]);
        assert_eq!(list.len(), 2);
        let current = list
            .iter()
            .find(|b| b.path == path.canonicalize().unwrap())
            .unwrap();
        let archived = list
            .iter()
            .find(|b| b.path == moved.canonicalize().unwrap())
            .unwrap();
        assert_eq!((current.pos, archived.pos), (0, 2));
        assert!(!scan(&mut list, &[d.path()]).has_changes());
    }
}
