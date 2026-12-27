//! Native desktop library. Catalog operations share the reader's lock and
//! identity, but the shelf keeps no mutable copies of reader state.
mod art;
mod index;
mod worker;

use self::index::{Index, Row, Section, View, FILTERS, SORTS};
use self::worker::{Event, Job, Preferences, Task};
use crate::Request;
use eframe::egui::{
    self, pos2, vec2, Color32, Context, CursorIcon, Key, Modifiers, Rect, RichText, ScrollArea,
    Sense, Stroke, StrokeKind, Ui,
};
use std::io;
use std::path::PathBuf;
use std::sync::mpsc;

const FORMATS: &[&str] = &[
    "txt", "md", "markdown", "epub", "fb2", "pdf", "cbz", "cbr", "zip",
];

fn classic(id: Option<&str>) -> io::Result<()> {
    let exe = std::env::current_exe()?;
    let mut sibling = exe.with_file_name(if cfg!(windows) {
        "Omni Book.exe"
    } else {
        "omni-book-desktop"
    });
    if cfg!(windows) && !sibling.is_file() {
        sibling = exe.with_file_name("omni-book-desktop.exe");
    }
    let mut cmd = std::process::Command::new(sibling);
    match id {
        Some(id) => cmd.args(["--book", id]),
        None => cmd.arg("--classic"),
    };
    let mut child = cmd.spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn back_button(ui: &mut Ui) -> egui::Response {
    let resp = ui.add_sized([26., 26.], egui::Button::new(""));
    let center = resp.rect.center();
    let stroke = Stroke::new(1.7_f32, ui.visuals().text_color());
    for y in [-5., 5.] {
        ui.painter()
            .line_segment([center + vec2(2., y), center - vec2(3., 0.)], stroke);
    }
    resp
}

fn scroll(ctx: &Context, id: &str) -> ScrollArea {
    use egui::scroll_area::ScrollBarVisibility;
    let visibility = if ctx.input(|i| i.focused) {
        ScrollBarVisibility::VisibleWhenNeeded
    } else {
        ScrollBarVisibility::AlwaysHidden
    };
    ScrollArea::vertical()
        .id_salt(id)
        .scroll_bar_visibility(visibility)
}

#[derive(Default)]
pub(super) struct Shelf {
    index: Index,
    view: View,
    rows: Vec<Row>,
    gallery: art::Gallery,
    initialized: bool,
    focused: bool,
    task: Option<Task>,
    progress: (usize, usize, String),
    notice: String,
    native_start: bool,
    prefs: Preferences,
    prefs_loaded: bool,
    last_read: Option<usize>,
    resume: bool,
    selection: Option<usize>,
    reset_scroll: bool,
    sources_open: bool,
    editing: Option<String>,
    collection: String,
}

impl Shelf {
    fn theme(ctx: &Context, dark: bool) {
        if ctx.style().visuals.dark_mode != dark {
            ctx.set_visuals(if dark {
                egui::Visuals::dark()
            } else {
                egui::Visuals::light()
            });
        }
    }

    pub fn reload(&mut self) {
        self.initialized = false;
    }

    pub fn import(&mut self, paths: Vec<PathBuf>, ctx: &Context) {
        if !paths.is_empty() {
            self.begin(ctx, Job::Import(paths));
        }
    }

    fn begin(&mut self, ctx: &Context, job: Job) {
        if self.task.as_ref().is_some_and(|t| !t.reading) {
            self.notice = "Сначала дождитесь завершения операции".into();
            return;
        }
        self.initialized = true;
        self.notice.clear();
        let label = match job {
            Job::Import(_) => "Поиск книг",
            Job::Read => "Загрузка библиотеки",
            _ => "Сохранение изменений",
        };
        self.progress = (0, 0, label.into());
        self.task = Some(Task::start(job, ctx));
        ctx.request_repaint();
    }

    fn open(&mut self, id: &str) -> Option<Request> {
        if let Some(item) = self.index.books.iter().find(|item| item.id == id) {
            if item.native {
                return Some(Request::Id(id.to_owned()));
            }
            self.launch(Some(id));
        }
        None
    }

    fn launch(&mut self, id: Option<&str>) {
        self.notice = match classic(id) {
            Ok(()) => "Открыто в классическом окне".into(),
            Err(e) => format!("Не удалось открыть классическое окно · {e}"),
        };
    }

    fn poll(&mut self, ctx: &Context) -> Option<Request> {
        if !self.initialized && self.task.is_none() {
            self.begin(ctx, Job::Read);
        }
        let task = self.task.as_ref()?;
        let result = loop {
            match task.rx.try_recv() {
                Ok(Event::Stage(n, total, title)) => self.progress = (n, total, title),
                Ok(Event::Ready(result)) => break result,
                Err(mpsc::TryRecvError::Disconnected) => {
                    break Err(io::Error::other("Операция прервана"))
                }
                Err(mpsc::TryRecvError::Empty) => return None,
            }
        };
        self.task = None;
        match result {
            Ok(snapshot) => {
                self.index = snapshot.index;
                self.last_read = self.index.last_read();
                let mut open = snapshot.open;
                if !self.prefs_loaded {
                    self.prefs = snapshot.prefs;
                    self.prefs_loaded = true;
                    self.view.sort = self.prefs.sort;
                    if let Some(dark) = self.prefs.dark {
                        Self::theme(ctx, dark);
                    }
                    match self.prefs.start {
                        1 => self.view.select(Section::Reading),
                        2 => self.view.select(Section::Folders),
                        3 if open.is_none() => {
                            open = self.last_read.map(|i| self.index.books[i].id.clone())
                        }
                        _ => (),
                    }
                }
                if !self.initialized {
                    ctx.request_repaint();
                    open = None;
                }
                self.notice = snapshot.notice;
                self.native_start = snapshot.native_start;
                self.gallery = art::Gallery::default();
                self.rows = self.index.rows(&self.view);
                self.selection = None;
                if let Some(id) = open {
                    return self.open(&id);
                }
            }
            Err(e) => {
                if e.kind() == io::ErrorKind::Interrupted && self.index.books.is_empty() {
                    self.reload();
                    ctx.request_repaint();
                }
                self.notice = e.to_string();
            }
        }
        None
    }

    fn rebuild(&mut self) {
        self.rows = self.index.rows(&self.view);
        self.selection = None;
        self.reset_scroll = true;
    }

    fn pick(&mut self, ctx: &Context, folder: bool) {
        let picker = rfd::FileDialog::new();
        let paths = if folder {
            picker.pick_folders()
        } else {
            picker.add_filter("Книги", FORMATS).pick_files()
        };
        if let Some(paths) = paths {
            self.import(paths, ctx);
        }
    }

    fn refresh(&mut self, ctx: &Context) {
        if self.index.roots.is_empty() {
            self.begin(ctx, Job::Read);
        } else {
            self.import(self.index.roots.clone(), ctx);
        }
    }

    fn sections(&mut self, ui: &mut Ui, popup: bool) {
        for section in Section::ALL {
            if ui
                .selectable_label(self.view.section == section, section.label())
                .clicked()
            {
                self.view.select(section);
                self.rebuild();
                if popup {
                    ui.close_menu();
                }
            }
        }
        ui.separator();
        if ui
            .button(format!("Источники · {}", self.index.roots.len()))
            .on_hover_text("Папки для повторного сканирования")
            .clicked()
        {
            self.sources_open = true;
            if popup {
                ui.close_menu();
            }
        }
        if let Some(b) = self.last_read.map(|i| &self.index.books[i]) {
            ui.separator();
            ui.weak(format!("Продолжить · {}%", b.pct));
            let btn = egui::Button::new(&b.title).truncate();
            if ui.add(btn).on_hover_text(&b.title).clicked() {
                self.resume = true;
                if popup {
                    ui.close_menu();
                }
            }
        }
    }

    fn options(&mut self, ui: &mut Ui) {
        let mut dark = ui.visuals().dark_mode;
        if ui.checkbox(&mut dark, "Тёмная тема").changed() {
            self.prefs.dark = Some(dark);
            Self::theme(ui.ctx(), dark);
        }
        ui.separator();
        ui.weak("При запуске");
        for (i, name) in ["Все книги", "Продолжаю", "Папки", "Последняя книга"]
            .iter()
            .enumerate()
        {
            ui.selectable_value(&mut self.prefs.start, i, *name);
        }
        ui.separator();
        let mut native = self.native_start;
        if ui
            .add_enabled(
                self.task.is_none(),
                egui::Checkbox::new(&mut native, "Запускать библиотеку на Rust"),
            )
            .on_hover_text("При следующем запуске приложения")
            .changed()
        {
            match crate::set_native(native) {
                Ok(()) => self.native_start = native,
                Err(e) => self.notice = format!("Не удалось сохранить настройку · {e}"),
            }
        }
        if ui
            .button("Классическая библиотека…")
            .on_hover_text("Аудиокниги, PDF и комиксы")
            .clicked()
        {
            ui.close_menu();
            self.launch(None);
        }
        if ui
            .button("Перечитать каталог")
            .on_hover_text("Показать изменения из других окон без сканирования папок")
            .clicked()
        {
            self.begin(ui.ctx(), Job::Read);
            ui.close_menu();
        }
    }

    fn display(&mut self, ui: &mut Ui) {
        for (i, label) in ["Обложки", "Карточки", "Список без обложек"]
            .iter()
            .enumerate()
        {
            if ui
                .selectable_value(&mut self.prefs.layout, i, *label)
                .changed()
            {
                self.reset_scroll = true;
                ui.close_menu();
            }
        }
        if self.prefs.layout == 0 {
            ui.separator();
            ui.weak("Размер обложек");
            for (i, label) in ["Маленькие", "Средние", "Крупные"].iter().enumerate()
            {
                if ui
                    .selectable_value(self.prefs.size.get_or_insert(1), i, *label)
                    .changed()
                {
                    self.reset_scroll = true;
                }
            }
        }
    }

    fn toolbar(&mut self, ui: &mut Ui, wide: bool, shortcuts: bool) {
        let ctx = ui.ctx().clone();
        let command = |key| shortcuts && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, key));
        let compact = ui.available_width() < 560.;
        if command(Key::O) {
            self.pick(&ctx, false);
        } else if command(Key::R)
            || (shortcuts && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F5)))
        {
            self.refresh(&ctx);
        }
        ui.horizontal(|ui| {
            if wide && !self.prefs.collapsed {
                if back_button(ui).on_hover_text("Свернуть разделы").clicked() {
                    self.prefs.collapsed = true;
                }
            } else {
                ui.menu_button("Разделы", |ui| {
                    if wide && ui.button("Развернуть панель").clicked() {
                        self.prefs.collapsed = false;
                        ui.close_menu();
                    }
                    self.sections(ui, true);
                });
            }
            let search_width = (ui.available_width() - if compact { 192. } else { 268. }).max(85.);
            let edit = egui::TextEdit::singleline(&mut self.view.query)
                .hint_text(if compact {
                    "Поиск"
                } else {
                    "Книга, автор или серия"
                })
                .desired_width(search_width);
            let search = ui.add(edit);
            if command(Key::F) {
                search.request_focus();
            }
            if search.changed() {
                self.rebuild();
            }
            if !self.view.query.is_empty()
                && ui.button("×").on_hover_text("Очистить поиск").clicked()
            {
                self.view.query.clear();
                self.rebuild();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button("…", |ui| self.options(ui))
                    .response
                    .on_hover_text("Настройки и классическая библиотека");
                ui.add_enabled_ui(self.task.is_none(), |ui| {
                    if ui
                        .button(if compact { "↻" } else { "Обновить" })
                        .on_hover_text("Пересканировать подключённые папки · F5")
                        .clicked()
                    {
                        self.refresh(&ctx);
                    }
                    ui.menu_button(
                        if compact {
                            "+ Книги"
                        } else {
                            "+ Добавить"
                        },
                        |ui| {
                            if ui.button("Файлы…").clicked() {
                                ui.close_menu();
                                self.pick(&ctx, false);
                            }
                            if ui.button("Папки…").clicked() {
                                ui.close_menu();
                                self.pick(&ctx, true);
                            }
                        },
                    );
                });
            });
        });
        ui.add_space(5.);
        let mut changed = false;
        ui.horizontal(|ui| {
            if !self.view.at_top() && back_button(ui).on_hover_text("На уровень выше").clicked()
            {
                self.view.back();
                self.rebuild();
            }
            let name = self.view.location();
            let width = (ui.available_width() - if compact { 0. } else { 335. }).max(48.);
            let label = format!("{} · {}", name, self.rows.len());
            ui.add_sized(
                [width, 26.],
                egui::Label::new(RichText::new(label).size(18.).strong())
                    .truncate()
                    .halign(egui::Align::Min),
            )
            .on_hover_text(name);
            if !compact {
                changed = ui
                    .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.controls(ui)
                    })
                    .inner;
            }
        });
        if compact {
            changed = ui
                .horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.controls(ui)
                    })
                    .inner
                })
                .inner;
        }
        if changed {
            self.rebuild();
        }
    }
    fn controls(&mut self, ui: &mut Ui) -> bool {
        ui.menu_button("Вид", |ui| self.display(ui));
        let (filter, sort) = (self.view.filter, self.view.sort);
        egui::ComboBox::from_id_salt("sort")
            .width(134.)
            .show_index(ui, &mut self.view.sort, SORTS.len(), |i| SORTS[i])
            .on_hover_text("Сортировка книг");
        egui::ComboBox::from_id_salt("formats")
            .width(108.)
            .show_index(ui, &mut self.view.filter, FILTERS.len(), |i| FILTERS[i])
            .on_hover_text("Формат");
        (filter, sort) != (self.view.filter, self.view.sort)
    }
    fn status(&mut self, ui: &mut Ui, error: &str) {
        if let Some(task) = &self.task {
            let (done, total, label) = &self.progress;
            ui.horizontal(|ui| {
                ui.spinner();
                if task.can_cancel() && ui.button("Отменить").clicked() {
                    task.cancel();
                }
                if *total > 0 {
                    let progress = egui::ProgressBar::new(*done as f32 / *total as f32)
                        .desired_width(96.)
                        .show_percentage();
                    ui.add(progress);
                    ui.label(format!("{done}/{total}"));
                } else if *done > 0 {
                    ui.label(format!("Найдено {done}"));
                }
                ui.add(egui::Label::new(label).truncate())
                    .on_hover_text(label);
            });
        } else if !self.notice.is_empty() {
            ui.horizontal(|ui| {
                if ui.button("×").clicked() {
                    self.notice.clear();
                }
                ui.add(egui::Label::new(&self.notice).truncate())
                    .on_hover_text(&self.notice);
            });
        }
        if !error.is_empty() {
            let label = RichText::new(error).color(ui.visuals().error_fg_color);
            ui.add(egui::Label::new(label).truncate())
                .on_hover_text(error);
        }
    }

    fn sources(&mut self, ctx: &Context) {
        let mut close = false;
        let mut job = None;
        let response = egui::Modal::new(egui::Id::new("source-list")).show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 60.).min(540.));
            ui.heading("Подключённые папки");
            ui.weak("Обновление находит новые книги. Отключение папки сохраняет книги и файлы.");
            ui.separator();
            if self.index.roots.is_empty() {
                ui.label("Папки ещё не подключены.");
            }
            scroll(ctx, "source-paths")
                .max_height(ctx.screen_rect().height() * 0.43)
                .show(ui, |ui| {
                    for path in &self.index.roots {
                        ui.horizontal(|ui| {
                            if ui.button("↻").on_hover_text("Обновить папку").clicked()
                            {
                                job = Some(Job::Import(vec![path.clone()]));
                            }
                            if ui.button("Отключить").clicked() {
                                job = Some(Job::Forget(path.clone()));
                            }
                            let title = path.display().to_string();
                            ui.add(egui::Label::new(&title).truncate())
                                .on_hover_text(title);
                        });
                    }
                });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("+ Папки…").clicked() {
                    self.pick(ctx, true);
                    close = true;
                }
                if ui
                    .add_enabled(
                        !self.index.roots.is_empty(),
                        egui::Button::new("Обновить все"),
                    )
                    .clicked()
                {
                    job = Some(Job::Import(self.index.roots.clone()));
                }
                close |= ui.button("Закрыть").clicked();
            });
        });
        if let Some(job) = job {
            self.begin(ctx, job);
            close = true;
        }
        if close || response.should_close() {
            self.sources_open = false;
        }
    }

    fn collections(&mut self, ctx: &Context, id: &str) {
        let Some(book) = self.index.books.iter().find(|b| b.id == id) else {
            self.editing = None;
            return;
        };
        let mut job = None;
        let mut close = false;
        let response = egui::Modal::new(egui::Id::new("book-collections")).show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 60.).min(430.));
            ui.heading("Коллекции");
            ui.add(egui::Label::new(&book.title).truncate());
            ui.horizontal(|ui| {
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut self.collection)
                        .desired_width((ui.available_width() - 100.).max(60.))
                        .hint_text("Новая коллекция"),
                );
                let add = ui
                    .add_enabled(
                        !self.collection.trim().is_empty(),
                        egui::Button::new("Добавить"),
                    )
                    .clicked()
                    || (edit.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter)));
                if add && !self.collection.trim().is_empty() {
                    job = Some(Job::Collection {
                        id: id.into(),
                        name: self.collection.trim().to_owned(),
                        add: true,
                    });
                }
            });
            ui.separator();
            scroll(ctx, "book-groups")
                .max_height(ctx.screen_rect().height() * 0.4)
                .show_rows(ui, 26., self.index.collections.len(), |ui, range| {
                    for i in range {
                        let name = &self.index.collections[i];
                        let mut add = book.collections.contains(name);
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                        let check = egui::Checkbox::new(&mut add, name);
                        if ui
                            .add_sized([ui.available_width(), 26.], check)
                            .on_hover_text(name)
                            .changed()
                        {
                            job = Some(Job::Collection {
                                id: id.into(),
                                name: name.clone(),
                                add,
                            });
                        }
                    }
                });
            close = ui.button("Закрыть").clicked();
        });
        if let Some(job) = job {
            self.begin(ctx, job);
            close = true;
        }
        if close || response.should_close() {
            self.editing = None;
            self.collection.clear();
        }
    }

    fn activate(&mut self, n: usize) -> Option<Request> {
        match self.rows.get(n)? {
            Row::Book(i) => {
                let id = self.index.books[*i].id.clone();
                return self.open(&id);
            }
            Row::Branch { title, path, .. } => {
                if let Some(dir) = path {
                    self.view.folders.push(dir.clone());
                } else {
                    self.view.facet = Some(title.clone());
                }
                self.rebuild();
            }
        }
        None
    }

    fn keyboard(&mut self, ctx: &Context, columns: usize, page: usize) -> bool {
        let prev = self.selection;
        let current = prev.unwrap_or(0);
        let last = self.rows.len().saturating_sub(1);
        let key = |k| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        let next = if key(Key::Home) {
            0
        } else if key(Key::End) {
            last
        } else if key(Key::PageUp) {
            current.saturating_sub(page)
        } else if key(Key::PageDown) {
            current + page
        } else if key(Key::ArrowDown) {
            prev.map_or(0, |n| n + columns)
        } else if key(Key::ArrowUp) {
            current.saturating_sub(columns)
        } else if key(Key::ArrowRight) {
            prev.map_or(0, |n| n + 1)
        } else if key(Key::ArrowLeft) {
            current.saturating_sub(1)
        } else {
            return false;
        };
        self.selection = Some(next.min(last));
        true
    }

    fn content(&mut self, ui: &mut Ui, shortcuts: bool) -> Option<Request> {
        let ctx = ui.ctx().clone();
        let shortcuts = shortcuts && !ctx.wants_keyboard_input();
        let key = |k| shortcuts && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if key(Key::Escape) || key(Key::Backspace) {
            if !self.view.query.is_empty() {
                self.view.query.clear();
            } else {
                self.view.back();
            }
            self.rebuild();
        }
        if self.rows.is_empty() {
            if self.task.is_none() {
                ui.add_space((ui.available_height() * 0.28 - 20.).max(4.));
                ui.vertical_centered(|ui| {
                    if self.index.books.is_empty() && self.view.section == Section::All {
                        ui.heading("Добавьте книги");
                        ui.weak(
                            "Перетащите файлы или папку в это окно. Оригиналы останутся на месте.",
                        );
                        if ui.button("Выбрать файлы…").clicked() {
                            self.pick(&ctx, false);
                        }
                        if ui.button("Подключить папку…").clicked() {
                            self.pick(&ctx, true);
                        }
                    } else {
                        ui.heading("Здесь нет книг");
                        if !self.view.query.is_empty() || self.view.filter != 0 {
                            if ui.button("Сбросить поиск и фильтр").clicked() {
                                self.view.query.clear();
                                self.view.filter = 0;
                                self.rebuild();
                            }
                        } else if ui.button("Показать все книги").clicked() {
                            self.view.select(Section::All);
                            self.rebuild();
                        }
                    }
                });
            }
            return None;
        }
        let preferred = [110_f32, 145., 195.][self.prefs.size.unwrap_or(1)];
        let cover = preferred.min(((ui.available_height() - 86.) / 1.4).max(64.));
        let layout = if matches!(self.rows[0], Row::Branch { .. }) {
            2
        } else {
            self.prefs.layout
        };
        let gap = 8.;
        let min_width = match layout {
            0 => preferred + 16.,
            1 => 318.,
            _ => f32::INFINITY,
        };
        let columns = ((ui.available_width() / (min_width + gap)).floor() as usize).max(1);
        let height = match layout {
            0 => cover * 1.4 + 84.,
            1 => 105.,
            _ => 61.,
        };
        let pitch = height + ui.spacing().item_spacing.y;
        let page = ((ui.available_height() / pitch).floor() as usize).max(1) * columns;
        let moved = shortcuts && self.keyboard(&ctx, columns, page);
        let mut scroll = scroll(&ctx, "native-library");
        if std::mem::take(&mut self.reset_scroll) {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        if moved {
            let selected_row = self.selection.unwrap_or(0) / columns;
            let y = selected_row as f32 * pitch - (ui.available_height() - height) * 0.5;
            scroll = scroll.vertical_scroll_offset(y.max(0.));
        }
        let mut open = key(Key::Enter).then_some(self.selection.unwrap_or(0));
        if key(Key::C) {
            if let Some(Row::Book(i)) = self.selection.and_then(|n| self.rows.get(n)) {
                self.editing = Some(self.index.books[*i].id.clone());
            }
        }
        let mut classic = None;
        self.gallery.begin(&ctx);
        scroll.show_rows(
            ui,
            height,
            self.rows.len().div_ceil(columns),
            |ui, range| {
                let width = ui.available_width();
                let tile = (width - gap * (columns - 1) as f32) / columns as f32;
                for r in range {
                    let (_, line) = ui.allocate_space(vec2(width, height));
                    for col in 0..columns {
                        let n = r * columns + col;
                        let Some(row) = self.rows.get(n) else { break };
                        let min = pos2(line.left() + col as f32 * (tile + gap), line.top());
                        let rect = Rect::from_min_size(min, vec2(tile, height));
                        let response = ui
                            .interact(rect, ui.make_persistent_id(("item", n)), Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if response.clicked() {
                            open = Some(n);
                        }
                        let fill = if response.hovered() {
                            ui.visuals().widgets.hovered.weak_bg_fill
                        } else if ui.visuals().dark_mode {
                            Color32::from_white_alpha(9)
                        } else {
                            Color32::from_black_alpha(6)
                        };
                        let selected = self.selection == Some(n) || response.has_focus();
                        let stroke = if selected {
                            Stroke::new(1.5_f32, ui.visuals().hyperlink_color)
                        } else {
                            Stroke::NONE
                        };
                        ui.painter()
                            .rect(rect, 7., fill, stroke, StrokeKind::Inside);
                        match row {
                            Row::Branch { title, count, path } => {
                                art::branch(ui, rect, title, *count, path.as_deref());
                                response.on_hover_text(title);
                            }
                            Row::Book(i) => {
                                let b = &self.index.books[*i];
                                self.gallery.paint(ui, rect, b, layout, cover);
                                response.context_menu(|ui| {
                                    if ui.button("Коллекции…").clicked() {
                                        self.editing = Some(b.id.clone());
                                        ui.close_menu();
                                    }
                                    if ui.button("Открыть в классическом окне").clicked()
                                    {
                                        classic = Some(b.id.clone());
                                        ui.close_menu();
                                    }
                                });
                                response.on_hover_ui(|ui| {
                                    ui.strong(&b.title);
                                    if !b.author.is_empty() {
                                        ui.label(&b.author);
                                    }
                                    ui.weak(b.path.display().to_string());
                                    if !b.member.is_empty() {
                                        ui.weak(&b.member);
                                    }
                                    if !b.native {
                                        ui.label("Откроется в классическом окне");
                                    }
                                    ui.weak("Правая кнопка мыши · коллекции");
                                });
                            }
                        }
                    }
                }
            },
        );
        if let Some(id) = classic {
            self.launch(Some(&id));
        }
        open.and_then(|n| self.activate(n))
    }

    pub fn show(&mut self, ctx: &Context, error: &str) -> Option<Request> {
        let focused = ctx.input(|i| i.focused);
        if focused && !self.focused && self.task.is_none() {
            self.reload();
        }
        self.focused = focused;
        if let Some(open) = self.poll(ctx) {
            return Some(open);
        }
        let before = self.prefs;
        if let Some(dark) = self.prefs.dark {
            Self::theme(ctx, dark);
        }
        let wide = ctx.screen_rect().width() >= 810.;
        let shortcuts =
            !self.sources_open && self.editing.is_none() && !ctx.memory(|m| m.any_popup_open());
        if wide && !self.prefs.collapsed {
            egui::SidePanel::left("shelf-sections")
                .resizable(false)
                .exact_width(169.)
                .show(ctx, |ui| {
                    ui.spacing_mut().interact_size.y = 31.;
                    ui.add_space(12.);
                    ui.strong(RichText::new("Библиотека").size(18.));
                    ui.add_space(12.);
                    scroll(ctx, "library-nav").show(ui, |ui| {
                        ui.vertical_centered_justified(|ui| self.sections(ui, false));
                    });
                });
        }
        let mut request = None;
        let frame = egui::Frame::central_panel(&ctx.style()).inner_margin(14);
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            ui.spacing_mut().interact_size.y = 26.;
            ui.spacing_mut().button_padding = vec2(7., 4.);
            self.toolbar(ui, wide, shortcuts);
            ui.add_space(4.);
            self.status(ui, error);
            ui.add_space(3.);
            request = self.content(ui, shortcuts);
        });
        if self.sources_open {
            self.sources(ctx);
        } else if let Some(id) = self.editing.clone() {
            self.collections(ctx, &id);
        }
        self.prefs.sort = self.view.sort;
        if self.prefs_loaded && self.prefs != before {
            if let Err(e) = self.prefs.save() {
                self.notice = format!("Не удалось сохранить вид библиотеки · {e}");
            }
        }
        if std::mem::take(&mut self.resume) {
            if let Some(i) = self.last_read {
                return Some(Request::Id(self.index.books[i].id.clone()));
            }
        }
        request
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Book;

    fn library() -> Shelf {
        let books = (0..100)
            .map(|i| {
                let mut item = Book::new(format!("volume{i}.txt").into());
                item.info.title = format!("Заглавие {i} {}", "книги ".repeat(50));
                item.info.author = "Автор".into();
                item.folders = vec!["Коллекция".repeat(12)];
                item
            })
            .collect();
        let mut shelf = Shelf {
            initialized: true,
            focused: true,
            index: Index::new(books, vec![], vec![]),
            ..Default::default()
        };
        for b in &mut shelf.index.books {
            b.thumb = None;
        }
        shelf.rebuild();
        shelf
    }

    fn render(
        shelf: &mut Shelf,
        ctx: &Context,
        width: f32,
        height: f32,
        key: Option<Key>,
    ) -> Option<Request> {
        let events = key
            .into_iter()
            .map(|key| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            })
            .collect();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, height))),
            focused: true,
            events,
            ..Default::default()
        };
        let mut request = None;
        let _ = ctx.run(input, |ctx| {
            request = shelf.show(ctx, "");
        });
        assert!(shelf.task.is_none());
        request
    }

    #[test]
    fn native_library_theme_layout_and_keyboard() {
        for (width, height, dark) in [(420., 320., true), (1024., 760., false)] {
            let ctx = Context::default();
            ctx.set_visuals(if dark {
                egui::Visuals::dark()
            } else {
                egui::Visuals::light()
            });
            let mut shelf = library();
            for layout in 0..3 {
                shelf.prefs.layout = layout;
                render(&mut shelf, &ctx, width, height, None);
            }
            render(&mut shelf, &ctx, width, height, Some(Key::End));
            let request = render(&mut shelf, &ctx, width, height, Some(Key::Enter));
            assert!(matches!(request,Some(Request::Id(id)) if id == shelf.index.books[99].id));
            shelf.editing = Some(shelf.index.books[0].id.clone());
            render(&mut shelf, &ctx, width, height, None);
            shelf.editing = None;
            shelf.sources_open = true;
            render(&mut shelf, &ctx, width, height, None);
        }
    }
}
