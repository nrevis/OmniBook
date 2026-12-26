pub fn books_python() -> Option<std::path::PathBuf> {
    for version in (10..=16).rev() {
        let home = std::path::PathBuf::from("/opt/homebrew");
        let packages = home.join(format!("lib/python3.{version}/site-packages"));
        let python = home.join(format!("bin/python3.{version}"));
        if python.is_file()
            && packages.join("PIL").is_dir()
            && packages.join("rarfile.py").is_file()
        {
            return Some(python);
        }
    }
    None
}
