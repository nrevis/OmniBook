//! Stable on-disk identification shared by the library and audio queue.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::hash::{DefaultHasher, Hasher};
use std::io::Read;
use std::path::Path;

// Cache only a complete read of a stable regular file. Including Unix inode
// and change time invalidates the cache for e.g. a same-size copy preserving mtime.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Stamp {
    size: u64,
    modified: (u64, u32),
    #[cfg(windows)]
    #[serde(default)]
    creation_time: u64,
    #[cfg(unix)]
    #[serde(default)]
    unix: (u64, u64, i64, i64),
}
impl Stamp {
    pub(crate) fn at(path: &Path) -> Option<Self> {
        Self::read(path.symlink_metadata().ok()?)
    }

    fn read(meta: fs::Metadata) -> Option<Self> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        #[cfg(windows)]
        use std::os::windows::fs::MetadataExt;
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
            #[cfg(windows)]
            creation_time: meta.creation_time(),
            #[cfg(unix)]
            unix: (meta.dev(), meta.ino(), meta.ctime(), meta.ctime_nsec()),
        })
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Identity {
    pub stamp: Stamp,
    pub hash: String,
}
pub(crate) fn identify(
    path: &Path,
    cached: Option<&Identity>,
    buffer: &mut [u8],
    keep_going: impl FnMut() -> bool,
) -> Option<Identity> {
    digest(path, cached, buffer, keep_going, None)
}

/// Retain the former small-book fingerprint as a migration key. All new
/// comparisons additionally use the complete SHA-256, including for large
/// books and uncompressed ZIP members. Both are streamed in one pass.
pub(crate) fn identify_book(
    path: &Path,
    keep_going: impl FnMut() -> bool,
) -> Option<(Identity, String)> {
    let mut legacy = DefaultHasher::new();
    let mut buffer = vec![0; 64 * 1024];
    let id = digest(path, None, &mut buffer, keep_going, Some(&mut legacy))?;
    let key = if id.stamp.size <= LEGACY_LIMIT {
        format!("{}-{:x}", id.stamp.size, legacy.finish())
    } else {
        id.hash.clone()
    };
    Some((id, key))
}

const LEGACY_LIMIT: u64 = 16 * 1024 * 1024;

fn digest(
    path: &Path,
    cached: Option<&Identity>,
    buffer: &mut [u8],
    mut keep_going: impl FnMut() -> bool,
    legacy: Option<&mut DefaultHasher>,
) -> Option<Identity> {
    let stamp = Stamp::read(path.symlink_metadata().ok()?)?;
    if let Some(hit) = cached.filter(|entry| entry.stamp == stamp) {
        return Some(hit.clone());
    }
    let mut file = fs::File::open(path).ok()?;
    let mut legacy = legacy.filter(|_| stamp.size <= LEGACY_LIMIT);
    if let Some(h) = &mut legacy {
        h.write_usize(stamp.size as usize);
    }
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
        if let Some(h) = &mut legacy {
            h.write(&buffer[..n]);
        }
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
