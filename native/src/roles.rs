//! Book-local cast editor. Everything here, including navigation and corrections,
//! refers to original UTF-8 bytes. Opening this panel never starts playback.
use crate::dialogue::{Cast, Role, Script, Span, AUTHOR, UNKNOWN};
use eframe::egui::{self, Color32, Context, Key, RichText, Ui};
use std::collections::BTreeMap;

pub fn tint(slot: usize, dark: bool) -> Color32 {
    let (r, g, b) = match (slot, dark) {
        (0, true) => (128, 216, 190),
        (0, false) => (17, 103, 88),
        (1, true) => (158, 191, 251),
        (1, false) => (58, 86, 157),
        (_, true) => (246, 184, 142),
        (_, false) => (157, 69, 22),
    };
    Color32::from_rgb(r, g, b)
}

fn name_label(name: &str, cast: &Cast, dark: bool) -> RichText {
    let text = RichText::new(name);
    match cast.color(name) {
        _ if name == AUTHOR => text,
        3 => text.strong(),
        4 => text,
        slot => text.color(tint(slot, dark)),
    }
}

// Use the terminal profile's punctuation rules and prefer an exact abbreviation
// over a bare word. Keep one bounded, non-recursive pass through speech input.
pub fn pronounce(text: &str, role: &Role) -> String {
    let replacement = |token: &str| {
        if token.len() > 100 || token.is_empty() {
            return None;
        }
        let key = token.to_lowercase();
        role.dictionary
            .iter()
            .take(64)
            .find(|(k, v)| k == &key && !v.is_empty() && v.len() <= 160)
            .map(|(_, v)| (v, token.len()))
    };
    let mut result = String::new();
    let mut budget = 8192_usize;
    for token in text.split_inclusive(char::is_whitespace) {
        let start = token.trim_start_matches(['«', '“', '"', '(', '—']);
        let core =
            start.trim_end_matches(|c: char| c.is_whitespace() || ".,!?;:…)»”\"".contains(c));
        let with_dot = start[core.len()..].starts_with('.');
        let word = if with_dot {
            replacement(&start[..core.len() + 1])
        } else {
            None
        };
        if let Some((v, n)) = word
            .or_else(|| replacement(core))
            .filter(|(v, _)| v.len() <= budget)
        {
            result.push_str(&token[..token.len() - start.len()]);
            result.push_str(v);
            result.push_str(&start[n..]);
            budget -= v.len();
        } else {
            result.push_str(token);
        }
    }
    result.replace(['[', ']'], " ")
}

fn dictionary(input: &str) -> Result<Vec<(String, String)>, String> {
    let mut words = Vec::new();
    for pair in input
        .split(['|', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let (key, value) = pair
            .split_once('=')
            .ok_or("Введите слово и произношение через знак =")?;
        let key = key.trim().to_lowercase();
        let value = value.trim();
        if key.is_empty()
            || key.len() > 100
            || key.contains(char::is_whitespace)
            || value.is_empty()
            || value.len() > 160
            || value.contains(['[', ']'])
            || words.len() >= 64
        {
            return Err("До 64 слов без пробелов слева. Проверьте произношение".into());
        }
        words.push((key, value.into()));
    }
    Ok(words)
}

fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && !s.contains(['|', '[', ']', '\n', '\r'])
        && s.chars().count() <= 48
        && !matches!(s, AUTHOR | UNKNOWN)
}

fn aliases(input: &str, name: &str, cast: &Cast) -> Result<Vec<String>, String> {
    let mut aliases = input
        .split('|')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>();
    aliases.sort();
    aliases.dedup();
    if aliases.len() > 32
        || aliases.iter().any(|a| {
            let current = cast.resolve(a);
            !valid_name(a)
                || a == name
                || cast.roles.contains_key(a)
                || (current != a && current != name)
        })
    {
        return Err("До 32 имён без совпадений с настроенными ролями".into());
    }
    Ok(aliases)
}

fn brief(s: &str, limit: usize) -> String {
    let mut chars = s.trim().chars();
    let mut text = chars
        .by_ref()
        .take(limit)
        .collect::<String>()
        .replace(['\n', '\r'], " ");
    if chars.next().is_some() {
        text.push('…');
    }
    text
}

#[derive(Default, PartialEq, Eq)]
enum Filter {
    #[default]
    All,
    Unnamed,
    Edited,
    Person(String),
}

struct Index {
    names: Vec<(String, usize)>,
    rows: Vec<usize>,
    unknown: usize,
    edited: usize,
    total: usize,
}

impl Index {
    fn build(script: &Script, cast: &Cast, bounds: Span, filter: &Filter) -> Self {
        let mut totals = BTreeMap::<&str, usize>::new();
        let mut rows = vec![];
        let mut edited = 0;
        let mut total = 0;
        let mut resolved = BTreeMap::new();
        for (i, cue) in script.cues.iter().enumerate() {
            let name = *resolved
                .entry(cue.name.as_str())
                .or_insert_with(|| cast.resolve(&cue.name));
            let count = totals.entry(name).or_default();
            if cue.span.end <= bounds.start || cue.span.start >= bounds.end {
                continue;
            }
            *count += 1;
            total += 1;
            edited += usize::from(cue.manual);
            if match filter {
                Filter::All => true,
                Filter::Unnamed => name == UNKNOWN,
                Filter::Edited => cue.manual,
                Filter::Person(n) => name == n,
            } {
                rows.push(i);
            }
        }
        for name in cast.roles.keys() {
            totals.entry(name).or_default();
        }
        let unknown = totals.remove(UNKNOWN).unwrap_or_default();
        let assigned = totals.remove(AUTHOR).unwrap_or_default();
        let mut sorted = totals.into_iter().collect::<Vec<_>>();
        sorted.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        let names = [(AUTHOR, assigned), (UNKNOWN, unknown)]
            .into_iter()
            .chain(sorted)
            .take(512)
            .map(|(name, n)| (name.to_owned(), n))
            .collect();
        Self {
            names,
            rows,
            unknown,
            edited,
            total,
        }
    }
}

#[derive(Default)]
pub struct Panel {
    pub open: bool,
    pub jump: Option<usize>,
    pub listen: Option<usize>,
    pub preview: Option<(String, String)>,
    pub error: String,
    initialized: bool,
    whole: bool,
    editing: bool,
    target: Option<Span>,
    person: String,
    new_name: String,
    other_names: String,
    words: String,
    filter: Filter,
    index: Option<std::sync::Arc<Index>>,
    scroll_to: bool,
}

impl Panel {
    fn person(&mut self, name: &str, cast: &Cast) {
        self.person = name.into();
        self.other_names.clear();
        self.words.clear();
        if let Some(role) = cast.roles.get(name) {
            self.other_names = role
                .aliases
                .iter()
                .take(32)
                .cloned()
                .collect::<Vec<_>>()
                .join(" | ");
            self.words = role
                .dictionary
                .iter()
                .take(64)
                .filter(|(k, v)| k.len() <= 100 && v.len() <= 160)
                .map(|(k, v)| format!("{k} = {v}"))
                .collect::<Vec<_>>()
                .join("\n");
        }
    }

    fn select(&mut self, span: Option<Span>, script: &Script, cast: &Cast) {
        let role = span
            .as_ref()
            .and_then(|s| script.get(s.start))
            .map_or(AUTHOR, |cue| cast.resolve(&cue.name));
        self.target = span;
        self.person(role, cast);
    }

    fn assign(
        &mut self,
        body: &str,
        script: &mut Script,
        cast: &mut Cast,
        name: Option<String>,
    ) -> bool {
        let Some(span) = self.target.clone() else {
            return false;
        };
        if let Err(e) = cast.assign(body, span, name) {
            self.error = e;
            return false;
        }
        script.refresh(body, cast);
        self.index = None;
        self.scroll_to = true;
        self.select(self.target.clone(), script, cast);
        true
    }

    fn add(&mut self, body: &str, script: &mut Script, cast: &mut Cast) -> bool {
        let name = self.new_name.trim().to_string();
        if !valid_name(&name)
            || cast.resolve(&name) != name
            || cast.roles.contains_key(&name)
            || cast.roles.len() >= 512
        {
            self.error =
                "Нужно свободное имя от 1 до 48 знаков. Можно добавить до 512 ролей".into();
            return false;
        }
        if self.target.is_some() && !self.assign(body, script, cast, Some(name.clone())) {
            return false;
        }
        cast.roles.entry(name.clone()).or_default();
        self.new_name.clear();
        self.person(&name, cast);
        self.index = None;
        true
    }

    fn example(&self, body: &str, script: &Script, cast: &Cast) -> String {
        if let Some(text) = self.target.as_ref().and_then(|s| body.get(s.clone())) {
            return brief(text, 160);
        }
        if let Some(cue) = script
            .cues
            .iter()
            .find(|c| cast.resolve(&c.name) == self.person)
        {
            return brief(&body[cue.span.clone()], 160);
        }
        "За окном уже светало. Пора было отправляться в путь.".into()
    }

    fn rows(
        &mut self,
        ui: &mut Ui,
        index: &Index,
        body: &str,
        cast: &Cast,
        script: &Script,
        compact: bool,
    ) {
        let mut filter_changed = false;
        ui.horizontal_wrapped(|ui| {
            filter_changed |= ui
                .selectable_value(
                    &mut self.filter,
                    Filter::All,
                    format!("Все · {}", index.total),
                )
                .changed();
            filter_changed |= ui
                .selectable_value(
                    &mut self.filter,
                    Filter::Unnamed,
                    format!("Без имени · {}", index.unknown),
                )
                .changed();
            filter_changed |= ui
                .selectable_value(
                    &mut self.filter,
                    Filter::Edited,
                    format!("Правки · {}", index.edited),
                )
                .changed();
            if let Filter::Person(n) = &self.filter {
                if ui.button(format!("{n}  ×")).clicked() {
                    self.filter = Filter::All;
                    filter_changed = true;
                }
            }
        });
        if filter_changed {
            self.index = None;
            self.scroll_to = true;
            ui.ctx().request_repaint();
            return;
        }
        if index.rows.is_empty() {
            ui.add_space(12.);
            ui.label(if index.total == 0 {
                "Реплик здесь пока нет. Выделите текст в книге и нажмите G, чтобы назначить говорящего."
            } else {
                "Здесь нет подходящих реплик. Выберите другой фильтр."
            });
            return;
        }
        let here = self.target.as_ref().map_or(0, |s| s.start);
        let mut row = index
            .rows
            .partition_point(|&i| script.cues[i].span.end <= here)
            .min(index.rows.len() - 1);
        if !ui.ctx().wants_keyboard_input() && !ui.ctx().memory(|m| m.any_popup_open()) {
            let arrow = ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, Key::ArrowUp) {
                    -1
                } else if i.consume_key(egui::Modifiers::NONE, Key::ArrowDown) {
                    1
                } else {
                    0
                }
            });
            if arrow != 0 {
                row = row.saturating_add_signed(arrow).min(index.rows.len() - 1);
                self.select(
                    Some(script.cues[index.rows[row]].span.clone()),
                    script,
                    cast,
                );
                self.scroll_to = true;
            }
        }
        ui.add_space(5.);
        let height = 50.;
        let mut area = egui::ScrollArea::vertical()
            .id_salt("cast-rows")
            .auto_shrink([false, false]);
        if std::mem::take(&mut self.scroll_to) {
            let offset = row as f32 * (height + ui.spacing().item_spacing.y)
                - (ui.available_height() - height).max(0.) * 0.4;
            area = area.vertical_scroll_offset(offset.max(0.));
        }
        area.show_rows(ui, height, index.rows.len(), |ui, visible| {
            for i in visible {
                let cue = &script.cues[index.rows[i]];
                let selected = self.target.as_ref().is_some_and(|s| s == &cue.span);
                let name = cast.resolve(&cue.name);
                let (rect, reply) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), height),
                    egui::Sense::click(),
                );
                let reply = reply.on_hover_cursor(egui::CursorIcon::PointingHand);
                let dark = ui.visuals().dark_mode;
                let ink = ui.visuals().text_color();
                let color = match cast.color(name) {
                    _ if name == AUTHOR => ink,
                    0..=2 => tint(cast.color(name), dark),
                    _ => ink,
                };
                let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                if selected || reply.hovered() || reply.has_focus() {
                    p.rect_filled(
                        rect,
                        5.,
                        if selected {
                            color.gamma_multiply(0.16)
                        } else {
                            ui.visuals().widgets.hovered.bg_fill
                        },
                    );
                }
                let point = rect.min + egui::vec2(10., 6.);
                let title = format!(
                    "{}   {}{}",
                    i + 1,
                    name,
                    if cue.manual {
                        "   ·   вручную"
                    } else {
                        ""
                    }
                );
                let text = brief(&body[cue.span.clone()], 160);
                for (line, y, size, fg) in [(&title, 0., 14., color), (&text, 19., 15., ink)] {
                    let mut job = egui::text::LayoutJob::simple_singleline(
                        line.clone(),
                        egui::FontId::proportional(size),
                        fg,
                    );
                    job.wrap =
                        egui::text::TextWrapping::truncate_at_width((rect.width() - 20.).max(1.));
                    let galley = ui.fonts(|fonts| fonts.layout_job(job));
                    p.galley(point + egui::vec2(0., y), galley, fg);
                }
                reply.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::SelectableLabel,
                        true,
                        selected,
                        &title,
                    )
                });
                if reply.clicked() {
                    self.select(Some(cue.span.clone()), script, cast);
                    self.editing = compact;
                }
                if reply.double_clicked() {
                    self.jump = Some(cue.span.start);
                    self.open = false;
                }
                reply.on_hover_text(text);
            }
        });
    }

    fn details(&mut self, ui: &mut Ui, cast: &mut Cast) -> bool {
        let mut changed = false;
        let name = &self.person;
        if !matches!(name.as_str(), AUTHOR | UNKNOWN) {
            ui.collapsing("Другие имена", |ui| {
                ui.label("Реплики этих персонажей будут читаться одним голосом.");
                ui.add(
                    egui::TextEdit::singleline(&mut self.other_names)
                        .desired_width(f32::INFINITY)
                        .char_limit(1700)
                        .hint_text("Анна | Аня | Аннушка"),
                );
                if ui.button("Применить имена").clicked() {
                    match aliases(&self.other_names, name, cast) {
                        Ok(list) => {
                            cast.roles.entry(name.clone()).or_default().aliases = list;
                            self.index = None;
                            changed = true;
                        }
                        Err(e) => self.error = e,
                    }
                }
            });
        }
        ui.collapsing("Словарь произношения", |ui| {
            ui.label("По одному слову на строку. Замены действуют только для этого голоса.");
            ui.add(
                egui::TextEdit::multiline(&mut self.words)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .char_limit(17000)
                    .hint_text("Омни = О́мни"),
            );
            if ui.button("Применить словарь").clicked() {
                match dictionary(&self.words) {
                    Ok(list) => {
                        cast.roles.entry(name.clone()).or_default().dictionary = list;
                        changed = true;
                    }
                    Err(e) => self.error = e,
                }
            }
        });
        changed
    }

    fn profile(&mut self, ui: &mut Ui, voices: &[String], cast: &mut Cast) -> bool {
        let name = &self.person;
        let mut fresh = Role::default();
        let role = cast.roles.get_mut(name).unwrap_or(&mut fresh);
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            let default = "Основной";
            ui.label("Голос");
            egui::ComboBox::from_id_salt("role-voice")
                .selected_text(if role.voice.is_empty() {
                    default.to_string()
                } else {
                    brief(&role.voice, 28)
                })
                .width((ui.available_width() - 90.).clamp(110., 290.))
                .show_ui(ui, |ui| {
                    changed |= ui
                        .selectable_value(&mut role.voice, String::new(), default)
                        .changed();
                    for voice in voices {
                        changed |= ui
                            .selectable_value(&mut role.voice, voice.clone(), voice)
                            .changed();
                    }
                });
            if ui
                .button("Проба")
                .on_hover_text("Прослушать выбранный голос")
                .clicked()
            {
                self.preview = Some((name.clone(), String::new()));
            }
        });
        if !role.voice.is_empty() && !voices.is_empty() && !voices.contains(&role.voice) {
            ui.weak("Сохранённый голос недоступен на этом устройстве.");
        }
        ui.spacing_mut().slider_width = (ui.available_width() - 184.).clamp(70., 180.);
        changed |= ui
            .add(
                egui::Slider::new(&mut role.rate, -100..=100)
                    .clamping(egui::SliderClamping::Edits)
                    .text("Темп, ± слов/мин"),
            )
            .changed();
        changed |= ui
            .add(
                egui::Slider::new(&mut role.pitch, -6..=6)
                    .clamping(egui::SliderClamping::Edits)
                    .text("Высота, полутоны"),
            )
            .changed();
        if name != AUTHOR {
            ui.horizontal_wrapped(|ui| {
                ui.label("В тексте");
                changed |= ui.selectable_value(&mut role.color, None, "Авто").changed();
                for (i, label) in ["Мята", "Синий", "Медь"].iter().enumerate() {
                    let text = RichText::new(*label).color(tint(i, ui.visuals().dark_mode));
                    changed |= ui
                        .selectable_value(&mut role.color, Some(i), text)
                        .changed();
                }
                changed |= ui
                    .selectable_value(&mut role.color, Some(3), RichText::new("Акцент").strong())
                    .changed();
                changed |= ui
                    .selectable_value(&mut role.color, Some(4), "Обычный")
                    .changed();
            });
        }
        if (!role.voice.is_empty() || role.rate != 0 || role.pitch != 0 || role.color.is_some())
            && ui
                .link("Сбросить голос и оформление")
                .on_hover_text("Сохранятся другие имена, словарь и правки реплик")
                .clicked()
        {
            role.voice.clear();
            role.rate = 0;
            role.pitch = 0;
            role.color = None;
            changed = true;
        }
        if changed {
            cast.roles.entry(name.clone()).or_insert(fresh);
        }
        changed
    }

    fn editor(
        &mut self,
        ui: &mut Ui,
        index: &Index,
        body: &str,
        cast: &mut Cast,
        script: &mut Script,
        voices: &[String],
    ) -> bool {
        let mut changed = false;
        let dark = ui.visuals().dark_mode;
        if let Some(span) = self.target.clone() {
            let from = span.start;
            let source = script.get(from).map_or(AUTHOR, |c| cast.resolve(&c.name));
            ui.horizontal_wrapped(|ui| {
                ui.label("Говорит");
                ui.label(name_label(source, cast, dark).size(17.));
                if ui.button("К отрывку").clicked() {
                    self.jump = Some(from);
                    self.open = false;
                }
                if ui.button("Слушать отсюда").clicked() {
                    self.listen = Some(from);
                    self.open = false;
                }
            });
            let text = brief(&body[span.clone()], 320);
            ui.label(RichText::new(text).size(16.));
            ui.add_space(6.);
            ui.separator();
        }
        let mut picked = self.person.clone();
        ui.horizontal_wrapped(|ui| {
            ui.label("Роль");
            egui::ComboBox::from_id_salt("role-name")
                .selected_text(name_label(&picked, cast, dark))
                .width((ui.available_width() - 115.).clamp(115., 270.))
                .show_ui(ui, |ui| {
                    for (n, count) in &index.names {
                        let label = if *count > 0 {
                            format!("{n}  ·  {count}")
                        } else {
                            n.clone()
                        };
                        ui.selectable_value(&mut picked, n.clone(), label);
                    }
                });
            if picked != self.person {
                self.person(&picked, cast);
            }
            if self.target.is_some()
                && ui
                    .button("Назначить")
                    .on_hover_text("Назначить роль этому фрагменту")
                    .clicked()
            {
                changed |= self.assign(body, script, cast, Some(self.person.clone()));
            }
        });
        ui.horizontal_wrapped(|ui| {
            if self.target.as_ref().is_some_and(|s| {
                cast.fixes
                    .range(..s.end)
                    .next_back()
                    .is_some_and(|(_, fix)| fix.end > s.start)
            }) && ui.small_button("Снять правку").clicked()
            {
                changed |= self.assign(body, script, cast, None);
            }
            if self.person != AUTHOR && ui.small_button("Реплики этой роли").clicked()
            {
                self.filter = Filter::Person(self.person.clone());
                self.index = None;
                self.editing = false;
                self.scroll_to = true;
            }
        });
        ui.horizontal_wrapped(|ui| {
            let label = if self.target.is_some() {
                "Создать и назначить"
            } else {
                "Создать"
            };
            let entry = ui.add(
                egui::TextEdit::singleline(&mut self.new_name)
                    .char_limit(48)
                    .hint_text("Новый персонаж")
                    .desired_width((ui.available_width() - 164.).clamp(100., 240.)),
            );
            if ui
                .add_enabled(!self.new_name.trim().is_empty(), egui::Button::new(label))
                .clicked()
                || (entry.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
            {
                changed |= self.add(body, script, cast);
            }
        });
        ui.add_space(6.);
        ui.separator();
        changed |= self.profile(ui, voices, cast);
        if self.preview.is_some() {
            self.preview = Some((self.person.clone(), self.example(body, script, cast)));
        }
        ui.add_space(6.);
        changed |= self.details(ui, cast);
        changed
    }

    fn header(
        &mut self,
        ui: &mut Ui,
        cast: &mut Cast,
        script: &Script,
        chapter: &Span,
        position: usize,
    ) -> bool {
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            if ui.button("‹ К книге").on_hover_text("Esc").clicked() {
                self.open = false;
            }
            let compact = ui.ctx().screen_rect().width() < 740.;
            if ui.ctx().screen_rect().width() >= 385. {
                ui.heading("Диалоги");
            }
            let previous = self.whole;
            ui.selectable_value(&mut self.whole, false, "Эта глава");
            ui.selectable_value(&mut self.whole, true, "Вся книга");
            if self.whole != previous {
                self.index = None;
                self.filter = Filter::All;
                self.scroll_to = true;
                if !self.whole
                    && self
                        .target
                        .as_ref()
                        .is_none_or(|s| !chapter.contains(&s.start))
                {
                    self.select(nearest(script, chapter, position), script, cast);
                }
            }
            if ui
                .button(if compact {
                    "Слушать"
                } else {
                    "Слушать с места чтения"
                })
                .on_hover_text("Слушать с текущей позиции в книге")
                .clicked()
            {
                self.listen = Some(position);
                self.open = false;
            }
        });
        ui.horizontal_wrapped(|ui| {
            let compact = ui.ctx().screen_rect().width() < 740.;
            changed |= ui
                .checkbox(
                    &mut cast.enabled,
                    if compact {
                        "По ролям"
                    } else {
                        "Озвучивать по ролям"
                    },
                )
                .on_hover_text("Использовать отдельные голоса для рассказчика и персонажей")
                .changed();
            let mut colors = !cast.muted_colors;
            if ui
                .checkbox(
                    &mut colors,
                    if compact {
                        "Подсветка"
                    } else {
                        "Подсвечивать реплики"
                    },
                )
                .changed()
            {
                cast.muted_colors = !colors;
                changed = true;
            }
            changed |= ui
                .add(
                    egui::DragValue::new(&mut cast.gap_ms)
                        .range(0..=1500)
                        .clamp_existing_to_range(false)
                        .speed(10.)
                        .prefix(if compact {
                            "Пауза  "
                        } else {
                            "При смене роли  "
                        })
                        .suffix(" мс"),
                )
                .on_hover_text("Пауза между голосами, от 0 до 1500 мс")
                .changed();
        });
        if script.limited {
            ui.weak("Показаны первые 100 000 реплик.");
        }
        if script.skipped > 0 {
            ui.weak(format!(
                "Текст изменился. Пропущено правок · {}",
                script.skipped
            ));
        }
        if !self.error.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(ui.visuals().error_fg_color, &self.error);
                if ui.small_button("Закрыть сообщение").clicked() {
                    self.error.clear();
                }
            });
        }
        ui.separator();
        changed
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ctx: &Context,
        body: &str,
        chapter: Span,
        selection: Option<Span>,
        cast: &mut Cast,
        script: &mut Script,
        voices: &[String],
        position: usize,
    ) -> bool {
        if !self.open {
            return false;
        }
        if !self.initialized {
            self.initialized = true;
            self.filter = Filter::All;
            self.index = None;
            self.scroll_to = true;
            self.editing = selection.is_some();
            self.new_name.clear();
            let target = selection
                .filter(|s| {
                    body.get(s.clone())
                        .is_some_and(|text| !text.trim().is_empty())
                })
                .or_else(|| nearest(script, &chapter, position));
            self.select(target, script, cast);
        }
        if !ctx.memory(|m| m.any_popup_open())
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            self.open = false;
        }
        let dark = ctx.style().visuals.dark_mode;
        let paper = if dark {
            Color32::from_rgb(27, 31, 34)
        } else {
            Color32::from_rgb(250, 247, 239)
        };
        let compact = ctx.screen_rect().width() < 740.;
        let mut changed = false;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(paper)
                    .inner_margin(if compact { 10 } else { 18 }),
            )
            .show(ctx, |ui| {
                let accent = tint(0, dark);
                ui.visuals_mut().selection.bg_fill =
                    accent.gamma_multiply(if dark { 0.25 } else { 0.16 });
                ui.visuals_mut().hyperlink_color = accent;
                ui.spacing_mut().item_spacing = if compact {
                    egui::vec2(6., 4.)
                } else {
                    egui::vec2(9., 8.)
                };
                ui.spacing_mut().interact_size.y = 25.;
                if !compact {
                    ui.style_mut()
                        .text_styles
                        .insert(egui::TextStyle::Button, egui::FontId::proportional(14.));
                }
                changed |= self.header(ui, cast, script, &chapter, position);
                let scope = if self.whole { 0..body.len() } else { chapter };
                let index = self
                    .index
                    .get_or_insert_with(|| {
                        std::sync::Arc::new(Index::build(script, cast, scope, &self.filter))
                    })
                    .clone();
                if compact {
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(&mut self.editing, false, "Реплики");
                        ui.selectable_value(&mut self.editing, true, "Роль и голос");
                    });
                    if self.editing {
                        egui::ScrollArea::vertical()
                            .id_salt("cast-person")
                            .show(ui, |ui| {
                                changed |= self.editor(ui, &index, body, cast, script, voices);
                            });
                    } else {
                        self.rows(ui, &index, body, cast, script, true);
                    }
                } else {
                    ui.columns(2, |cols| {
                        self.rows(&mut cols[0], &index, body, cast, script, false);
                        egui::ScrollArea::vertical().id_salt("cast-person").show(
                            &mut cols[1],
                            |ui| {
                                changed |= self.editor(ui, &index, body, cast, script, voices);
                            },
                        );
                    });
                }
            });
        if !self.open {
            self.initialized = false;
            self.index = None;
        }
        if changed || self.index.is_none() {
            ctx.request_repaint();
        }
        changed
    }
}

fn nearest(script: &Script, chapter: &Span, position: usize) -> Option<Span> {
    let first = script.at(chapter.start);
    let last = script
        .cues
        .partition_point(|cue| cue.span.start < chapter.end);
    if first >= last {
        return None;
    }
    Some(
        script.cues[script.at(position).clamp(first, last - 1)]
            .span
            .clone(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regional_lists_follow_the_same_offsets_as_playback() {
        let body = "Глава 1\n— Кто? — спросила Аня.\nГлава 2\n— Тут!\n— Сюда! — позвала Анна.";
        let second = body.find("Глава 2").unwrap();
        let chapter = second..body.len();
        let mut cast = Cast::default();
        cast.roles.insert(
            "Анна".into(),
            Role {
                aliases: vec!["Аня".into()],
                ..Default::default()
            },
        );
        let mut script = Script::parse(body, &cast);
        let all = Index::build(
            &script,
            &cast,
            0..body.len(),
            &Filter::Person("Анна".into()),
        );
        assert_eq!(all.rows, [0, 2]);
        assert_eq!(all.names[2], ("Анна".into(), 2));
        let index = Index::build(&script, &cast, chapter.clone(), &Filter::Unnamed);
        assert_eq!(index.rows, [1]);
        assert_eq!(index.total, 2);
        let mut panel = Panel::default();
        panel.select(nearest(&script, &chapter, second), &script, &cast);
        assert_eq!(panel.person, UNKNOWN);
        panel.new_name = "Женя".into();
        assert!(panel.add(body, &mut script, &mut cast));
        assert_eq!(panel.person, "Женя");
        assert_eq!(panel.example(body, &script, &cast), "— Тут!");
        let corrected = Index::build(&script, &cast, chapter.clone(), &Filter::Edited);
        assert_eq!(corrected.rows, [1]);
        assert!(panel.assign(body, &mut script, &mut cast, None));
        assert_eq!(panel.person, UNKNOWN);
        assert_eq!(
            nearest(&script, &chapter, body.len()),
            Some(script.cues[2].span.clone())
        );
        assert_eq!(
            nearest(&script, &(0..second), second),
            Some(script.cues[0].span.clone())
        );
        assert!(nearest(&script, &(0..1), 0).is_none());
    }

    #[test]
    fn profile_compatibility_and_safe_speech_replacements() {
        let mut cast = Cast::default();
        let role = Role {
            aliases: aliases("Аня | Аннушка | Аня", "Анна", &cast).unwrap(),
            dictionary: dictionary("омни = О́мни\nстр. = страница | стр = другая").unwrap(),
            ..Default::default()
        };
        assert_eq!(role.aliases.len(), 2);
        assert_eq!(
            pronounce("— «Омни», стр. 8.", &role),
            "— «О́мни», страница 8."
        );
        assert!(dictionary("книга = [[volm 1]]").is_err());
        assert!(dictionary("слишком много = слов").is_err());
        cast.roles.insert("Анна".into(), role);
        assert!(aliases("Аня", "Нина", &cast).is_err());
        assert!(aliases("Анна", "Нина", &cast).is_err());
        assert!(aliases(AUTHOR, "Анна", &cast).is_err());
        let damaged = Role {
            dictionary: vec![
                ("я".into(), "о".repeat(160)),
                ("он".into(), "а".repeat(161)),
            ],
            ..Default::default()
        };
        let body = "я ".repeat(10000);
        assert!(pronounce(&body, &damaged).len() <= body.len() + 8192);
        assert_eq!(pronounce("[он]", &damaged), " он ");
        assert_eq!(pronounce("он", &damaged), "он");
    }

    #[test]
    fn narrow_and_wide_panels_open_silently_and_close_after_conflicts() {
        let body = "📚\n— Домой, — сказал Олег. — Поздно.\n";
        let from = body.find("Домой").unwrap();
        let span = from..from + "Домой".len();
        for (width, dark) in [(390., false), (1050., true)] {
            let mut cast = Cast::default();
            let mut script = Script::parse(body, &cast);
            let mut panel = Panel {
                open: true,
                ..Default::default()
            };
            let ctx = egui::Context::default();
            ctx.set_visuals(if dark {
                egui::Visuals::dark()
            } else {
                egui::Visuals::light()
            });
            for close in [false, true] {
                let mut input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 630.),
                    )),
                    ..Default::default()
                };
                if close {
                    panel.error = "Текст изменился".into();
                    input.events.push(egui::Event::Key {
                        key: Key::Escape,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                let output = ctx.run(input, |ctx| {
                    assert!(!panel.show(
                        ctx,
                        body,
                        0..body.len(),
                        Some(span.clone()),
                        &mut cast,
                        &mut script,
                        &["Голос".into()],
                        from
                    ));
                });
                assert!(!output.shapes.is_empty());
                assert_eq!(panel.open, !close);
                assert!(panel.listen.is_none() && panel.preview.is_none() && panel.jump.is_none());
                assert!(cast.unused());
                assert_eq!(panel.person, "Олег");
                assert_eq!(panel.target, Some(span.clone()));
            }
        }
    }
}
