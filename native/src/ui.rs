//! Reading on a local pixel axis. Only the visible paragraphs
//! are shaped, so long books do not lose scroll precision or fill the GPU.
use eframe::egui::{
    self, pos2, vec2, Color32, Context, FontFamily, FontId, Frame, Galley, Key, Modifiers, Pos2,
    Rect, RichText, Sense, Ui,
};
use omni_book_core::{byte_boundary, search, Document, Role};
use std::ops::Range;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

#[path = "dialogues.rs"]
mod dialogues;
#[path = "notes.rs"]
mod notes;
#[path = "pages.rs"]
mod pages;
#[path = "pictures.rs"]
mod pictures;
pub(crate) use notes::Change;
#[path = "sleep_timer.rs"]
mod sleep_timer;
#[path = "speed.rs"]
mod speed;
#[path = "typography.rs"]
mod typography;

const COLUMN: f32 = 730.0;
const CHUNK: usize = 2048;

#[derive(Clone, Copy)]
struct Block {
    start: u32,
    len: u16,
    role: Role,
}

impl Block {
    fn range(self) -> Range<usize> {
        self.start as usize..self.start as usize + self.len as usize
    }
}

// Bound the cost of wrapping pathological single-line TXT files. Prefer
// breaking at whitespace and always keep byte offsets in the original text.
fn blocks(doc: &Document) -> Vec<Block> {
    let mut out = vec![];
    for p in doc.paragraphs() {
        let mut start = p.range.start;
        loop {
            let text = &doc.body[start..p.range.end];
            let len = if text.len() <= CHUNK {
                text.len()
            } else {
                let cap = byte_boundary(text, CHUNK);
                text[..cap]
                    .rfind(' ')
                    .filter(|n| *n >= CHUNK / 2)
                    .map_or(cap, |n| n + 1)
            };
            out.push(Block {
                start: start as u32,
                len: len as u16,
                role: p.role,
            });
            start += len;
            if start == p.range.end {
                break;
            }
        }
    }
    out
}

fn serif() -> FontFamily {
    FontFamily::Name("Book".into())
}

fn setup_font(ctx: &Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut fallback = fonts.families[&FontFamily::Proportional].clone();
    let path = if cfg!(target_os = "macos") {
        "/System/Library/Fonts/Supplemental/Georgia.ttf"
    } else if cfg!(windows) {
        r"C:\Windows\Fonts\georgia.ttf"
    } else {
        "/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf"
    };
    if let Ok(bytes) = std::fs::read(path) {
        fonts
            .font_data
            .insert("Georgia".into(), egui::FontData::from_owned(bytes).into());
        fallback.insert(0, "Georgia".into());
    }
    fonts.families.insert(serif(), fallback);
    let jet = if cfg!(target_os = "macos") {
        std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_default()
            .join("Library/Fonts")
    } else if cfg!(windows) {
        std::path::PathBuf::from(r"C:\Windows\Fonts")
    } else {
        std::path::PathBuf::from("/usr/share/fonts/truetype/jetbrains-mono")
    };
    let system = if cfg!(target_os = "macos") {
        "/System/Library/Fonts/Supplemental/Arial.ttf"
    } else if cfg!(windows) {
        r"C:\Windows\Fonts\segoeui.ttf"
    } else {
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
    };
    for (name, base, paths) in [
        (
            "JetBrains",
            FontFamily::Monospace,
            vec![
                jet.join("JetBrainsMonoNerdFont-Regular.ttf"),
                jet.join("JetBrainsMono-Regular.ttf"),
            ],
        ),
        ("System", FontFamily::Proportional, vec![system.into()]),
    ] {
        let mut fallback = fonts.families[&base].clone();
        if let Some(bytes) = paths.iter().find_map(|p| std::fs::read(p).ok()) {
            fonts
                .font_data
                .insert(name.into(), egui::FontData::from_owned(bytes).into());
            fallback.insert(0, name.into());
        }
        fonts
            .families
            .insert(FontFamily::Name(name.into()), fallback);
    }
    ctx.set_fonts(fonts);
    ctx.request_repaint();
}

#[derive(Clone, Copy, PartialEq)]
struct Style {
    size: f32,
    width: f32,
    serif: bool,
    spacing: f32,
    typo: typography::Type,
}

struct LineGroup {
    block: Block,
    origin: Pos2,
    galley: Arc<Galley>,
    source: Option<String>,
    // origin always points at text, including for slices of one paragraph.
    clip: Rect,
    picture_height: f32,
    height: f32,
}

impl LineGroup {
    fn text(&self) -> &str {
        self.source.as_deref().unwrap_or_else(|| self.galley.text())
    }

    fn byte(&self, p: Pos2) -> usize {
        let cursor = self.galley.cursor_from_pos(p - self.origin);
        let text = self.text();
        let offset = text
            .char_indices()
            .nth(cursor.ccursor.index)
            .map_or(text.len(), |(n, _)| n);
        self.block.start as usize + offset
    }

    fn offset(&self, anchor: usize) -> f32 {
        let text = self.text();
        let relative = (anchor - self.block.start as usize).min(text.len());
        let mut column = text[..relative].chars().count();
        let mut y = 0.0;
        for row in &self.galley.rows {
            y = row.rect.top();
            if column < row.glyphs.len() {
                break;
            }
            column -= row.glyphs.len();
        }
        if y > 0.0 {
            y + self.picture_height
        } else {
            0.0
        }
    }

    fn highlight(&self, painter: &egui::Painter, range: &Range<usize>, color: Color32) {
        let b = self.block.range();
        let lo = b.start.max(range.start);
        let hi = b.end.min(range.end);
        if hi <= lo {
            return;
        }
        let text = self.text();
        let first = text[..lo - b.start].chars().count();
        let last = text[..hi - b.start].chars().count();
        let mut i = 0;
        for row in &self.galley.rows {
            let end = i + row.glyphs.len();
            if first < end && last > i {
                let rect = Rect::from_min_max(
                    pos2(row.x_offset(first.saturating_sub(i)), row.rect.top()),
                    pos2(row.x_offset(last.min(end) - i), row.rect.bottom()),
                );
                painter.rect_filled(rect.translate(self.origin.to_vec2()), 3, color);
            }
            i = end;
        }
    }
}

#[derive(Default)]
struct Viewport {
    first: usize,
    offset: f32,
    style: Option<Style>,
}

impl Viewport {
    fn layout(
        &mut self,
        blocks: &[Block],
        rect: Rect,
        anchor: Option<usize>,
        delta: f32,
        shape: impl Fn(Block) -> LineGroup,
    ) -> Vec<LineGroup> {
        if let Some(at) = anchor {
            self.first = blocks
                .partition_point(|b| b.start as usize <= at)
                .saturating_sub(1);
            self.offset = shape(blocks[self.first]).offset(at);
        }
        self.offset += delta.clamp(-2.0 * rect.height(), 2.0 * rect.height());
        let mut visible = vec![];
        // The second pass is only needed near the end: align the last
        // paragraph to the bottom and fill the remaining space above it.
        for pass in 0..2 {
            while self.offset < 0.0 && self.first > 0 {
                self.first -= 1;
                self.offset += shape(blocks[self.first]).height;
            }
            self.offset = self.offset.max(0.0);
            let mut y = rect.top() - self.offset;
            visible.clear();
            for &block in &blocks[self.first..] {
                let mut group = shape(block);
                group.origin += vec2(rect.left(), y + group.picture_height);
                group.clip = rect.intersect(Rect::from_min_size(
                    pos2(rect.left(), y),
                    vec2(rect.width(), group.height),
                ));

                y += group.height;
                if y <= rect.top() && self.first + 1 < blocks.len() {
                    self.first += 1;
                    self.offset -= group.height;
                } else {
                    visible.push(group);
                }
                if y >= rect.bottom() {
                    break;
                }
            }
            if pass > 0 || y >= rect.bottom() || (self.first == 0 && self.offset <= 0.0) {
                break;
            }
            self.offset -= rect.bottom() - y;
        }
        visible
    }
}

// A single worker for a large book. Coalesce pending keystrokes and reject
// stale results, including those from a previous document or closed search.
struct SearchWorker {
    queries: mpsc::Sender<String>,
    results: mpsc::Receiver<(String, Vec<Range<usize>>)>,
}

impl SearchWorker {
    fn new(ctx: Context, doc: Arc<Document>) -> Option<Self> {
        let (queries, input) = mpsc::channel::<String>();
        let (output, results) = mpsc::channel();
        std::thread::Builder::new()
            .name("book-search".into())
            .spawn(move || {
                while let Ok(mut query) = input.recv() {
                    if let Some(latest) = input.try_iter().last() {
                        query = latest;
                    }
                    let hits = search(&doc.body, &query, 1000);
                    if output.send((query, hits)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            })
            .ok()?;
        Some(Self { queries, results })
    }
}

#[derive(Clone, Copy, Default, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum View {
    #[default]
    Scroll,
    Page,
    Spread,
}

impl View {
    fn label(self) -> &'static str {
        match self {
            Self::Scroll => "Прокрутка",
            Self::Page => "Страница",
            Self::Spread => "Разворот",
        }
    }

    // Keep the requested view when resizing. A narrow window temporarily
    // shows a single leaf, then returns to the spread without changing prefs.
    fn columns(self, full: Rect, width: f32, size: f32) -> Vec<Rect> {
        if self == Self::Scroll {
            return vec![Rect::from_center_size(
                full.center(),
                vec2(
                    width.min((full.width() - 40.).max(80.)),
                    (full.height() - 24.).max(1.),
                ),
            )];
        }
        let margin = (full.width() * 0.042).clamp(20., 60.);
        let gutter = (size * 2.45).clamp(48., 82.);
        let area = full.shrink2(vec2(margin, (full.height() * 0.044).clamp(12., 36.)));
        let col = (area.width() - gutter) * 0.5;
        if self == Self::Spread && col >= (size * 12.).max(286.) {
            let w = col.min(width);
            let half = (gutter + w) * 0.5;
            return [-half, half]
                .map(|x| {
                    Rect::from_center_size(
                        area.center() + vec2(x, 0.),
                        vec2(w, area.height().max(1.)),
                    )
                })
                .to_vec();
        }
        vec![Rect::from_center_size(
            area.center(),
            vec2(width.min(area.width().max(80.)), area.height().max(1.)),
        )]
    }
}

// One wheel notch should turn a leaf immediately. A continuous swipe on a
// trackpad can send many small events including a long inertial tail.
#[derive(Default)]
struct Wheel {
    last: Option<f64>,
    sum: f32,
    direction: i32,
}
impl Wheel {
    fn turn(&mut self, time: f64, amount: f32, discrete: bool) -> i32 {
        if amount.abs() < 0.05 {
            return 0;
        }
        let sign = amount.signum() as i32;
        if discrete
            || self.last.is_none_or(|t| time - t > 0.16)
            || (self.direction != 0 && self.direction != sign && amount.abs() > 2.0)
        {
            self.direction = 0;
            self.sum = 0.;
        }
        self.last = Some(time);
        if self.direction != 0 {
            return 0;
        }
        self.sum += amount;
        if discrete || self.sum.abs() >= 18.0 {
            self.direction = self.sum.signum() as i32;
            return self.direction;
        }
        0
    }
}

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
struct Appearance {
    #[serde(default)]
    view: View,
    dark: bool,
    serif: bool,
    size: f32,
    width: f32,
    spacing: f32,
    #[serde(default)]
    typo: typography::Type,
}

impl Appearance {
    fn key() -> egui::Id {
        egui::Id::new("native-reading")
    }

    fn restore(ctx: &Context, path: Option<&std::path::Path>) -> Self {
        if let Some(session) = ctx.data(|d| d.get_temp::<Self>(Self::key())) {
            return session;
        }
        let loaded = path.and_then(|path| {
            let file = std::fs::File::open(path).ok()?;
            if !file
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= 4096)
            {
                return None;
            }
            serde_json::from_reader::<_, Self>(file).ok()
        });
        let mut out = loaded.unwrap_or(Self {
            view: View::Scroll,
            dark: ctx.style().visuals.dark_mode,
            serif: true,
            size: 23.0,
            width: COLUMN,
            spacing: 1.48,
            typo: Default::default(),
        });
        out.typo.clean();
        out.width = out.width.clamp(340.0, 990.0);
        out.size = out.size.clamp(14.0, 42.0);
        out.spacing = out.spacing.clamp(1.15, 2.0);
        out
    }

    fn save(self, path: &std::path::Path) -> std::io::Result<()> {
        let dir = path
            .parent()
            .ok_or_else(|| std::io::Error::other("Нет папки настроек"))?;
        std::fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut file, &self)?;
        file.persist(path)?;
        Ok(())
    }
}

pub struct Reader {
    title: String,
    doc: Arc<Document>,
    blocks: Vec<Block>,
    viewport: Viewport,
    pages: pages::Pages,
    pictures: pictures::Pictures,
    notes: notes::Notes,
    speed: speed::Speed,
    timer: sleep_timer::SleepTimer,
    dialogues: dialogues::Dialogues,
    to_shelf: bool,
    geometry: Option<(View, usize, f32)>,
    wheel: Wheel,
    turn: i32,
    previous_page_view: View,
    can_turn: [bool; 2],
    position: usize,
    jump: bool,
    open: bool,
    bookmark: bool,
    notice: Option<(String, Instant)>,
    appearance: Appearance,
    last_appearance: Appearance,
    appearance_path: Option<std::path::PathBuf>,
    selection: Range<usize>,
    drag_start: usize,
    finding: bool,
    focus_search: bool,
    query: String,
    hits: Vec<Range<usize>>,
    hit: usize,
    worker: Option<SearchWorker>,
    searching: bool,
    back: Option<usize>,
}

impl Reader {
    pub fn from_context(ctx: &Context, title: String, doc: Document, position: usize) -> Self {
        setup_font(ctx);
        #[cfg(not(test))]
        let appearance_path = crate::state_path().map(|p| p.with_file_name("native-reading.json"));
        #[cfg(test)]
        let appearance_path: Option<std::path::PathBuf> = None;
        let appearance = Appearance::restore(ctx, appearance_path.as_deref());
        Self {
            title,
            blocks: blocks(&doc),
            pictures: pictures::Pictures::new(&doc),
            notes: notes::Notes::default(),
            speed: speed::Speed::default(),
            timer: Default::default(),
            dialogues: Default::default(),
            to_shelf: false,
            pages: pages::Pages::default(),
            geometry: None,
            wheel: Wheel::default(),
            turn: 0,
            previous_page_view: if appearance.view == View::Spread {
                View::Spread
            } else {
                View::Page
            },
            can_turn: [false, false],
            position: byte_boundary(&doc.body, position),
            doc: Arc::new(doc),
            viewport: Viewport::default(),
            jump: true,
            open: false,
            bookmark: false,
            notice: None,
            appearance,
            last_appearance: appearance,
            appearance_path,
            selection: 0..0,
            drag_start: 0,
            finding: false,
            focus_search: false,
            query: String::new(),
            hits: vec![],
            hit: 0,
            worker: None,
            searching: false,
            back: None,
        }
    }

    #[cfg(debug_assertions)]
    pub(crate) fn prepare_snapshot(&mut self, ctx: &Context, mode: &str) {
        match mode {
            "gallery" => self.pictures.open(self.position),
            "speed" | "speed-settings" | "speed-roles" => {
                if mode == "speed-roles" {
                    if let Some(c) = self.dialogues.first_cue() {
                        self.position = c;
                    }
                }
                self.begin_speed(ctx);
                if mode == "speed-settings" {
                    self.speed.preview_settings();
                }
            }
            "roles" => self.open_dialogues(None),
            "notes" => self.notes.open_list(),
            "quote" => {
                let pos = self.text().find("Утром").unwrap_or(0);
                let len = self.text()[pos..]
                    .find('\n')
                    .unwrap_or(self.text().len() - pos);
                self.selection = pos..pos + len;
                self.annotate();
            }
            _ => {}
        }
    }

    #[cfg(debug_assertions)]
    pub(crate) fn image_count(&self) -> usize {
        self.doc.images.len()
    }

    pub(crate) fn set_marks(&mut self, marks: &[crate::Mark]) {
        self.notes.set(marks, &self.doc.body);
    }
    pub(crate) fn block_close(&mut self) -> bool {
        self.notes.block_close()
    }
    pub(crate) fn take_change(&mut self) -> Option<Change> {
        self.notes.pending.take()
    }
    pub(crate) fn finish_change(&mut self, result: std::io::Result<()>) {
        if result.is_ok() {
            self.notice("Метки сохранены".into());
            self.selection = 0..0;
        }
        self.notes.finish(result);
    }
    fn annotate(&mut self) {
        let range = if self.selection.is_empty() {
            self.position..self.position
        } else {
            self.selection.clone()
        };
        if let Err(message) = self.notes.begin(&self.doc.body, range) {
            self.notice(message.into());
        }
    }

    fn begin_speed(&mut self, ctx: &Context) {
        self.finding = false;
        if !self.selection.is_empty() {
            self.position = self.selection.start;
        }
        self.selection = 0..0;
        self.speed.start(ctx, &self.doc.body, self.position);
        self.speed.document(&self.doc);
        self.dialogues.speed(&mut self.speed);
    }

    pub fn text(&self) -> &str {
        &self.doc.body
    }
    pub fn position(&self) -> usize {
        self.position
    }
    pub fn take_open(&mut self) -> bool {
        std::mem::take(&mut self.open)
    }
    pub fn add_bookmark(&mut self) -> bool {
        std::mem::take(&mut self.bookmark)
    }
    pub fn notice(&mut self, message: String) {
        self.notice = Some((message, Instant::now()));
    }

    fn save_appearance(&mut self, ctx: &Context) {
        if self.appearance == self.last_appearance || ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        // Keep the new choices across books even if the state folder is
        // read-only. Sliders write only on release, never on every frame.
        ctx.data_mut(|d| d.insert_temp(Appearance::key(), self.appearance));
        self.last_appearance = self.appearance;
        if let Some(path) = self.appearance_path.as_deref() {
            if let Err(e) = self.appearance.save(path) {
                self.notice(format!("Оформление сохранено только в этом окне · {e}"));
            }
        }
        ctx.request_repaint();
    }

    fn go(&mut self, at: usize) {
        self.position = byte_boundary(self.text(), at);
        self.jump = true;
    }

    fn change_view(&mut self, view: View) {
        if view != View::Scroll {
            self.previous_page_view = view;
        }
        self.appearance.view = view;
        self.wheel = Wheel::default();
        self.turn = 0;
        self.jump = true;
    }

    fn find(&mut self) {
        self.finding = true;
        self.focus_search = true;
    }

    fn start_search(&mut self, ctx: &Context) {
        self.hit = 0;
        self.hits.clear();
        self.searching = false;
        if self.query.trim().is_empty() {
            return;
        }
        if self.text().len() >= 512 * 1024 && self.worker.is_none() {
            self.worker = SearchWorker::new(ctx.clone(), Arc::clone(&self.doc));
        }
        self.searching = self
            .worker
            .as_ref()
            .is_some_and(|worker| worker.queries.send(self.query.clone()).is_ok());
        if !self.searching {
            self.hits = search(self.text(), &self.query, 1000);
        }
    }

    fn search_bar(&mut self, ui: &mut Ui) {
        let response = ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .char_limit(512)
                .hint_text("Найти в книге")
                .desired_width((ui.available_width() - 215.0).clamp(110.0, 410.0)),
        );
        if self.focus_search {
            response.request_focus();
            self.focus_search = false;
        }
        let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let prev = ui.button("↑").on_hover_text("Предыдущее").clicked();
        let next = ui.button("↓").on_hover_text("Следующее").clicked();
        if response.changed() {
            self.start_search(ui.ctx());
        }
        let mut ready = response.changed() && !self.searching;
        if let Some(worker) = &self.worker {
            for (query, hits) in worker.results.try_iter() {
                if self.searching && query == self.query {
                    self.hits = hits;
                    self.searching = false;
                    ready = true;
                }
            }
        }
        let count = self.hits.len();
        if ready {
            self.hit = self
                .hits
                .iter()
                .position(|h| h.start >= self.position)
                .unwrap_or(0);
        } else if count > 0 {
            if prev || (enter && ui.input(|i| i.modifiers.shift)) {
                self.hit = (self.hit + count - 1) % count;
            } else if next || enter {
                self.hit = (self.hit + 1) % count;
            }
        }
        if ready || prev || next || enter {
            if let Some(hit) = self.hits.get(self.hit) {
                self.go(hit.start);
            }
            if enter {
                response.request_focus();
            }
        }
        if self.searching {
            ui.spinner();
        } else if self.hits.is_empty() {
            if !self.query.is_empty() {
                ui.weak("Нет совпадений");
            }
        } else {
            ui.label(format!(
                "{} / {}{}",
                self.hit + 1,
                self.hits.len(),
                if self.hits.len() == 1000 { "+" } else { "" }
            ));
        }
        if ui
            .button("×")
            .on_hover_text("Закрыть поиск · Esc")
            .clicked()
        {
            self.finding = false;
        }
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        let available = ui.available_width();
        let narrow = available < 785.;
        let compact = available < 885.;
        ui.spacing_mut().button_padding = vec2(9.0, 6.0);
        ui.spacing_mut().interact_size.y = 31.0;
        ui.style_mut()
            .text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(14.5));
        ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        if !narrow
            && ui
                .button("Библиотека")
                .on_hover_text("Вернуться к книгам · Esc   /   Открыть файл · Ctrl/⌘ O")
                .clicked()
        {
            self.to_shelf = true;
        }
        let current = self.chapter();
        ui.menu_button(
            if compact {
                "Главы"
            } else {
                "Оглавление"
            },
            |ui| {
                ui.set_width(290.0);
                egui::ScrollArea::vertical().max_height(280.0).show_rows(
                    ui,
                    28.0,
                    self.doc.chapters.len(),
                    |ui, rows| {
                        for i in rows {
                            let (label, at) = &self.doc.chapters[i];
                            let button = egui::Button::new(label)
                                .selected(current == i)
                                .truncate()
                                .frame(true);
                            if ui
                                .add_sized([ui.available_width(), 28.0], button)
                                .on_hover_text(label)
                                .clicked()
                            {
                                self.go(*at);
                                ui.close_menu();
                            }
                        }
                    },
                );
            },
        );
        if let Some(at) = self.back {
            if ui
                .button("‹")
                .on_hover_text("Вернуться по ссылке")
                .clicked()
            {
                self.go(at);
                self.back = None;
            }
        }
        let mode = self.appearance.view;
        let limited = mode == View::Spread
            && self
                .geometry
                .is_some_and(|(v, n, _)| v == View::Spread && n == 1);
        let label = if compact {
            "Вид"
        } else if limited {
            "Страница"
        } else {
            mode.label()
        };
        let mode_color = if self.appearance.dark {
            Color32::from_rgb(138, 208, 182)
        } else {
            Color32::from_rgb(31, 108, 90)
        };
        ui.menu_button(RichText::new(label).color(mode_color), |ui| {
            ui.set_width(204.0);
            for (view, key) in [(View::Scroll, "V"), (View::Page, ""), (View::Spread, "D")] {
                if ui
                    .add(
                        egui::Button::new(view.label())
                            .shortcut_text(key)
                            .selected(view == mode),
                    )
                    .clicked()
                {
                    self.change_view(view);
                    ui.close_menu();
                }
            }
            if limited {
                ui.small("Расширьте окно, чтобы увидеть две страницы.");
            }
            if !self.doc.images.is_empty() {
                ui.separator();
                if ui
                    .add(
                        egui::Button::new(format!("Иллюстрации · {}", self.doc.images.len()))
                            .shortcut_text("I"),
                    )
                    .clicked()
                {
                    self.pictures.open(self.position);
                    ui.close_menu();
                }
            }
        })
        .response
        .on_hover_text("Режим чтения · V / D");
        if narrow {
            ui.menu_button("Книга", |ui| {
                if ui.button("Библиотека · Esc").clicked() {
                    self.to_shelf = true;
                    ui.close_menu();
                }
                if ui.button("Диалоги и голоса · G").clicked() {
                    self.open_dialogues(None);
                    ui.close_menu();
                }
                if ui.button("Слушать · L").clicked() {
                    self.listen(ui.ctx());
                    ui.close_menu();
                }
                if ui.button("Открыть…").clicked() {
                    self.open = true;
                    ui.close_menu();
                }
                if ui.button("Скорочтение · R").clicked() {
                    self.begin_speed(ui.ctx());
                    ui.close_menu();
                }
                if ui.button("Метки · M").clicked() {
                    self.notes.open_list();
                    ui.close_menu();
                }
                if ui.button("Добавить закладку").clicked() {
                    self.bookmark = true;
                    ui.close_menu();
                }
                if ui.button("Цитата или заметка · N").clicked() {
                    self.annotate();
                    ui.close_menu();
                }
            });
        } else if ui
            .button("Скорочтение")
            .on_hover_text("С выделения или текущего места · R")
            .clicked()
        {
            self.begin_speed(ui.ctx());
        }
        if !narrow {
            if ui
                .button("Диалоги")
                .on_hover_text("Персонажи, реплики и голоса · G")
                .clicked()
            {
                self.open_dialogues(None);
            }
            if ui
                .button(if self.dialogues.playing() {
                    "Пауза"
                } else {
                    "Слушать"
                })
                .on_hover_text("Читать вслух с текущего места · L")
                .clicked()
            {
                self.listen(ui.ctx());
            }
        }
        let center = ui.max_rect().center();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.menu_button(RichText::new("Аа").size(17.0), |ui| {
                ui.set_width(255.);
                egui::ScrollArea::vertical()
                    .max_height((ui.ctx().screen_rect().height() - 88.).clamp(170., 465.))
                    .show(ui, |ui| {
                        ui.set_width(240.);
                        ui.label("Текст");
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut self.appearance.serif, true, "Книжный");
                            ui.selectable_value(&mut self.appearance.serif, false, "Без засечек");
                        });
                        ui.add(
                            egui::Slider::new(&mut self.appearance.size, 14.0..=42.0)
                                .integer()
                                .text("Размер"),
                        );
                        ui.add(
                            egui::Slider::new(&mut self.appearance.spacing, 1.15..=2.0)
                                .fixed_decimals(2)
                                .text("Интервал"),
                        );
                        ui.add(
                            egui::Slider::new(&mut self.appearance.width, 340.0..=990.0)
                                .integer()
                                .text("Ширина"),
                        );
                        ui.separator();
                        ui.checkbox(&mut self.appearance.dark, "Тёмная тема");
                        self.appearance.typo.controls(ui);
                    });
            });
            if !narrow {
                if ui
                    .button("☆")
                    .on_hover_text("Добавить закладку · Ctrl/⌘ D")
                    .clicked()
                {
                    self.bookmark = true;
                }
                if !self.selection.is_empty() {
                    if ui
                        .button(RichText::new("Цитата").color(mode_color))
                        .on_hover_text("Сохранить цитату · N")
                        .clicked()
                    {
                        self.annotate();
                    }
                } else {
                    ui.menu_button("Метки", |ui| {
                        if ui.button("Все метки · M").clicked() {
                            self.notes.open_list();
                            ui.close_menu();
                        }
                        if ui.button("Добавить заметку · N").clicked() {
                            self.annotate();
                            ui.close_menu();
                        }
                    });
                }
            }
            if ui
                .selectable_label(self.finding, "Поиск")
                .on_hover_text("Поиск по тексту · Ctrl/⌘ F")
                .clicked()
            {
                if self.finding {
                    self.finding = false;
                } else {
                    self.find();
                }
            }
            if ui.available_width() > 80.0 {
                let available = ui.available_rect_before_wrap();
                let max_width =
                    2.0 * (center.x - available.left()).min(available.right() - center.x);
                if max_width > 80.0 {
                    let rect = Rect::from_center_size(
                        pos2(center.x, available.center().y),
                        vec2(max_width - 12.0, 31.0),
                    );
                    ui.put(
                        rect,
                        egui::Label::new(RichText::new(&self.title).size(15.0))
                            .halign(egui::Align::Center)
                            .truncate(),
                    );
                }
            }
        });
    }

    fn chapter(&self) -> usize {
        self.doc
            .chapters
            .partition_point(|(_, at)| *at <= self.position)
            .saturating_sub(1)
    }

    fn footer(&mut self, ui: &mut Ui, accent: Color32) {
        // Buttons and a continuous progress bar use the same height. A
        // transient notice must not repaginate the book under the reader.
        ui.set_min_height(28.);
        let progress = self.position as f32 / self.text().len().max(1) as f32;
        let chapter = self.chapter();
        let label = self
            .doc
            .chapters
            .get(chapter)
            .map_or(self.title.as_str(), |(name, _)| name);
        if self.appearance.view != View::Scroll {
            for (i, label) in ["‹", "›"].into_iter().enumerate() {
                if ui
                    .add_enabled(
                        self.can_turn[i],
                        egui::Button::new(RichText::new(label).size(20.)).min_size(vec2(32., 24.)),
                    )
                    .on_hover_text(if i == 0 {
                        "Назад · Page Up"
                    } else {
                        "Вперёд · Page Down"
                    })
                    .clicked()
                {
                    self.turn = if i == 0 { -1 } else { 1 };
                }
            }
        }
        self.timer.menu(ui);
        let w = (ui.available_width() * 0.34).min(255.0);
        ui.allocate_ui(vec2(w, 24.0), |ui| {
            ui.add(egui::Label::new(RichText::new(label).size(14.0).color(accent)).truncate())
                .on_hover_text(label);
        });
        ui.add_space(12.0);
        let (r, response) = ui.allocate_exact_size(
            vec2((ui.available_width() - 70.0).max(10.0), 24.0),
            Sense::click_and_drag(),
        );
        let y = r.center().y;
        let x = r.left() + progress * r.width();
        let p = ui.painter();
        p.line_segment(
            [r.left_center(), r.right_center()],
            (3.0, accent.gamma_multiply(0.23)),
        );
        p.line_segment([r.left_center(), pos2(x, y)], (3.0, accent));
        p.circle_filled(
            pos2(x, y),
            if response.hovered() { 6.0 } else { 4.0 },
            accent,
        );
        if response.clicked() || response.dragged() {
            if let Some(point) = response.interact_pointer_pos() {
                let t = ((point.x - r.left()) / r.width()).clamp(0.0, 1.0);
                self.go((t * self.text().len() as f32) as usize);
            }
        }
        ui.label(RichText::new(format!("{:.1} %", progress * 100.0)).color(accent));
    }

    fn keys(&mut self, ctx: &Context) {
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            self.find();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::O)) {
            self.open = true;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::D)) {
            self.bookmark = true;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if ctx.memory(|m| m.any_popup_open()) {
                return;
            }
            if self.finding {
                self.finding = false;
            } else if !self.selection.is_empty() {
                self.selection = 0..0;
            } else if self.dialogues.active() {
                self.dialogues.stop();
            } else if !ctx.memory(|m| m.any_popup_open()) && !ctx.wants_keyboard_input() {
                self.to_shelf = true;
            }
        }
        if ctx.wants_keyboard_input() {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::G)) {
            self.open_dialogues(None);
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::L)) {
            self.listen(ctx);
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::R)) {
            self.begin_speed(ctx);
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::M)) {
            self.notes.open_list();
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::N)) {
            self.annotate();
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::D)) {
            self.change_view(if self.appearance.view == View::Spread {
                View::Page
            } else {
                View::Spread
            });
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::V)) {
            self.change_view(if self.appearance.view == View::Scroll {
                self.previous_page_view
            } else {
                View::Scroll
            });
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::I)) {
            if self.doc.images.is_empty() {
                self.notice("В этой книге нет иллюстраций".into());
            } else {
                self.pictures.open(self.position);
                return;
            }
        }
        if ctx.input(|i| i.key_pressed(Key::Home)) {
            self.go(0);
        }
        if ctx.input(|i| i.key_pressed(Key::End)) {
            self.go(self.text().len());
        }
        if ctx.input(|i| i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals)) {
            self.appearance.size = (self.appearance.size + 1.0).min(42.0);
        }
        if ctx.input(|i| i.key_pressed(Key::Minus)) {
            self.appearance.size = (self.appearance.size - 1.0).max(14.0);
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::A)) {
            self.selection = 0..self.text().len();
        }
        if !self.selection.is_empty()
            && ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy)))
        {
            ctx.copy_text(self.text()[self.selection.clone()].into());
            self.notice("Скопировано".into());
        }
    }

    fn interact(&mut self, ui: &mut Ui, response: &egui::Response, groups: &[LineGroup]) {
        let hit = |point: Pos2| {
            groups
                .iter()
                .filter(|g| g.clip.is_positive())
                .min_by(|a, b| {
                    a.clip
                        .distance_sq_to_pos(point)
                        .total_cmp(&b.clip.distance_sq_to_pos(point))
                })
                .map_or(self.position, |g| {
                    let mut p = g.clip.clamp(point);
                    p.y = p.y.min(g.clip.bottom() - 0.5);
                    if p.y < g.origin.y {
                        g.block.start as usize
                    } else {
                        g.byte(p)
                    }
                })
        };
        if response.drag_started() {
            if let Some(p) = ui.input(|i| i.pointer.press_origin()) {
                self.drag_start = hit(p);
            }
        }
        if let Some(p) = response.interact_pointer_pos() {
            let at = hit(p);
            if response.dragged() {
                self.selection = at.min(self.drag_start)..at.max(self.drag_start);
            } else if response.double_clicked() {
                let s = self.text();
                let lo = s[..at]
                    .char_indices()
                    .rev()
                    .take_while(|(_, c)| c.is_alphanumeric())
                    .last()
                    .map_or(at, |(i, _)| i);
                let hi = s[at..]
                    .find(|c: char| !c.is_alphanumeric())
                    .map_or(s.len(), |i| i + at);
                self.selection = lo..hi;
            } else if response.clicked() {
                self.selection = 0..0;
            }
        }
        if response.secondary_clicked() {
            self.dialogues.cursor = response.interact_pointer_pos().map(hit);
        }
        response.context_menu(|ui| {
            if ui
                .button(if self.selection.is_empty() {
                    "Диалоги и голоса · G"
                } else {
                    "Назначить говорящего · G"
                })
                .clicked()
            {
                let cursor = self.dialogues.cursor.take();
                self.open_dialogues(cursor);
                ui.close_menu();
            }
            if ui
                .button(if self.selection.is_empty() {
                    "Заметка к месту · N"
                } else {
                    "Сохранить цитату · N"
                })
                .clicked()
            {
                self.annotate();
                ui.close_menu();
            }
            if ui.button("Скорочтение · R").clicked() {
                self.begin_speed(ui.ctx());
                ui.close_menu();
            }
            if ui.button("Все метки · M").clicked() {
                self.notes.open_list();
                ui.close_menu();
            }
            if ui
                .add_enabled(!self.selection.is_empty(), egui::Button::new("Скопировать"))
                .clicked()
            {
                ui.ctx()
                    .copy_text(self.text()[self.selection.clone()].into());
                ui.close_menu();
            }
            if ui.button("Добавить закладку").clicked() {
                self.bookmark = true;
                ui.close_menu();
            }
        });
    }

    fn page(&mut self, ui: &mut Ui, accent: Color32, ink: Color32) {
        let full = ui.available_rect_before_wrap();
        let response = ui
            .allocate_rect(full, Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::Text);
        let mode = self.appearance.view;
        let columns = mode.columns(full, self.appearance.width, self.appearance.size);
        let rect = columns[0];
        let width = rect.width();
        let ctx = ui.ctx();
        let mut delta = if response.hovered() {
            -ctx.input(|i| i.smooth_scroll_delta.y)
        } else {
            0.0
        };
        let mut turn = std::mem::take(&mut self.turn);
        if mode != View::Scroll && response.hovered() {
            ctx.input(|i| {
                for event in &i.events {
                    if let egui::Event::MouseWheel {
                        unit,
                        delta,
                        modifiers,
                    } = event
                    {
                        if modifiers.command || modifiers.ctrl {
                            continue;
                        }
                        let motion = if delta.x.abs() > delta.y.abs() {
                            -delta.x
                        } else {
                            -delta.y
                        };
                        let step =
                            self.wheel
                                .turn(i.time, motion, *unit != egui::MouseWheelUnit::Point);
                        if step != 0 {
                            turn = step;
                        }
                    }
                }
            });
        }
        if !ctx.wants_keyboard_input() {
            ctx.input(|i| {
                let page = (rect.height() - self.appearance.size * self.appearance.spacing * 1.5)
                    .max(30.0);
                if i.key_pressed(Key::PageDown)
                    || i.key_pressed(Key::ArrowRight)
                    || (i.key_pressed(Key::Space) && !i.modifiers.shift)
                {
                    delta += page;
                    turn = 1;
                }
                if i.key_pressed(Key::PageUp)
                    || i.key_pressed(Key::ArrowLeft)
                    || (i.key_pressed(Key::Space) && i.modifiers.shift)
                {
                    delta -= page;
                    turn = -1;
                }
                if i.key_pressed(Key::ArrowDown) {
                    delta += self.appearance.size * self.appearance.spacing;
                    turn = 1;
                }
                if i.key_pressed(Key::ArrowUp) {
                    delta -= self.appearance.size * self.appearance.spacing;
                    turn = -1;
                }
            });
        }
        let style = Style {
            width,
            size: self.appearance.size,
            spacing: self.appearance.spacing,
            typo: self.appearance.typo,
            serif: self.appearance.serif && ctx.fonts(|f| f.families().contains(&serif())),
        };
        let geometry = (mode, columns.len(), rect.height());
        let reflow =
            self.jump || self.viewport.style != Some(style) || self.geometry != Some(geometry);
        let at = reflow.then_some(self.position);
        let shape = |block| {
            let mut group = style.shape(ctx, &self.doc.body, block);
            let line = group
                .galley
                .rows
                .first()
                .map_or(style.size, |r| r.rect.height());
            let limit = (rect.height() * 0.46).min((rect.height() - line - 2.).max(0.));
            group.picture_height = self.pictures.height(block.start as usize, width, limit);
            group.height += group.picture_height;
            group
        };
        let groups = if mode == View::Scroll {
            let groups = self.viewport.layout(&self.blocks, rect, at, delta, shape);
            if delta != 0.0 {
                if let Some(g) = groups
                    .iter()
                    .find(|g| g.origin.y + g.galley.size().y > rect.top())
                {
                    self.position = if g.origin.y > rect.top() {
                        g.block.start as usize
                    } else {
                        g.byte(pos2(rect.left(), rect.top()))
                    };
                }
                ctx.request_repaint();
            }
            groups
        } else {
            if columns.len() == 2 {
                let mid = full.center().x;
                // Draw a quiet spine outside the text columns.
                let shade = if self.appearance.dark {
                    Color32::BLACK
                } else {
                    Color32::from_rgb(91, 70, 44)
                };
                for i in 0..15 {
                    let alpha = (15 - i) as f32 / 15.;
                    for d in [-1., 1.] {
                        let x = mid + d * (i as f32 + 0.5);
                        ui.painter().line_segment(
                            [pos2(x, full.top()), pos2(x, full.bottom())],
                            (1., shade.gamma_multiply(alpha * alpha * 0.095)),
                        );
                    }
                }
                ui.painter()
                    .vline(mid, full.y_range(), (1., shade.gamma_multiply(0.18)));
            }
            let spread = self.pages.layout(&self.blocks, &columns, at, turn, shape);
            let navigation = [spread.has_prev, spread.has_next];
            if navigation != self.can_turn || reflow || turn != 0 {
                ctx.request_repaint();
            }
            self.can_turn = navigation;
            if spread.moved && !spread.groups.is_empty() {
                self.position = spread.start;
            }
            spread.groups
        };
        self.jump = false;
        self.geometry = Some(geometry);
        self.viewport.style = Some(style);
        self.interact(ui, &response, &groups);
        let highlight = accent.gamma_multiply(0.28);
        self.visible_text(&groups);
        let mut follow = None;
        for g in groups {
            if !g.clip.is_positive() {
                continue;
            }
            let painter = ui.painter_at(g.clip);
            if g.picture_height > 0. {
                let top = g.origin.y - g.picture_height;
                let image = Rect::from_min_size(
                    pos2(g.clip.left(), top),
                    vec2(g.clip.width(), g.picture_height),
                );
                let clip = ui.clip_rect();
                ui.set_clip_rect(clip.intersect(g.clip));
                self.pictures
                    .paint(ui, &self.doc, g.block.start as usize, image, accent);
                ui.set_clip_rect(clip);
            }
            self.dialogues
                .paint(&g, &painter, self.appearance.dark, &response, accent);
            if let Some(idx) = self.notes.highlight(
                &g,
                &painter,
                accent,
                self.appearance.dark,
                response.hover_pos(),
            ) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                if response.clicked() {
                    self.notes.existing(idx);
                }
            }
            if self.finding {
                let b = g.block.range();
                let start = self.hits.partition_point(|h| h.end <= b.start);
                for (i, h) in self
                    .hits
                    .iter()
                    .enumerate()
                    .skip(start)
                    .take_while(|(_, h)| h.start < b.end)
                {
                    g.highlight(
                        &painter,
                        h,
                        if i == self.hit {
                            Color32::from_rgba_unmultiplied(235, 163, 36, 140)
                        } else {
                            highlight
                        },
                    );
                }
            }
            g.highlight(&painter, &self.selection, highlight);
            let block = g.block.range();
            let start = self
                .doc
                .links
                .partition_point(|(at, _, _)| *at < block.start);
            for (at, label, to) in self.doc.links[start..]
                .iter()
                .take_while(|(at, _, _)| *at < block.end)
            {
                if let Some(i) = self.doc.body[*at..block.end].find(label.as_str()) {
                    let range = *at + i..*at + i + label.len();
                    g.highlight(&painter, &range, accent.gamma_multiply(0.14));
                    if response.hover_pos().is_some_and(|p| {
                        g.clip.contains(p)
                            && p.y >= g.origin.y
                            && p.y < g.origin.y + g.galley.size().y
                            && range.contains(&g.byte(p))
                    }) {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        if response.clicked() {
                            follow = Some(*to);
                        }
                    }
                }
            }
            if g.block.role == Role::Quote {
                let x = g.clip.left() + 3.;
                painter.vline(
                    x,
                    g.origin.y..=g.origin.y + g.galley.size().y,
                    egui::Stroke::new(2_f32, accent.gamma_multiply(0.6)),
                );
            }
            let color = if g.block.role == Role::Heading {
                accent
            } else {
                ink
            };
            painter.galley(g.origin, g.galley, color);
        }
        if let Some(at) = follow {
            self.back = Some(self.position);
            self.go(at);
            ui.ctx().request_repaint();
        }
    }

    pub fn show(&mut self, ctx: &Context) {
        if self.timer.expired(ctx) {
            if self.dialogues.playing() {
                self.dialogues.pause();
            } else if self.dialogues.open() {
                self.dialogues.stop();
            }
            if self.speed.active() {
                self.speed.sleep(ctx);
            } else {
                self.notice("Таймер сна · чтение приостановлено".into());
            }
        }
        if !self.pictures.is_open()
            && !self.speed.active()
            && !self.notes.active()
            && !self.dialogues.open()
        {
            if let Some(message) = self.timer.shortcut(ctx) {
                self.notice(message);
            }
            self.keys(ctx);
        }
        let (paper, panel, ink, accent) = if self.appearance.dark {
            (
                Color32::from_rgb(27, 31, 34),
                Color32::from_rgb(34, 40, 44),
                Color32::from_rgb(230, 228, 215),
                Color32::from_rgb(138, 208, 182),
            )
        } else {
            (
                Color32::from_rgb(250, 247, 239),
                Color32::from_rgb(242, 239, 230),
                Color32::from_rgb(45, 45, 38),
                Color32::from_rgb(31, 108, 90),
            )
        };
        if ctx.style().visuals.dark_mode != self.appearance.dark {
            ctx.set_visuals(if self.appearance.dark {
                egui::Visuals::dark()
            } else {
                egui::Visuals::light()
            });
        }
        if self.dialogues.open() {
            self.dialogue_panel(ctx);
            return;
        }
        if self.notes.active() || self.pictures.is_open() {
            self.dialogues.pause();
        }
        if self.speed.active() {
            self.speed.show(
                ctx,
                &self.doc.body,
                &mut self.position,
                self.appearance.dark,
                &mut self.timer,
            );
            if std::mem::take(&mut self.speed.edit_roles) {
                self.speed.release_script();
                self.open_dialogues(None);
                ctx.request_repaint();
            } else if !self.speed.active() {
                self.speed.release_script();
                self.go(self.position);
                self.wheel = Wheel::default();
                self.turn = 0;
                ctx.request_repaint();
            }
            return;
        }
        if self.notes.active() {
            if let Some(at) = self.notes.show(ctx, paper, accent, &self.doc.body) {
                self.back = Some(self.position);
                self.selection = 0..0;
                self.go(at);
            }
            return;
        }
        if self.pictures.is_open() {
            self.pictures.show(ctx, &self.doc);
            return;
        }
        let frame = Frame::new()
            .fill(panel)
            .inner_margin(egui::Margin::symmetric(14, 7));
        egui::TopBottomPanel::top("tools")
            .frame(frame)
            .show(ctx, |ui| {
                ui.horizontal(|ui| self.toolbar(ui));
                if self.finding {
                    ui.horizontal(|ui| self.search_bar(ui));
                }
            });
        if self.notes.active() || self.speed.active() || self.dialogues.open() {
            ctx.request_repaint();
        }
        self.save_appearance(ctx);
        self.listen_bar(ctx, frame);
        egui::TopBottomPanel::bottom("progress")
            .frame(frame)
            .show(ctx, |ui| {
                if let Some((msg, time)) = &self.notice {
                    let timeout = Duration::from_secs(5);
                    if let Some(left) = timeout.checked_sub(time.elapsed()) {
                        egui::Area::new(egui::Id::new("notice"))
                            .anchor(egui::Align2::CENTER_BOTTOM, vec2(0., -50.))
                            .order(egui::Order::Foreground)
                            .interactable(false)
                            .show(ctx, |ui| {
                                ui.set_max_width((ctx.screen_rect().width() - 60.).max(240.));
                                egui::Frame::new()
                                    .fill(panel)
                                    .corner_radius(6)
                                    .inner_margin(egui::Margin::symmetric(12, 8))
                                    .show(ui, |ui| {
                                        ui.colored_label(accent, msg);
                                    });
                            });
                        ctx.request_repaint_after(left);
                    } else {
                        self.notice = None;
                    }
                }
                ui.horizontal(|ui| self.footer(ui, accent));
            });
        egui::CentralPanel::default()
            .frame(Frame::new().fill(paper))
            .show(ctx, |ui| self.page(ui, accent, ink));
        if self.notes.active() || self.speed.active() {
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialogue_shortcut_returns_to_the_same_book_even_after_speed_mode() {
        let ctx = Context::default();
        let body = "Глава 1\n— Кто здесь? — спросила Анна.\n— Свои! — ответил Олег.\n";
        let doc = Document::plain(body.as_bytes().to_vec(), true).unwrap();
        let cast = crate::dialogue::Cast {
            enabled: true,
            ..Default::default()
        };
        let script = crate::dialogue::Script::parse(&doc.body, &cast);
        assert!(script.cues.len() >= 2);
        let mut reader = Reader::from_context(&ctx, "Пример".into(), doc, 0);
        reader.set_script(script, cast, false);
        for width in [420., 990.] {
            for k in [
                Key::R,
                Key::G,
                Key::Escape,
                Key::Escape,
                Key::G,
                Key::Escape,
            ] {
                let _ = ctx.run(
                    egui::RawInput {
                        events: vec![key(k)],
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 420.))),
                        ..Default::default()
                    },
                    |ctx| reader.show(ctx),
                );
                assert_eq!(reader.dialogues.open(), k == Key::G);
                assert!(!reader.take_back());
            }
        }
        assert_eq!(reader.text(), body.trim_end());
    }

    #[test]
    fn appearance_is_saved_on_change_and_survives_write_errors_in_session() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("native-reading.json");
        let ctx = Context::default();
        let blank = || Document::plain(b"Chapter 1".to_vec(), true).unwrap();
        let mut reader = Reader::from_context(&ctx, "A".into(), blank(), 0);
        reader.appearance_path = Some(path.clone());
        reader.save_appearance(&ctx);
        assert!(!path.exists());
        let chosen = Appearance {
            view: View::Spread,
            dark: !reader.appearance.dark,
            serif: false,
            size: 31.0,
            width: 910.0,
            spacing: 1.7,
            typo: Default::default(),
        };
        reader.appearance = chosen;
        reader.save_appearance(&ctx);
        assert_eq!(
            Appearance::restore(&Context::default(), Some(&path)),
            chosen
        );
        reader.appearance_path = Some(path.join("not-a-directory"));
        reader.appearance.width = 450.0;
        reader.save_appearance(&ctx);
        assert!(reader.notice.is_some());
        let next = Reader::from_context(&ctx, "B".into(), blank(), 0);
        assert_eq!(next.appearance, reader.appearance);
        assert_eq!(
            Appearance::restore(&Context::default(), Some(&path)),
            chosen
        );
        std::fs::write(&path, b"incomplete").unwrap();
        assert_eq!(
            Appearance::restore(&Context::default(), Some(&path)).width,
            COLUMN
        );
        assert_eq!(std::fs::read(path).unwrap(), b"incomplete");
    }

    #[test]
    fn bounded_chunks_preserve_all_characters_and_paragraph_boundaries() {
        let line = format!(
            "{} {}",
            "🐋е\u{301}…".repeat(1450),
            "длинный текст ".repeat(600)
        );
        let doc = Document::plain(format!("Глава 1\n\n{line}").into_bytes(), true).unwrap();
        let spans = blocks(&doc);
        assert!(spans.iter().all(|b| b.range().len() <= CHUNK));
        assert_eq!(spans[0].role, Role::Heading);
        assert_eq!(spans[1].role, Role::Blank);
        assert_eq!(
            spans[2..]
                .iter()
                .map(|b| &doc.body[b.range()])
                .collect::<String>(),
            line
        );
    }

    #[test]
    fn scrolling_720_steps_each_way_is_reversible_and_only_shapes_nearby_text() {
        let doc = Document::plain(
            "Сквозь лес бежала светлая дорога.\n\n"
                .repeat(2100)
                .into_bytes(),
            true,
        )
        .unwrap();
        let spans = blocks(&doc);
        let ctx = Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            for width in [240.0, 730.0] {
                let rect = Rect::from_min_size(Pos2::ZERO, vec2(width, 420.0));
                let style = Style {
                    size: 22.0,
                    width,
                    serif: false,
                    spacing: 1.45,
                    typo: Default::default(),
                };
                let mut view = Viewport::default();
                let mut prev = 0;
                for delta in [17.5, -17.5] {
                    for _ in 0..720 {
                        let shaped = std::cell::Cell::new(0);
                        let groups = view.layout(&spans, rect, None, delta, |b| {
                            shaped.set(shaped.get() + 1);
                            style.shape(ctx, &doc.body, b)
                        });
                        let top = &groups[0];
                        let last = groups.last().unwrap();
                        let byte = top.byte(rect.min);
                        assert!(if delta > 0.0 {
                            byte >= prev
                        } else {
                            byte <= prev
                        });
                        assert!(doc.body.is_char_boundary(byte));
                        assert!(top.origin.y <= 0.01 && last.origin.y + last.height >= 419.99);
                        assert!(shaped.get() < 45);
                        prev = byte;
                    }
                    if delta > 0.0 {
                        assert!(prev > 4000);
                    }
                }
                assert_eq!(prev, 0);
                assert!(view.offset.abs() < 0.02);
                let last = view
                    .layout(&spans, rect, Some(doc.body.len()), 0.0, |b| {
                        style.shape(ctx, &doc.body, b)
                    })
                    .pop()
                    .unwrap();
                assert_eq!(last.block.range().end, doc.body.len());
                assert!((last.origin.y + last.height - rect.bottom()).abs() < 0.02);
            }
        });
    }

    pub(super) fn key(key: Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn reflow_and_theme_keep_utf8_anchor_selection_and_copy() {
        let ctx = Context::default();
        let doc = Document::plain(
            "Русский текст, ё и 🌔. Это абзац. "
                .repeat(900)
                .into_bytes(),
            true,
        )
        .unwrap();
        let offset = doc.body.char_indices().nth(2041).unwrap().0;
        let mut reader = Reader::from_context(&ctx, "Тестовая книга".into(), doc, offset);
        reader.selection = 0.."Русский текст, ё и 🌔".len();
        let draw = |reader: &mut Reader, w, events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, 500.0))),
                    events,
                    ..Default::default()
                },
                |ctx| reader.show(ctx),
            )
        };
        let _ = draw(&mut reader, 950.0, vec![]);
        reader.appearance.dark = !reader.appearance.dark;
        reader.appearance.size = 30.0;
        let output = draw(&mut reader, 420.0, vec![egui::Event::Copy]);
        assert_eq!(reader.position(), offset);
        assert_eq!(
            &reader.text()[reader.selection.clone()],
            "Русский текст, ё и 🌔"
        );
        assert!(output.platform_output.commands.iter().any(
            |cmd| matches!(cmd,egui::OutputCommand::CopyText(t) if t=="Русский текст, ё и 🌔")
        ));
        let _ = draw(&mut reader, 420.0, vec![key(Key::PageDown)]);
        assert!(reader.position() > offset);
        let _ = draw(&mut reader, 420.0, vec![key(Key::Home)]);
        assert_eq!(reader.position(), 0);
    }
    #[test]
    fn page_controls_reflow_and_boundary_events_keep_their_source_anchor() {
        let ctx = Context::default();
        let data = "Начало. Здесь будет много текста.\n\nТихое море и скалы. 🌊\n".repeat(200);
        let doc = Document::plain(data.into_bytes(), true).unwrap();
        let mut reader = Reader::from_context(&ctx, "Тест".into(), doc, 0);
        let mut draw = |width, events| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 540.))),
                    events,
                    ..Default::default()
                },
                |ctx| reader.show(ctx),
            );
            (
                reader.position,
                reader.geometry.unwrap(),
                reader.appearance.view,
            )
        };
        draw(1024., vec![]);
        let start = draw(1024., vec![key(Key::D)]);
        assert_eq!(start.1 .1, 2);
        let page = draw(1024., vec![key(Key::PageDown)]);
        assert!(page.0 > 0);
        assert_eq!(draw(1024., vec![key(Key::PageUp)]).0, start.0);
        assert_eq!(draw(1024., vec![key(Key::ArrowRight)]).0, page.0);
        let narrow = draw(420., vec![]);
        assert_eq!((narrow.0, narrow.1 .1, narrow.2), (page.0, 1, View::Spread));
        assert_eq!(draw(1024., vec![]), page);
        let flow = draw(1024., vec![key(Key::V)]);
        assert_eq!((flow.0, flow.2), (page.0, View::Scroll));
        assert_eq!(draw(1024., vec![key(Key::V)]), page);
        let single = draw(1024., vec![key(Key::D)]);
        assert_eq!((single.0, single.1 .1, single.2), (page.0, 1, View::Page));
        let end = draw(1024., vec![key(Key::End)]);
        assert_eq!(draw(1024., vec![key(Key::ArrowRight)]), end);
        assert!(draw(1024., vec![key(Key::ArrowLeft)]).0 < end.0);
    }

    #[test]
    fn wheel_distinguishes_notches_from_a_swipe_and_its_inertia() {
        let mut wheel = Wheel::default();
        assert_eq!(wheel.turn(0., 6., false), 0);
        assert_eq!(wheel.turn(0.02, 16., false), 1);
        for i in 1..25 {
            assert_eq!(wheel.turn(0.02 + i as f64 * 0.02, 35., false), 0);
        }
        assert_eq!(wheel.turn(0.54, -42., false), -1);
        assert_eq!(wheel.turn(1., -40., false), -1);
        assert_eq!(wheel.turn(1.02, 1., true), 1);
        assert_eq!(wheel.turn(1.04, 1., true), 1);
    }

    #[test]
    fn old_preferences_default_to_continuous_text() {
        let before = r#"{"dark":true,"serif":false,"size":26,"width":710,"spacing":1.5}"#;
        let appearance: Appearance = serde_json::from_str(before).unwrap();
        assert_eq!(appearance.view, View::Scroll);
        assert!(appearance.dark && !appearance.serif);
        assert_eq!(appearance.size, 26.);
    }

    #[test]
    fn image_viewer_above_the_text_releases_escape_without_closing_the_book() {
        use base64::Engine;
        let ctx = Context::default();
        let mut doc = Document::plain(
            "Северное море.\nГлава 2. Снег\n".repeat(100).into_bytes(),
            true,
        )
        .unwrap();
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(200, 100)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let url = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(png.into_inner())
        );
        doc.images.push((0, url.clone(), "Маяк".to_string()));
        doc.images
            .push((doc.chapters[1].1, url, "Море".to_string()));
        let mut reader = Reader::from_context(&ctx, "Тест".into(), doc, 0);
        reader.change_view(View::Spread);
        let draw = |r: &mut Reader, events| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 650.))),
                    events,
                    ..Default::default()
                },
                |ctx| r.show(ctx),
            );
        };
        draw(&mut reader, vec![]);
        draw(&mut reader, vec![]);
        let pos = pos2(236., 118.);
        for pressed in [true, false] {
            draw(
                &mut reader,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
        assert!(reader.pictures.is_open());
        for command in [Key::ArrowRight, Key::Plus, Key::Escape] {
            draw(&mut reader, vec![key(command)]);
        }
        assert!(!reader.pictures.is_open());
        assert_eq!(reader.position, 0);
        assert_eq!(reader.appearance.view, View::Spread);
        reader.selection = 0.."Северное".len();
        draw(&mut reader, vec![key(Key::I)]);
        assert!(reader.pictures.is_open());
        draw(&mut reader, vec![key(Key::Escape)]);
        assert_eq!(reader.selection, 0.."Северное".len());
    }
}
