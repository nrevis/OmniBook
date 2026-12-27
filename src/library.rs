//! Persistent desktop state. All operations run in order on one worker.
//! Native dialogs and drag-and-drop are the only source of new filesystem paths.
use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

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
fn speed_settings(write: Option<&Value>) -> io::Result<Value> {
    let path = root()?.join("speed-reading.json");
    let invalid = || io::Error::other("Некорректные настройки скорочтения");
    const LIMIT: u64 = 32768;
    if let Some(value) = write {
        let fields = value.as_object().ok_or_else(invalid)?;
        if fields.is_empty() || fields.values().any(|v| v.is_array() || v.is_object()) {
            return Err(invalid());
        }
        let data = serde_json::to_vec(value)?;
        if data.len() as u64 > LIMIT {
            return Err(invalid());
        }
        let dir = root()?;
        fs::create_dir_all(&dir)?;
        let mut file = tempfile::NamedTempFile::new_in(&dir)?;
        std::io::Write::write_all(&mut file, &data)?;
        file.persist(path)?;
        return Ok(Value::Bool(true));
    }
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Value::Null),
        Err(e) => return Err(e),
    };
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > LIMIT {
        return Err(invalid());
    }
    let value: Value = serde_json::from_reader(file)?;
    if !value.is_object() {
        return Err(invalid());
    }
    Ok(value)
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
    expected: Option<ReadingPoint>,
    id: String,
    index: omni_book_core::TextIndex,
    graphic: u32,
    // UTF-8 start of each PDF page when using the text layer.
    page_offsets: Vec<usize>,
}
impl Cursor {
    fn new(id: String, text: String) -> Self {
        Self {
            id,
            expected: None,
            index: omni_book_core::TextIndex::new(text),
            graphic: 0,
            page_offsets: vec![],
        }
    }
    fn text(&self) -> &str {
        self.index.text()
    }
    fn byte(&self, n: usize) -> usize {
        self.index.byte(n)
    }
    fn unit(&self, n: usize) -> usize {
        self.index.unit(n)
    }
    fn dialogue_spans(&self, b: &Book) -> Value {
        if b.cast.muted_colors || !native_format(b) {
            return Value::Array(Vec::new());
        }
        let script = dialogue::Script::parse(self.text(), &b.cast);
        Value::Array(
            script
                .cues
                .iter()
                .filter_map(|cue| {
                    let name = b.cast.resolve(&cue.name);
                    let slot = b.cast.color(name);
                    if name == dialogue::AUTHOR || slot == 4 {
                        return None;
                    }
                    Some(json!([
                        self.unit(cue.span.start),
                        self.unit(cue.span.end),
                        slot
                    ]))
                })
                .collect(),
        )
    }

    fn marks(&self, b: &Book) -> Value {
        Value::Array(
            b.marks
                .iter()
                .filter(|m| m.text == (self.graphic == 0))
                .map(|m| {
                    json!({"at":if m.text{self.unit(m.pos)}else{m.page.saturating_sub(1) as usize},
                "end":if m.text{self.unit(m.end)}else{0},"range":m.kind=="desktop-quote","color":m.color,
                "title":m.label,"note":m.comment,"excerpt":m.excerpt,"own":m.kind=="desktop"})
                })
                .collect(),
        )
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
    pub scanning: Arc<AtomicU64>,
    generation: u64,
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
            scanning: Arc::default(),
            generation: 0,
        })
    }
    pub fn list(&mut self) -> io::Result<Value> {
        let mut rows = vec![];
        let mut files = std::collections::HashMap::new();
        for (i, b) in library()?.into_iter().enumerate() {
            let id = identity(&b);
            let cover = b.cover().filter(|p| p.is_file()).map(|p| {
                let key = format!("/cover/{id}");
                files.insert(key.clone(), p);
                key
            });
            rows.push(json!({"id":id,"title":b.title(),"author":b.info.author,"series":b.info.series,"number":b.info.number,
                "directory":b.path.parent().map(|p| p.to_string_lossy()),"groups":b.groups,"folders":b.folders,"fmt":b.format(),"pct":b.percent(),"last":b.last,"added":b.added,"ordinal":i,"sourceKey":b.fingerprint,"cover":cover,"marks":b.marks.len(),"time":b.seconds}));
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
        // The serialized library worker cannot accept a second command during
        // a scan. The UI can revoke this token up to the commit boundary.
        self.generation += 1;
        let token = self.generation;
        self.scanning.store(token, Ordering::SeqCst);
        let cancelled = || io::Error::other("Добавление книг отменено");
        loop {
            if self.scanning.load(Ordering::SeqCst) != token {
                return Err(cancelled());
            }
            let progress = match scan.rx.recv_timeout(Duration::from_millis(80)) {
                Ok(p) => p,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    self.scanning.store(0, Ordering::SeqCst);
                    return Err(io::Error::other("Чтение папки прервано"));
                }
            };
            if let Progress::Scanning(done, total, ref stage) = progress {
                let now = std::time::Instant::now();
                if done == total && total > 0
                    || last_update
                        .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(80))
                {
                    (self.notify)(
                        json!({"progress":{"done":done,"total":total,"stage":stage,"token":token}}),
                    );
                    last_update = Some(now);
                }
            }
            if let Progress::Done(added, r) = progress {
                if self.scanning.swap(0, Ordering::SeqCst) != token {
                    return Err(cancelled());
                }
                let mut count = 0;
                let list = if added.is_empty() && r.relinked.is_empty() {
                    library()?
                } else {
                    update(|list| {
                        count = merge_import(list, added, &r.relinked);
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
                if !r.relinked.is_empty() {
                    v["notice"] = json!(format!(
                        "{} · обновлено путей {}",
                        v["notice"].as_str().unwrap_or_default(),
                        r.relinked.len()
                    ));
                }
                return Ok(v);
            }
        }
    }
    fn open(&mut self, id: &str, spread: bool) -> io::Result<Value> {
        let b = select(id)?;
        if b.format() == "pdf" && b.text {
            if let Ok(doc) = self.text(id, &b, None) {
                return Ok(doc);
            }
        }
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
        self.text(id, &b, None)
    }
    fn text(&mut self, id: &str, b: &Book, page: Option<u32>) -> io::Result<Value> {
        let dir = tempfile::tempdir()?;
        let file = resolve(b, dir.path()).map_err(io::Error::other)?;
        let d = content::read_with_media(b, &file, dir.path(), |_| None, true)
            .map_err(io::Error::other)?;
        let mut c = Cursor::new(id.to_owned(), d.body);
        if native_format(b) {
            c.expected = Some(b.into());
        }
        let mut pos = omni_book_core::restore_position(c.text(), b.pos, &b.context);
        if b.format() == "pdf" {
            c.page_offsets = d.chapters.iter().map(|(_, start)| *start).collect();
            if let Some(page) = page {
                let i =
                    (page.saturating_sub(1) as usize).min(c.page_offsets.len().saturating_sub(1));
                if c.page_offsets.partition_point(|start| *start <= pos) != i + 1 {
                    pos = c.page_offsets[i];
                }
            }
        }
        let chapters = d
            .chapters
            .iter()
            .map(|(name, at)| json!([name, c.unit(*at)]))
            .collect::<Vec<_>>();
        let links = d
            .links
            .into_iter()
            .map(|(from, name, to)| json!([c.unit(from), name, c.unit(to)]))
            .collect::<Vec<_>>();
        let mut out =
            json!({"id":id,"at":c.unit(pos),"chapters":chapters,"links":links,"marks":c.marks(b)});
        out["blocks"] = Value::Array(
            d.blocks
                .into_iter()
                .map(|(from, kind)| json!([c.unit(from), kind]))
                .collect(),
        );
        out["images"] = Value::Array(
            d.images
                .into_iter()
                .map(|(from, png, alt)| json!([c.unit(from), png, alt]))
                .collect(),
        );
        out["dialogues"] = c.dialogue_spans(b);
        out["body"] = json!(c.text());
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
            .as_mut()
            .ok_or_else(|| io::Error::other("Сначала откройте книгу"))?;
        validate(&c.id, v)?;
        let at = v["at"].as_u64().unwrap_or(0) as usize;
        let mut result = None;
        let mut written = None;
        update(|rows| {
            let Some(b) = rows.iter_mut().find(|b| identity(b) == c.id) else {
                return;
            };
            if c.expected
                .as_ref()
                .is_some_and(|point| *point != ReadingPoint::from(&*b))
            {
                result =
                    Some(json!({"pct":b.percent(),"marks":c.marks(b),"last":b.last,"stale":true}));
                return;
            }
            b.text = c.graphic == 0;
            if b.text {
                set_text_position(b, c.text(), c.byte(at));
                if !c.page_offsets.is_empty() {
                    b.graphic_page = c.page_offsets.partition_point(|start| *start <= b.pos) as u32;
                    b.graphic_total = c.page_offsets.len() as u32;
                }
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
            written = c.expected.as_ref().map(|_| ReadingPoint::from(&*b));
            result = Some(json!({"pct":b.percent(),"marks":c.marks(b),"last":b.last}))
        })?;
        if written.is_some() {
            c.expected = written;
        }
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
            self.generation += 1;
            let token = self.generation;
            self.scanning.store(token, Ordering::SeqCst);
            let mut last_update = None;
            let scan = self.audio.scanner().scan(paths, refresh, |done, total| {
                let now = std::time::Instant::now();
                if done == total
                    || last_update.is_none_or(|t| now.duration_since(t) >= Duration::from_millis(80))
                {
                    (self.notify)(
                        json!({"progress":{"done":done,"total":total,"stage":"Проверяю дорожки","token":token}}),
                    );
                    last_update = Some(now);
                }
                self.scanning.load(Ordering::SeqCst) == token
            });
            let running = self.scanning.swap(0, Ordering::SeqCst) == token;
            let Some(scan) = scan.filter(|_| running) else {
                return Err(io::Error::other("Проверка аудиокниг отменена"));
            };
            let update = self.audio.merge_scan(scan, self.audio.index);
            if let Some(first) = update.first {
                self.audio.index = first;
            }
            self.audio.save(&sound_path()?)?;
            notice = update.notice;
        }
        let mut order = (0..self.audio.tracks.len()).collect::<Vec<_>>();
        order.sort_by(|&a, &b| {
            natural(&self.audio.tracks[a], &self.audio.tracks[b])
                .then_with(|| self.audio.tracks[a].cmp(&self.audio.tracks[b]))
        });
        let mut files = std::collections::HashMap::new();
        let tracks = self
            .audio
            .tracks
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let key = format!("/sound/{i}-{}", self.audio.revision);
                files.insert(key.clone(), p.clone());
                let available = !self.audio.missing.contains(p) && p.is_file();
                json!({"name":name(p),"src":key,"folder":p.parent(),"available":available,"time":self.audio.times.get(p),"marks":self.audio.marks.get(p)})
            })
            .collect::<Vec<_>>();
        let mut media = self.media.lock().unwrap();
        media.retain(|p, _| !p.starts_with("/sound/"));
        media.extend(files);
        Ok(
            json!({"tracks":tracks,"folders":self.audio.folders,"index":self.audio.index,"order":order,"allTracks":self.audio.all_tracks,"rate":self.audio.rate,"notice":notice}),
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
        if let Some(all) = v["allTracks"].as_bool() {
            self.audio.all_tracks = all;
        }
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
    fn annotation(&self, v: &Value) -> io::Result<Value> {
        let c = self
            .current
            .as_ref()
            .filter(|c| c.graphic == 0)
            .ok_or_else(|| io::Error::other("Откройте текст книги"))?;
        validate(&c.id, v)?;
        let offset = |key: &str| {
            v[key]
                .as_u64()
                .map(|pos| c.byte(pos as usize))
                .ok_or_else(|| io::Error::other("Выделите фрагмент текста"))
        };
        let (pos, end) = (offset("at")?, offset("end")?);
        let color = |key: &str| match v.get(key) {
            None => Ok(None),
            Some(Value::Null) => Ok(Some(None)),
            Some(value) => value
                .as_u64()
                .filter(|v| *v <= 0xffffff)
                .map(|rgb| Some(Some(rgb as u32)))
                .ok_or_else(|| io::Error::other("Некорректный цвет цитаты")),
        };
        let edit = QuoteEdit {
            range: pos..end,
            note: v["note"].as_str().unwrap_or(""),
            color: color("color")?,
            previous: v["previous"].as_str(),
            previous_color: color("previousColor")?,
            remove: v["remove"] == true,
        };
        let mut result = Err(io::Error::other("Книга уже закрыта"));
        update(|rows| {
            if let Some(b) = rows.iter_mut().find(|b| identity(b) == c.id) {
                result = edit.apply(b, c.text()).map(|()| c.marks(b));
            }
        })?;
        result
    }
    fn edit(&self, id: &str, v: &Value) -> io::Result<Value> {
        let active = self
            .current
            .as_ref()
            .ok_or_else(|| io::Error::other("Откройте книгу"))?;
        validate(&active.id, v)?;
        let field = |key: &str| {
            v[key]
                .as_str()
                .map(|s| {
                    s.trim()
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(300)
                        .collect::<String>()
                })
                .ok_or_else(|| io::Error::other("Проверьте поля карточки"))
        };
        let (title, author, series, number, folder) = (
            field("title")?,
            field("author")?,
            field("series")?,
            field("number")?,
            field("folder")?,
        );
        let mut result = None;
        update(|rows| {
            if let Some(b) = rows.iter_mut().find(|b| identity(b) == id) {
                b.info = Info {
                    title,
                    author,
                    series,
                    number,
                };
                if !folder.is_empty() && !b.folders.contains(&folder) {
                    b.folders.push(folder);
                }
                result = Some(
                    json!({"title":b.title(),"author":b.info.author,"series":b.info.series,"number":b.info.number,"folders":b.folders}),
                );
            }
        })?;
        result.ok_or_else(|| io::Error::other("Книга уже удалена из библиотеки"))
    }
    pub fn run(&mut self, v: Value, paths: Vec<PathBuf>) -> io::Result<Value> {
        let id = v["id"].as_str().unwrap_or("");
        let action = v["action"].as_str().unwrap_or("");
        match action {
            "speedGet" => speed_settings(None),
            "speedSet" => speed_settings(Some(&v["value"])),
            "library" => {
                let mut list = self.list()?;
                if let Some(id) = v["auto"].as_str() {
                    if list["books"]
                        .as_array()
                        .is_some_and(|books| books.iter().any(|b| b["id"] == id))
                    {
                        list["auto"] = json!(id);
                    } else {
                        list["notice"] = json!("Книга больше не в библиотеке");
                    }
                }
                Ok(list)
            }
            "launchShelf" => {
                let mut child = std::process::Command::new(reader_path()?).spawn()?;
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                Ok(Value::Null)
            }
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
            "launchReader" => {
                let active = self
                    .current
                    .as_ref()
                    .ok_or_else(|| io::Error::other("Откройте книгу"))?;
                validate(&active.id, &v)?;
                if active.graphic != 0 || !native_format(&select(id)?) {
                    return Err(io::Error::other("Выберите TXT, Markdown, EPUB или FB2"));
                }
                // Only pass the catalog identity of the current text. The page
                // cannot choose an executable, a path or a command-line flag.
                let flag = if v["roles"] == true {
                    "--roles"
                } else {
                    "--book"
                };
                let mut child = std::process::Command::new(reader_path()?)
                    .args([flag, id])
                    .spawn()?;
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                self.current = None;
                self.pages = None;
                Ok(Value::Null)
            }
            "metadata" => self.edit(id, &v),
            "annotation" => self.annotation(&v),
            "forgetAudio" => {
                let i = v["index"].as_u64().unwrap_or(u64::MAX) as usize;
                if !self.loaded
                    || self.audio.folders.get(i).and_then(|p| p.to_str()) != v["folder"].as_str()
                    || i >= self.audio.folders.len()
                {
                    return Err(io::Error::other("Список папок изменился"));
                }
                let folder = self.audio.folders.remove(i);
                if let Err(e) = self.audio.save(&sound_path()?) {
                    self.audio.folders.insert(i, folder);
                    return Err(e);
                }
                Ok(json!({"folders":self.audio.folders}))
            }
            "pdfText" => {
                let b = select(id)?;
                if b.format() != "pdf" {
                    return Err(io::Error::other("Нужен PDF"));
                }
                self.text(id, &b, Some(b.graphic_page.max(1)))
            }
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
    fn classic_dialogue_ranges_use_utf16_and_respect_color_preferences() {
        let c = Cursor::new("x".into(), "👋\n— Кто здесь? — спросила Анна.".into());
        let mut b = Book::new("Тест.txt".into());
        b.cast.roles.entry("Анна".into()).or_default().color = Some(2);
        let end = "👋\n— Кто здесь?".encode_utf16().count();
        assert_eq!(c.dialogue_spans(&b), json!([[3, end, 2]]));
        b.cast.muted_colors = true;
        assert_eq!(c.dialogue_spans(&b), json!([]));
    }
    #[test]
    fn shared_speed_profile_round_trip_does_not_replace_valid_settings_on_error() {
        let dir = tempfile::tempdir().unwrap();
        TEST_CATALOG.with(|p| *p.borrow_mut() = Some(dir.path().join("books.json")));
        assert!(speed_settings(None).unwrap().is_null());
        let v = json!({"wpm": 403, "show_guide": false, "mode":"phrase"});
        assert_eq!(speed_settings(Some(&v)).unwrap(), json!(true));
        for broken in [
            json!({"wpm": []}),
            json!(false),
            json!({"key":"x".repeat(33000)}),
        ] {
            assert!(speed_settings(Some(&broken)).is_err());
        }
        assert_eq!(speed_settings(None).unwrap(), v);
    }

    #[test]
    fn late_browser_event_cannot_rewind_a_native_session() {
        let dir = tempfile::tempdir().unwrap();
        TEST_CATALOG.with(|p| *p.borrow_mut() = Some(dir.path().join("books.json")));
        let file = dir.path().join("book.txt");
        fs::write(&file, "Лёд 📖 и солнце").unwrap();
        let b = Book::new(file);
        let id = identity(&b);
        remember(&b).unwrap();
        let mut client = Library::new(Default::default()).unwrap();
        client.open(&id, false).unwrap();
        assert!(client
            .run(json!({"action":"launchReader","id":"--version"}), vec![])
            .is_err());
        let reply = client.position(&json!({"id":id, "at":7}), false).unwrap();
        assert_ne!(reply["stale"], true);
        let body = client.current.as_ref().unwrap().text().to_owned();
        let native_pos = body.find("солнце").unwrap();
        update(|rows| set_text_position(&mut rows[0], &body, native_pos)).unwrap();
        let reply = client.position(&json!({"id":id, "at":0}), false).unwrap();
        assert_eq!(reply["stale"], true);
        assert_eq!(select(&id).unwrap().pos, native_pos);
        let opened = client.open(&id, false).unwrap();
        assert_eq!(opened["at"], body[..native_pos].encode_utf16().count());
    }

    #[test]
    fn cursor_round_trip_through_multibyte_checkpoints() {
        let c = Cursor::new(String::new(), "аз📖𐐷é\u{301}".repeat(1500));
        let mut unit = 0;
        for (byte, ch) in c.text().char_indices().step_by(127) {
            unit = c.text()[..byte].encode_utf16().count();
            assert_eq!(c.unit(byte), unit);
            assert_eq!(c.byte(unit), byte);
            assert_eq!(c.byte(unit + ch.len_utf16() - 1), byte);
            assert_eq!(c.unit(byte + ch.len_utf8() - 1), unit);
        }
        assert!(unit > 4096);
        assert_eq!(c.byte(usize::MAX), c.text().len());
        assert_eq!(c.unit(usize::MAX), c.text().encode_utf16().count());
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
        let cancel = app.scanning.clone();
        app.notify = Box::new(move |v| {
            let token = v["progress"]["token"].as_u64().unwrap();
            assert!(token > 0);
            let _ = cancel.compare_exchange(token, 0, Ordering::SeqCst, Ordering::SeqCst);
        });
        assert!(app
            .import(vec![dir.path().to_owned()])
            .unwrap_err()
            .to_string()
            .contains("отменено"));
        assert!(library().unwrap().is_empty());
        assert!(sources().unwrap().load().unwrap().is_empty());
        app.notify = Box::new(|_| {});
        let data = app.import(vec![dir.path().to_owned()]).unwrap();
        assert!(data["books"][0]["added"].as_u64().unwrap() > 0);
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
        let mut quote = json!({"id":id,"at":pos-3,"end":pos+7,"note":"Цитата"});
        quote["color"] = json!(0x123456);
        let marks = app.annotation(&quote).unwrap();
        assert_eq!(marks[1]["color"], 0x123456);
        assert_eq!(marks[1]["excerpt"], "📖 Рассвет");
        assert_eq!(select(id).unwrap().pos, "Глава 1\n📖 ".len());
        assert!(app.annotation(&quote).is_err());
        quote["previous"] = json!("Цитата");
        quote["note"] = json!("Правка");
        quote["previousColor"] = json!(0);
        assert!(app.annotation(&quote).is_err());
        quote["previousColor"] = json!(0x123456);
        quote["color"] = json!(0x1000000);
        assert!(app.annotation(&quote).is_err());
        quote["color"] = Value::Null;
        assert_eq!(app.annotation(&quote).unwrap()[1]["note"], "Правка");
        assert_eq!(select(id).unwrap().marks[1].color, None);
        quote["previousColor"] = Value::Null;
        quote["remove"] = json!(true);
        assert!(app.annotation(&quote).is_err());
        quote["previous"] = json!("Правка");
        let remaining = app.annotation(&quote).unwrap();
        assert_eq!(remaining.as_array().unwrap().len(), 1);
        assert_eq!(remaining[0]["title"], "TUI");
        assert_eq!(fs::read_to_string(file).unwrap(), body);
        let folder = dir.path().join("аудио");
        fs::create_dir(&folder).unwrap();
        for n in [10, 2] {
            fs::write(folder.join(format!("{n}.wav")), [n]).unwrap()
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
        assert_eq!(rescan["allTracks"], false);
        fs::rename(folder.join("2.wav"), folder.join("4.wav")).unwrap();
        let cancel = app.scanning.clone();
        app.notify = Box::new(move |_| {
            cancel.store(0, Ordering::SeqCst);
        });
        assert!(app.tracks(vec![], true).is_err());
        app.notify = Box::new(|_| {});
        assert_eq!(app.tracks(vec![], false).unwrap()["tracks"][1]["name"], "2");
        let linked = app.tracks(vec![], true).unwrap();
        assert_eq!(linked["tracks"].as_array().unwrap().len(), 3);
        assert_eq!(linked["tracks"][1]["name"], "4");
        assert_eq!(linked["tracks"][1]["time"], 7.5);
        assert_eq!(linked["tracks"][1]["marks"], json!([7]));
        assert_eq!(linked["tracks"][1]["available"], true);
        fs::rename(folder.join("4.wav"), folder.join("4.offline")).unwrap();
        let offline = app.tracks(vec![], true).unwrap();
        assert_eq!(offline["tracks"][1]["available"], false);
        assert_eq!(offline["tracks"][1]["marks"], json!([7]));
        let floor = &rescan["folders"][0];
        app.run(
            json!({"action":"forgetAudio","index":0,"folder":floor}),
            vec![],
        )
        .unwrap();
        let after = app.tracks(vec![], false).unwrap();
        assert_eq!(after["folders"], json!([]));
        assert_eq!(after["tracks"][1]["marks"], json!([7]));
        assert!(folder.join("1.wav").is_file());
    }
}
