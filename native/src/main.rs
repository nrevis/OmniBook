#![cfg_attr(windows, windows_subsystem = "windows")]
//! The experimental reader owns its window, layout and catalog session. No
//! messaging, localhost server or web view is required to read a book.
use eframe::egui;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
include!("../../src/shared.rs");
mod roles;
mod shelf;
mod ui;

enum Request {
    Id(String),
    File(PathBuf),
}

struct Loaded {
    book: Book,
    document: omni_book_core::Document,
    script: dialogue::Script,
    saved: Option<ReadingPoint>,
}

fn load(request: Request) -> Result<Loaded, String> {
    let books = library().map_err(|e| e.to_string())?;
    let (mut book, existing) = match request {
        Request::Id(id) => (
            books
                .into_iter()
                .find(|b| identity(b) == id)
                .ok_or("Книга уже удалена. Обновите библиотеку.")?,
            true,
        ),
        Request::File(path) => {
            let path = path
                .canonicalize()
                .map_err(|e| format!("Файл недоступен · {e}"))?;
            match books
                .into_iter()
                .find(|b| b.member.is_empty() && b.path == path)
            {
                Some(b) => (b, true),
                None => (Book::new(path), false),
            }
        }
    };
    if !native_format(&book) {
        return Err("Для чтения выберите TXT, Markdown, EPUB или FB2".into());
    }
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let file = resolve(&book, dir.path())?;
    if !existing {
        book.identify_file(&file, &std::sync::atomic::AtomicBool::new(false))
            .ok_or("Не удалось проверить файл книги")?;
    }
    let text = content::read_with_media(&book, &file, dir.path(), |_| None, true)?;
    if !existing {
        book.info = text.info.clone();
    }
    let saved = existing.then(|| (&book).into());
    Ok(Loaded {
        script: dialogue::Script::parse(&text.body, &book.cast),
        book,
        document: text.with_info(()),
        saved,
    })
}

struct Session {
    book: Book,
    saved: Option<ReadingPoint>,
    last_save: Instant,
    last_change: Instant,
    previous: usize,
    stale: bool,
}
impl Session {
    fn new(book: Book, saved: Option<ReadingPoint>, position: usize) -> Self {
        Self {
            book,
            saved,
            last_save: Instant::now(),
            last_change: Instant::now(),
            previous: position,
            stale: false,
        }
    }

    fn save_cast(&mut self, text: &str, position: usize, cast: &dialogue::Cast) -> io::Result<()> {
        if self.saved.is_none() {
            self.store(text, position, false)?;
        }
        let mut result = Err(io::Error::other("Книга уже удалена"));
        update(|rows| {
            if let Some(book) = rows.iter_mut().find(|row| row.same(&self.book)) {
                if book.cast != self.book.cast {
                    self.book.cast.clone_from(&book.cast);
                    result = Err(io::Error::other(
                        "Голоса изменились в другом окне. Настройки перечитаны. Повторите правку.",
                    ));
                } else {
                    book.cast.clone_from(cast);
                    result = Ok(());
                }
            }
        })?;
        result?;
        self.book.cast.clone_from(cast);
        Ok(())
    }

    fn annotate(&mut self, text: &str, position: usize, edit: ui::Change) -> io::Result<()> {
        if self.saved.is_none() {
            self.store(text, position, false)?;
        }
        let mut result = Err(io::Error::other("Книга уже удалена"));
        update(|rows| {
            if let Some(book) = rows.iter_mut().find(|row| row.same(&self.book)) {
                result = edit.apply(book, text).map(|()| book.marks.clone());
            }
        })?;
        self.book.marks = result?;
        Ok(())
    }

    fn store(&mut self, text: &str, position: usize, mark: bool) -> io::Result<()> {
        if self.stale {
            return Err(io::Error::other(
                "Откройте книгу заново. Позиция изменена в другом окне.",
            ));
        }
        let mut next = None;
        let elapsed = self.last_save.elapsed().as_secs().min(300);
        update(|rows| {
            let b = match rows.iter_mut().find(|b| b.same_source(&self.book)) {
                Some(row)
                    if row.same(&self.book)
                        && self.saved.as_ref() == Some(&ReadingPoint::from(&*row)) =>
                {
                    row
                }
                None if self.saved.is_none() => {
                    rows.push(self.book.clone());
                    rows.last_mut().unwrap()
                }
                // A removal, rename or competing reader wins over late events.
                _ => return,
            };
            set_text_position(b, text, position);
            b.seconds = b.seconds.saturating_add(elapsed);
            b.last = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            if mark
                && !b
                    .marks
                    .iter()
                    .any(|m| m.text && m.pos == b.pos && m.kind == "desktop")
            {
                b.marks.push(Mark {
                    text: true,
                    pos: b.pos,
                    page: b.page,
                    label: b.context.replace('\n', " "),
                    kind: "desktop".into(),
                    ..Default::default()
                });
            }
            if mark {
                self.book.marks.clone_from(&b.marks);
            }
            next = Some(ReadingPoint::from(&*b));
        })?;
        let Some(next) = next else {
            self.stale = true;
            return Err(io::Error::other(
                "Книга изменена в другом окне. Откройте её заново.",
            ));
        };
        self.saved = Some(next);
        self.last_save = Instant::now();
        Ok(())
    }
}

type Pending = mpsc::Receiver<Result<Loaded, String>>;
#[derive(Default)]
struct App {
    active: Option<(Session, ui::Reader)>,
    shelf: shelf::Shelf,
    show_roles: bool,
    pending: Option<Pending>,
    error: String,
    #[cfg(debug_assertions)]
    capture: Option<Instant>,
    #[cfg(debug_assertions)]
    requested: bool,
}

impl App {
    fn open(&mut self, ctx: &egui::Context, request: Request) {
        if let Some((session, reader)) = &mut self.active {
            if !session.stale {
                if let Err(e) = session.store(reader.text(), reader.position(), false) {
                    reader.notice(e.to_string());
                    return;
                }
            }
        }
        let (tx, rx) = mpsc::channel();
        let wake = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(load(request));
            wake.request_repaint();
        });
        self.pending = Some(rx);
        self.error.clear();
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.pending else { return };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("Не удалось открыть книгу".into()),
        };
        self.pending = None;
        match result {
            Ok(Loaded {
                book,
                document,
                script,
                saved,
            }) => {
                let position =
                    omni_book_core::restore_position(&document.body, book.pos, &book.context);
                let name = book.title();
                let mut reader = ui::Reader::from_context(ctx, name.clone(), document, position);
                reader.set_marks(&book.marks);
                reader.set_script(
                    script,
                    book.cast.clone(),
                    std::mem::take(&mut self.show_roles),
                );
                let session = Session::new(book, saved, position);
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("{name} · Rust")));
                self.active = Some((session, reader));
            }
            Err(error) => {
                if let Some((_, reader)) = &mut self.active {
                    reader.notice(error)
                } else {
                    self.error = error
                }
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll(ctx);
        if self.pending.is_some() {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.centered_and_justified(|ui| {
                    ui.spinner();
                });
            });
            return;
        }
        let mut choose = false;
        let mut back = false;
        if let Some((session, reader)) = &mut self.active {
            if ctx.input(|i| i.viewport().close_requested()) && reader.block_close() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            reader.show(ctx);
            if let Some((cast, text, position)) = reader.edited_cast() {
                if let Err(e) = session.save_cast(text, position, cast) {
                    reader.reset_cast(session.book.cast.clone(), e.to_string());
                }
            }
            if reader.take_back() && !reader.block_close() {
                if session.stale {
                    back = true;
                } else {
                    match session.store(reader.text(), reader.position(), false) {
                        Ok(()) => back = true,
                        Err(e) => reader.notice(e.to_string()),
                    }
                }
            }
            if let Some(change) = reader.take_change() {
                let result = session.annotate(reader.text(), reader.position(), change);
                if result.is_ok() {
                    reader.set_marks(&session.book.marks);
                }
                reader.finish_change(result);
                ctx.request_repaint();
            }
            choose |= reader.take_open();
            let position = reader.position();
            let mark = reader.add_bookmark();
            if position != session.previous {
                session.previous = position;
                session.last_change = Instant::now();
            }
            let dirty = session
                .saved
                .as_ref()
                .is_none_or(|s| !s.text || s.pos != position);
            let delay = Duration::from_millis(650);
            if mark || (dirty && !session.stale) {
                if mark || session.last_change.elapsed() >= delay || !ctx.input(|i| i.focused) {
                    match session.store(reader.text(), position, mark) {
                        Ok(()) if mark => {
                            reader.set_marks(&session.book.marks);
                            reader.notice("Закладка сохранена".into());
                        }
                        Err(e) => {
                            session.last_change = Instant::now();
                            reader.notice(e.to_string())
                        }
                        _ => {}
                    }
                } else {
                    ctx.request_repaint_after(delay.saturating_sub(session.last_change.elapsed()));
                }
            }
        } else if let Some(request) = self.shelf.show(ctx, &self.error) {
            self.open(ctx, request);
            return;
        }
        if back {
            self.active = None;
            self.shelf.reload();
            self.error.clear();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title("Библиотека".into()));
            ctx.request_repaint();
            return;
        }
        let dropped = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect::<Vec<_>>()
        });
        let path = if choose {
            rfd::FileDialog::new()
                .add_filter("Книги", &["txt", "md", "markdown", "fb2", "epub"])
                .pick_file()
        } else if dropped.is_empty() {
            None
        } else if self.active.is_none() {
            self.shelf.import(dropped, ctx);
            None
        } else if dropped.len() == 1 && dropped[0].is_file() {
            dropped.into_iter().next()
        } else {
            if let Some((_, r)) = &mut self.active {
                r.notice("Для добавления папок или нескольких книг вернитесь в библиотеку".into());
            }
            None
        };
        if let Some(path) = path {
            if !self.active.as_mut().is_some_and(|(_, r)| r.block_close()) {
                self.open(ctx, Request::File(path));
            }
        }
        #[cfg(debug_assertions)]
        if std::env::var_os("OMNI_BOOK_READER_SMOKE").is_some() {
            self.smoke(ctx);
        }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if let Some((session, reader)) = &mut self.active {
            if !session.stale && self.pending.is_none() {
                if let Err(e) = session.store(reader.text(), reader.position(), false) {
                    eprintln!("Не удалось сохранить позицию · {e}");
                }
            }
        }
    }
}

#[cfg(debug_assertions)]
impl App {
    // Capture only the test window's own framebuffer inside a disposable home.
    fn smoke(&mut self, ctx: &egui::Context) {
        // The illustration loader decodes outside the event loop. Give it
        // time to upload thumbnails before capturing the test window.
        if self.capture.is_none() {
            if let Some((_, reader)) = &mut self.active {
                let mode = std::env::var("OMNI_BOOK_READER_SMOKE").unwrap_or_default();
                reader.prepare_snapshot(ctx, &mode);
            }
            self.capture = Some(Instant::now());
        }
        if !self.requested
            && self
                .capture
                .is_some_and(|t| t.elapsed() >= Duration::from_millis(460))
        {
            self.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        let image = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = image {
            let mut data = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            for p in &image.pixels {
                data.extend_from_slice(&p.to_array()[..3]);
            }
            let shot = std::env::temp_dir().join("reader.ppm");
            use std::io::Write;
            fs::File::create_new(shot)
                .unwrap()
                .write_all(&data)
                .unwrap();
            if let Some((session, reader)) = &mut self.active {
                session
                    .store(reader.text(), reader.position(), true)
                    .unwrap();
                println!("ILLUSTRATIONS {}", reader.image_count());
                println!(
                    "READER OK {} {} {}",
                    identity(&session.book),
                    reader.position(),
                    reader.text().len()
                );
            } else {
                if self.error.is_empty() {
                    println!("SHELF OK");
                } else {
                    eprintln!("READER ERROR {}", self.error);
                }
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint_after(Duration::from_millis(15));
    }
}

fn main() -> eframe::Result {
    let mut args = std::env::args_os().skip(1);
    let first = args.next();
    let show_roles = first.as_deref() == Some(OsStr::new("--roles"));
    let request = match first {
        Some(v) if v == "--version" => {
            println!("Omni Book Reader {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some(v) if v == "--book" || show_roles => args
            .next()
            .and_then(|id| id.into_string().ok())
            .map(Request::Id),
        Some(v) => Some(Request::File(PathBuf::from(v))),
        None => None,
    };
    #[cfg(not(windows))]
    if let Some(python) = bundled_python() {
        std::env::set_var("TFIND_PREVIEW_PYTHON", python);
    }
    let size = if cfg!(debug_assertions)
        && std::env::var_os("OMNI_BOOK_READER_SMOKE").is_some()
        && std::env::var_os("OMNI_BOOK_COMPACT").is_some()
    {
        [420., 320.]
    } else {
        [990., 760.]
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(size)
            .with_min_inner_size([420., 320.]),
        ..Default::default()
    };
    eframe::run_native(
        "Библиотека",
        options,
        Box::new(move |cc| {
            let mut app = App {
                show_roles,
                ..App::default()
            };
            if let Some(request) = request {
                app.open(&cc.egui_ctx, request);
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        TEST_CATALOG.with(|p| *p.borrow_mut() = Some(dir.path().join("books.json")));
        let file = dir.path().join("Север.txt");
        fs::write(&file, "Глава 1\r\nСнег 📖 и солнце.\r\nГлава 2\r\nНочь").unwrap();
        (dir, file)
    }
    #[test]
    fn native_launch_is_reversible_and_never_touches_books() {
        let (_dir, _path) = fixture();
        assert!(!prefer_native());
        set_native(true).unwrap();
        assert!(prefer_native());
        set_native(false).unwrap();
        assert!(!prefer_native());
        assert!(!state_path().unwrap().exists());
    }
    #[test]
    fn changes_to_cast_do_not_overwrite_other_readers() {
        let (_dir, path) = fixture();
        let data = load(Request::File(path)).unwrap();
        let text = &data.document.body;
        let mut session = Session::new(data.book, data.saved, 0);
        let mut cast = dialogue::Cast {
            enabled: true,
            ..Default::default()
        };
        cast.assign(text, 0.."Глава".len(), Some("Саша".into()))
            .unwrap();
        session.save_cast(text, 0, &cast).unwrap();
        let id = identity(&session.book);
        let other = load(Request::Id(id.clone())).unwrap();
        assert_eq!(other.script.get(0).unwrap().name, "Саша");
        update(|rows| {
            rows[0].groups.push("Детям".into());
            rows[0].pos = "Глава".len();
        })
        .unwrap();
        cast.gap_ms = 300;
        session.save_cast(text, 0, &cast).unwrap();
        update(|rows| {
            rows[0].cast.gap_ms = 500;
        })
        .unwrap();
        assert!(session.save_cast(text, 0, &cast).is_err());
        let latest = load(Request::Id(id)).unwrap();
        assert_eq!(latest.book.cast.gap_ms, 500);
        assert_eq!(latest.book.pos, "Глава".len());
        assert_eq!(latest.book.groups, ["Детям"]);
        assert_eq!(session.book.cast, latest.book.cast);
    }

    #[test]
    fn native_round_trip_and_concurrent_metadata_preserve_position_and_marks() {
        let (_dir, path) = fixture();
        let Loaded {
            book,
            document,
            saved,
            ..
        } = load(Request::File(path)).unwrap();
        let id = identity(&book);
        let mut session = Session::new(book, saved, 0);
        let pos = document.body.find("солнце").unwrap();
        session.store(&document.body, pos, true).unwrap();
        update(|rows| {
            rows[0].groups.push("Избранное".into());
            rows[0].marks[0].comment = "Заметка".into();
        })
        .unwrap();
        session.store(&document.body, pos, true).unwrap();
        let reopened = load(Request::Id(id)).unwrap();
        assert_eq!(reopened.book.pos, pos);
        assert!(reopened.book.context.starts_with("солнце."));
        assert_eq!(reopened.book.marks.len(), 1);
        assert_eq!(reopened.book.marks[0].comment, "Заметка");
        assert_eq!(reopened.book.groups, ["Избранное"]);
        assert_eq!(reopened.book.marks[0].pos, pos);
    }
    #[test]
    fn late_window_never_rewinds_or_recreates_a_removed_book() {
        let (_dir, path) = fixture();
        let loaded = load(Request::File(path.clone())).unwrap();
        let mut first = Session::new(loaded.book, loaded.saved, 0);
        let body = loaded.document.body;
        first.store(&body, 0, false).unwrap();
        let other = load(Request::File(path)).unwrap();
        let mut second = Session::new(other.book, other.saved, 0);
        let pos = body.find("Ночь").unwrap();
        second.store(&body, pos, false).unwrap();
        assert!(first.store(&body, 0, false).is_err());
        assert_eq!(library().unwrap()[0].pos, pos);
        update(|rows| rows.clear()).unwrap();
        assert!(second.store(&body, 0, true).is_err());
        assert!(library().unwrap().is_empty());
    }
    #[test]
    fn invalid_file_and_unknown_id_never_import_a_book() {
        let (_dir, path) = fixture();
        fs::write(&path, [0, 1, 2]).unwrap();
        assert!(load(Request::File(path)).is_err());
        assert!(load(Request::Id("--version".into())).is_err());
        assert!(library().unwrap().is_empty());
    }
}
