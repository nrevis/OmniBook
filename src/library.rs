//! Persistent desktop state. All operations run in order on one worker.
//! Native dialogs and drag-and-drop are the only source of new filesystem paths.
use super::*;
use std::collections::{hash_map::DefaultHasher, HashSet};
use std::hash::{Hash, Hasher};
use std::time::{SystemTime, UNIX_EPOCH};

fn identity(b: &Book) -> String {
    let mut h = DefaultHasher::new();
    (&b.path, &b.member).hash(&mut h);
    format!("{:016x}", h.finish())
}
fn root() -> io::Result<PathBuf> {
    state_path()
        .and_then(|p| p.parent().map(Path::to_owned))
        .ok_or_else(|| io::Error::other("Нет профиля для хранения книг"))
}
fn sources() -> io::Result<source_paths::Sources> {
    Ok(source_paths::Sources(root()?.join("sources.json")))
}
fn sound_path() -> io::Result<PathBuf> {
    Ok(root()?.join("audiobooks.json"))
}
fn validate(active: &str, v: &Value) -> io::Result<()> {
    if v["id"].as_str() != Some(active) {
        return Err(io::Error::other("Книга уже закрыта"));
    }
    Ok(())
}
fn select(id: &str) -> io::Result<Book> {
    library()?
        .into_iter()
        .find(|b| identity(b) == id)
        .ok_or_else(|| io::Error::other("Обновите библиотеку"))
}
struct Cursor {
    id: String,
    text: String,
    // Prefix checkpoints bound each conversion, including on very long single lines.
    offsets: Vec<(usize, usize)>,
    graphic: u32,
}
impl Cursor {
    fn new(id: String, text: String) -> Self {
        let mut units = 0;
        let mut offsets = vec![(0, 0)];
        for (i, c) in text.char_indices() {
            if i - offsets.last().unwrap().0 >= 4096 {
                offsets.push((i, units))
            }
            units += c.len_utf16();
        }
        Self {
            id,
            text,
            offsets,
            graphic: 0,
        }
    }
    fn byte(&self, n: usize) -> usize {
        let (base, mut units) = self.offsets[self.offsets.partition_point(|p| p.1 <= n) - 1];
        for (i, c) in self.text[base..].char_indices() {
            units += c.len_utf16();
            if units > n {
                return base + i;
            }
        }
        self.text.len()
    }
    fn unit(&self, n: usize) -> usize {
        let (base, units) = self.offsets[self.offsets.partition_point(|p| p.0 <= n) - 1];
        let mut end = n.min(self.text.len());
        while !self.text.is_char_boundary(end) {
            end -= 1
        }
        units + self.text[base..end].encode_utf16().count()
    }
    fn marks(&self, b: &Book) -> Value {
        Value::Array(b.marks.iter().filter(|m|m.text==(self.graphic==0)).map(|m|{
            json!({"at":if m.text{self.unit(m.pos)}else{m.page.saturating_sub(1) as usize},"title":m.label,"note":m.comment,"excerpt":m.excerpt,"own":m.kind=="desktop"})
        }).collect())
    }
}
pub struct Library {
    current: Option<Cursor>,
    media: Media,
    tmp: tempfile::TempDir,
    pages: Option<tempfile::TempDir>,
    audio: audio_shelf::Shelf,
    loaded: bool,
    pub notify: Box<dyn Fn(Value) + Send>,
}
impl Library {
    pub fn new(media: Media) -> io::Result<Self> {
        Ok(Self {
            current: None,
            media,
            tmp: tempfile::tempdir()?,
            pages: None,
            audio: Default::default(),
            loaded: false,
            notify: Box::new(|_| {}),
        })
    }
    pub fn list(&mut self) -> io::Result<Value> {
        let mut rows = vec![];
        let mut files = std::collections::HashMap::new();
        for b in library()? {
            let id = identity(&b);
            let cover = b.cover().filter(|p| p.is_file()).map(|p| {
                let key = format!("/cover/{id}");
                files.insert(key.clone(), p);
                key
            });
            rows.push(json!({"id":id,"title":b.title(),"author":b.info.author,"series":b.info.series,
                "directory":b.path.parent().map(|p| p.to_string_lossy()),"groups":b.groups,"folders":b.folders,"fmt":b.format(),"pct":b.percent(),"last":b.last,"cover":cover,"marks":b.marks.len(),"time":b.seconds}));
        }
        let folders = sources()?.load()?;
        let mut m = self.media.lock().unwrap();
        m.retain(|p, _| !p.starts_with("/cover/"));
        m.extend(files);
        Ok(json!({"books":rows,"folders":folders}))
    }
    fn import(&mut self, paths: Vec<PathBuf>) -> io::Result<Value> {
        if paths.is_empty() {
            return Err(io::Error::other("Сначала выберите папку"));
        }
        let single = (paths.len() == 1 && paths[0].is_file())
            .then(|| paths[0].canonicalize().unwrap_or_else(|_| paths[0].clone()));
        let scan = Import::start(paths, &library()?);
        let mut last_update = None;
        while let Ok(progress) = scan.rx.recv() {
            if let Progress::Scanning(done, total, ref stage) = progress {
                let now = std::time::Instant::now();
                if done == total && total > 0
                    || last_update
                        .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(80))
                {
                    (self.notify)(json!({"progress":{"done":done,"total":total,"stage":stage}}));
                    last_update = Some(now);
                }
            }
            if let Progress::Done(added, r) = progress {
                let mut count = 0;
                let list = if added.is_empty() {
                    library()?
                } else {
                    update(|list| {
                        let mut seen: HashSet<_> = list.iter().map(identity).collect();
                        for b in added {
                            if seen.insert(identity(&b)) {
                                list.push(b);
                                count += 1
                            }
                        }
                    })?
                };
                sources()?.add(r.roots)?;
                let open = single.and_then(|path| {
                    let mut matches = list.iter().filter(|b| b.path == path);
                    let first = matches.next()?;
                    matches.next().is_none().then(|| identity(first))
                });
                let mut v = self.list()?;
                v["auto"] = json!(open);
                v["notice"] = json!(format!(
                    "Добавлено {count} · совпадений {} · пропущено {}  {}",
                    r.duplicate, r.skipped, r.error
                ));
                return Ok(v);
            }
        }
        Err(io::Error::other("Чтение папки прервано"))
    }
    fn open(&mut self, id: &str, spread: bool) -> io::Result<Value> {
        let b = select(id)?;
        if matches!(b.format().as_str(), "pdf" | "cbz" | "cbr") {
            let n = if b.graphic_page != 0 {
                b.graphic_page
            } else if b.text {
                1
            } else {
                b.page.max(1)
            };
            return self.page(id, n, spread).or_else(|error| {
                if n > 1 && error.kind() == io::ErrorKind::InvalidInput {
                    self.page(id, 1, spread)
                } else {
                    Err(error)
                }
            });
        }
        let dir = tempfile::tempdir()?;
        let file = resolve(&b, dir.path()).map_err(io::Error::other)?;
        let d = content::read(&b, &file, dir.path(), |_| None).map_err(io::Error::other)?;
        let c = Cursor::new(id.to_owned(), d.body);
        let mut pos = c.byte(c.unit(b.pos));
        if !b.context.is_empty() && !c.text[pos..].starts_with(&b.context) {
            if let Some((at, _)) = c
                .text
                .match_indices(&b.context)
                .min_by_key(|(at, _)| at.abs_diff(pos))
            {
                pos = at
            }
        }
        let chapters = d
            .chapters
            .iter()
            .map(|(name, at)| json!([name, c.unit(*at)]))
            .collect::<Vec<_>>();
        let mut out = json!({"id":id,"at":c.unit(pos),"chapters":chapters,"marks":c.marks(&b)});
        out["body"] = json!(c.text);
        self.current = Some(c);
        Ok(out)
    }
    fn page(&mut self, id: &str, n: u32, spread: bool) -> io::Result<Value> {
        let b = select(id)?;
        if !matches!(b.format().as_str(), "pdf" | "cbz" | "cbr") {
            return Err(io::Error::other("Нужна страничная книга"));
        }
        let scratch = tempfile::tempdir()?;
        let file = resolve(&b, scratch.path()).map_err(io::Error::other)?;
        let dir = tempfile::tempdir_in(self.tmp.path())?;
        let target = dir.path().join("page.png");
        let total = render_page(&file, &target, n)?;
        let second = dir.path().join("next.png");
        let mut warning = None;
        if spread && n < total {
            if let Err(error) = render_page(&file, &second, n + 1) {
                warning = Some(error.to_string());
            }
        }
        let mut c = Cursor::new(id.to_owned(), String::new());
        c.graphic = total;
        let key = format!("/page/{id}-{n}");
        let mut files = self.media.lock().unwrap();
        files.retain(|k, _| !k.starts_with("/page/"));
        files.insert(key.clone(), target);
        let mut out = json!({"id":id,"graphic":key,"pages":total,"at":n-1,"marks":c.marks(&b)});
        if let Some(message) = warning {
            out["warning"] = json!(message);
        } else if spread && n < total {
            let next_key = format!("/page/{id}-{}", n + 1);
            files.insert(next_key.clone(), second);
            out["graphicNext"] = json!(next_key);
        }
        self.pages = Some(dir);
        self.current = Some(c);
        Ok(out)
    }
    fn position(&mut self, v: &Value, mark: bool) -> io::Result<Value> {
        let c = self
            .current
            .as_ref()
            .ok_or_else(|| io::Error::other("Сначала откройте книгу"))?;
        validate(&c.id, v)?;
        let at = v["at"].as_u64().unwrap_or(0) as usize;
        let mut result = None;
        update(|rows| {
            let Some(b) = rows.iter_mut().find(|b| identity(b) == c.id) else {
                return;
            };
            b.text = c.graphic == 0;
            if b.text {
                b.pos = c.byte(at);
                b.text_bytes = c.text.len();
                b.context = c.text[b.pos..].chars().take(64).collect();
                b.total = (b.text_bytes.div_ceil(2500) as u32).max(1);
                b.page = (1 + b.pos as u32 / 2500).min(b.total);
            } else {
                b.total = c.graphic;
                b.page = (at.min(c.graphic.saturating_sub(1) as usize) as u32) + 1;
                b.graphic_total = b.total;
                b.graphic_page = b.page;
            }
            b.last = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            b.seconds = b
                .seconds
                .saturating_add(v["seconds"].as_u64().unwrap_or(0).min(300));
            if mark {
                let note = v["note"]
                    .as_str()
                    .unwrap_or("")
                    .trim()
                    .chars()
                    .take(4000)
                    .collect::<String>();
                let existing = b.marks.iter().position(|m| {
                    m.kind == "desktop"
                        && m.text == b.text
                        && if b.text {
                            m.pos == b.pos
                        } else {
                            m.page == b.page
                        }
                });
                if let Some(i) = existing {
                    if note.is_empty() {
                        b.marks.remove(i);
                    } else {
                        b.marks[i].comment = note
                    }
                } else {
                    let label = if b.text {
                        b.context.replace('\n', " ")
                    } else {
                        format!("Страница {}", b.page)
                    };
                    b.marks.push(Mark {
                        text: b.text,
                        pos: b.pos,
                        page: b.page,
                        label,
                        comment: note,
                        kind: "desktop".into(),
                        ..Default::default()
                    })
                }
            }
            result = Some(json!({"pct":b.percent(),"marks":c.marks(b),"last":b.last}))
        })?;
        result.ok_or_else(|| io::Error::other("Книга уже удалена из библиотеки"))
    }

    fn tracks(&mut self, mut paths: Vec<PathBuf>, refresh: bool) -> io::Result<Value> {
        use audio_shelf::*;
        self.audio = Shelf::load(&sound_path()?)?;
        self.loaded = true;
        let mut notice = String::new();
        if refresh {
            paths = self.audio.folders.clone();
            if paths.is_empty() {
                return Err(io::Error::other("Добавьте папку аудиокниг"));
            }
        }
        if !paths.is_empty() {
            let before = self.audio.tracks.len();
            let current = self.audio.current().cloned();
            let folders = paths
                .iter()
                .filter(|p| !p.is_symlink() && p.read_dir().is_ok())
                .filter_map(|p| p.canonicalize().ok())
                .collect::<Vec<_>>();
            let missing = if refresh {
                paths.len() - folders.len()
            } else {
                0
            };
            let (items, ignored) = collect(paths);
            self.audio.folders.extend(folders);
            self.audio.folders.sort();
            self.audio.folders.dedup();
            let mut seen: HashSet<_> = self.audio.tracks.iter().cloned().collect();
            let first = items.first().cloned();
            self.audio.tracks.extend(
                items
                    .into_iter()
                    .filter(|p| seen.insert(p.clone()))
                    .take(MAX_FILES.saturating_sub(before)),
            );
            if refresh {
                self.audio.tracks.sort_by(|a, b| natural(a, b));
            }
            let selected = if refresh { current } else { first.or(current) };
            if let Some(i) =
                selected.and_then(|path| self.audio.tracks.iter().position(|p| p == &path))
            {
                self.audio.index = i
            }
            self.audio.save(&sound_path()?)?;
            notice = format!(
                "Добавлено {} · пропущено {ignored} · недоступно папок {missing}",
                self.audio.tracks.len() - before
            )
        }
        let mut media = self.media.lock().unwrap();
        media.retain(|p, _| !p.starts_with("/sound/"));
        let tracks=self.audio.tracks.iter().enumerate().map(|(i,p)|{
            let key=format!("/sound/{i}-{}",self.audio.revision);
            media.insert(key.clone(),p.clone());
            json!({"name":name(p),"src":key,"time":self.audio.times.get(p),"marks":self.audio.marks.get(p)})
        }).collect::<Vec<_>>();
        Ok(
            json!({"tracks":tracks,"folders":self.audio.folders,"index":self.audio.index,"rate":self.audio.rate,"notice":notice}),
        )
    }
    fn listen(&mut self, v: &Value) -> io::Result<Value> {
        let i = v["index"].as_u64().unwrap_or(u64::MAX) as usize;
        if !self.loaded || i >= self.audio.tracks.len() {
            return Err(io::Error::other("Обновите список аудиокниг"));
        }
        let src = v["src"]
            .as_str()
            .ok_or_else(|| io::Error::other("Дорожка не выбрана"))?;
        if self.media.lock().unwrap().get(src) != self.audio.tracks.get(i) {
            return Err(io::Error::other("Очередь уже изменилась"));
        }
        self.audio.index = i;
        let position = v["time"]
            .as_f64()
            .unwrap_or_else(|| self.audio.position())
            .clamp(0., 1e8);
        self.audio.set_position(position);
        self.audio.rate = v["rate"].as_u64().unwrap_or(100).clamp(50, 300) as u16;
        let key = self.audio.tracks[i].clone();
        if v["mark"] == true {
            let marks = self.audio.marks.entry(key.clone()).or_default();
            if let Err(at) = marks.binary_search(&(position as u64)) {
                marks.insert(at, position as u64)
            }
        }
        self.audio.save(&sound_path()?)?;
        Ok(json!({"marks":self.audio.marks.get(&key)}))
    }
    pub fn run(&mut self, v: Value, paths: Vec<PathBuf>) -> io::Result<Value> {
        let id = v["id"].as_str().unwrap_or("");
        let action = v["action"].as_str().unwrap_or("");
        match action {
            "library" => self.list(),
            "refresh" => self.import(sources()?.load()?),
            "folder" | "books" => self.import(paths),
            "drop" => {
                let (music, books): (Vec<_>, Vec<_>) = paths
                    .into_iter()
                    .partition(|p| audio_shelf::supported(p) && p.is_file());
                if !music.is_empty() {
                    let mut data = self.tracks(music, false)?;
                    if !books.is_empty() {
                        data["library"] = self.import(books)?
                    }
                    Ok(data)
                } else {
                    self.import(books)
                }
            }
            "forget" => {
                let folder = v["folder"].as_str().unwrap_or("");
                sources()?.change(|list| list.retain(|p| p != Path::new(folder)))?;
                self.list()
            }
            "open" => self.open(id, v["spread"] == true),
            "page" => self.page(
                id,
                v["page"].as_u64().unwrap_or(1).clamp(1, 1_000_000) as u32,
                v["spread"] == true,
            ),
            "position" | "mark" => self.position(&v, action == "mark"),
            "sound" | "sounds" | "audioFolder" | "scanAudio" => {
                self.tracks(paths, action == "scanAudio")
            }
            "listen" => self.listen(&v),
            _ => Err(io::Error::other("Неизвестное действие")),
        }
    }
}

fn render_page(path: &Path, target: &Path, n: u32) -> io::Result<u32> {
    if let Some(exe) = bundled_python() {
        return bundled_page(exe, path, target, n);
    }
    #[cfg(windows)]
    return Err(io::Error::other(
        "Не найден runtime. Распакуйте комплект полностью",
    ));
    #[cfg(not(windows))]
    {
        let python = std::env::var_os("TFIND_PREVIEW_PYTHON")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && p.is_file())
            .or_else(omni_reader::books_python)
            .unwrap_or_else(|| "python3".into());
        bundled_page(python, path, target, n)
    }
}

fn bundled_page(exe: PathBuf, path: &Path, target: &Path, n: u32) -> io::Result<u32> {
    use std::process::Stdio;
    use std::time::{Duration, Instant};
    let mut cmd = std::process::Command::new(exe);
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
                include_str!("core/page_images.py"),
                "\n",
                include_str!("pages.py")
            ),
        ])
        .arg(path)
        .arg(target)
        .arg(n.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(status)) => {
                let message = match status.code() {
                    Some(10) => "Для чтения нужен пароль. Откройте копию без защиты",
                    Some(11) => "Нужен декодер RAR. Проверьте tar или установите UnRAR",
                    Some(12) => "В архиве нет поддерживаемых изображений",
                    Some(13) => "Нет такой страницы в книге",
                    Some(14) => "Страница слишком велика для безопасного открытия",
                    _ => "Не удалось прочитать страницу. Проверьте целостность файла",
                };
                return Err(io::Error::new(
                    if status.code() == Some(13) {
                        io::ErrorKind::InvalidInput
                    } else {
                        io::ErrorKind::Other
                    },
                    message,
                ));
            }
            Ok(None) if start.elapsed() < Duration::from_secs(30) => {
                std::thread::sleep(Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(io::Error::other(
                    "Страница недоступна или требует дополнительного декодера",
                ));
            }
        }
    }
    let out = child.wait_with_output()?;
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|size| *size >= n && target.is_file())
        .ok_or_else(|| io::Error::other("Не удалось открыть страницу"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cursor_round_trip_through_multibyte_checkpoints() {
        let c = Cursor::new(String::new(), "аз📖𐐷é\u{301}".repeat(1500));
        let mut unit = 0;
        for (byte, ch) in c.text.char_indices().step_by(127) {
            unit = c.text[..byte].encode_utf16().count();
            assert_eq!(c.unit(byte), unit);
            assert_eq!(c.byte(unit), byte);
            assert_eq!(c.byte(unit + ch.len_utf16() - 1), byte);
            assert_eq!(c.unit(byte + ch.len_utf8() - 1), unit);
        }
        assert!(unit > 4096);
        assert_eq!(c.byte(usize::MAX), c.text.len());
        assert_eq!(c.unit(usize::MAX), c.text.encode_utf16().count());
    }

    #[cfg(not(windows))]
    #[test]
    fn a_rescan_and_desktop_session_preserve_the_terminal_profile() {
        let dir = tempfile::tempdir().unwrap();
        let storage = tempfile::tempdir().unwrap();
        TEST_CATALOG.with(|p| p.replace(Some(storage.path().join("books.json"))));
        let file = dir.path().join("Мир.txt");
        let body = "Глава 1\n📖 Рассвет\nГлава 2\nСолнце";
        fs::write(&file, body).unwrap();
        let mut app = Library::new(Media::default()).unwrap();
        let data = app.import(vec![dir.path().to_owned()]).unwrap();
        let id = data["books"][0]["id"].as_str().unwrap();
        let view = app.open(id, false).unwrap();
        assert_eq!(view["body"], body);
        assert_eq!(
            view["chapters"][1][1],
            "Глава 1\n📖 Рассвет\n".encode_utf16().count()
        );
        let pos = "Глава 1\n📖 ".encode_utf16().count();
        let edit = json!({"id":id,"at":pos,"note":"Утро","seconds":5});
        let settings = json!({"fonts":{"size":24},"theme":"wasteland"});
        update(|rows| {
            let b = &mut rows[0];
            b.profile = Some(settings.clone());
            b.typography = serde_json::from_value(settings.clone()).unwrap();
            b.marks.push(Mark {
                text: true,
                pos: 0,
                label: "TUI".into(),
                ..Default::default()
            });
        })
        .unwrap();
        assert!(app.position(&json!({"id":"stale","at":0}), true).is_err());
        app.position(&edit, true).unwrap();
        let before = select(id).unwrap();
        assert_eq!(before.pos, "Глава 1\n📖 ".len());
        assert_eq!(before.profile, Some(settings.clone()));
        assert_eq!(serde_json::to_value(before.typography).unwrap(), settings);
        fs::write(dir.path().join("Продолжение.txt"), "Книга вторая").unwrap();
        let refresh = app.run(json!({"action":"refresh"}), vec![]).unwrap();
        assert_eq!(refresh["books"].as_array().unwrap().len(), 2);
        let reopened = app.open(id, false).unwrap();
        assert_eq!(reopened["at"], pos);
        assert_eq!(reopened["marks"][1]["note"], "Утро");
        let unmark = app.position(&json!({"id":id,"at":pos}), true).unwrap();
        assert_eq!(unmark["marks"].as_array().unwrap().len(), 1);
        assert_eq!(unmark["marks"][0]["title"], "TUI");
        assert_eq!(fs::read_to_string(file).unwrap(), body);
        let folder = dir.path().join("аудио");
        fs::create_dir(&folder).unwrap();
        for n in [10, 2] {
            fs::write(folder.join(format!("{n}.wav")), []).unwrap()
        }
        let queue = app.tracks(vec![folder.clone()], false).unwrap();
        assert_eq!(queue["tracks"][0]["name"], "2");
        app.listen(&json!({"index":0,"time":7.5,"mark":true,"src":queue["tracks"][0]["src"]}))
            .unwrap();
        fs::write(folder.join("1.wav"), []).unwrap();
        let rescan = app.tracks(vec![], true).unwrap();
        assert_eq!(rescan["index"], 1);
        assert!(app
            .listen(&json!({"index":0,"time":15,"src":queue["tracks"][0]["src"]}))
            .is_err());
        assert_eq!(rescan["tracks"][1]["time"], 7.5);
        assert_eq!(rescan["tracks"][1]["marks"], json!([7]));
    }
}
