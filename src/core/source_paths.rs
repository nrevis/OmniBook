//! Explicitly added folders are scan roots. Virtual collections and the
//! Android import cache never grant permission to scan their parents.
use super::*;

pub struct Sources(pub PathBuf);

impl Sources {
    pub fn load(&self) -> io::Result<Vec<PathBuf>> {
        let data = match fs::read(&self.0) {
            Ok(data) => data,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let roots: Vec<PathBuf> = serde_json::from_slice(&data)?;
        if roots.len() > 256 || roots.iter().any(|p| !p.is_absolute()) {
            return Err(io::Error::other("Проверьте список папок"));
        }
        Ok(roots)
    }
    pub fn change(&self, edit: impl FnOnce(&mut Vec<PathBuf>)) -> io::Result<()> {
        let dir = self.0.parent().unwrap();
        fs::create_dir_all(dir)?;
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.0.with_extension("lock"))?;
        lock.try_lock()
            .map_err(|_| io::Error::other("Список папок занят"))?;
        let mut roots = self.load()?;
        edit(&mut roots);
        roots.sort();
        roots.dedup();
        if roots.len() > 256 {
            return Err(io::Error::other("Достигнут предел 256 папок"));
        }
        let mut f = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut f, &roots)?;
        f.as_file().sync_all()?;
        f.persist(&self.0)?;
        Ok(())
    }
    pub fn add(&self, paths: Vec<PathBuf>) -> io::Result<()> {
        if paths.is_empty() {
            return Ok(());
        }
        self.change(|v| v.extend(paths))
    }
}
