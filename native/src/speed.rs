//! Native speed reader. A monotonic deadline advances just one fixation:
//! dropping a frame must never skip unread text. All jumps (including a click
//! on a word below the focus point) stay in the document's UTF-8 byte space.
#[path = "narration.rs"]
mod narration;
use crate::dialogue::{Cast, Script};
pub(crate) use narration::Narration;
#[path = "speed_cursor.rs"]
mod cursor;
#[path = "speed_settings.rs"]
mod settings;
#[path = "speed_voice.rs"]
mod voice;

use super::pictures::Pictures;
use eframe::egui::{
    self, pos2, vec2, Color32, Context, FontFamily, FontId, Frame, Key, Rect, RichText, Sense, Ui,
};
use omni_book_core::Document;
use settings::{color, Focus, Font, Guide, Lower, Mode, Prefs, Progress};
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Interlude {
    Chapter(usize),
    Artwork(usize),
}

#[derive(Default)]
pub(super) struct Speed {
    visible: bool,
    roles: Option<(Arc<Script>, Cast)>,
    speaker: String,
    pub(super) edit_roles: bool,
    role_wait: Option<f64>,
    speech_rate: f32,
    panel: Option<usize>,
    config: Prefs,
    saved: Prefs,
    doc: Option<Arc<Document>>,
    pictures: Option<Pictures>,
    focus: Range<usize>,
    history: std::collections::VecDeque<usize>,
    started: Option<f64>,
    due: f64,
    pause_time: Option<f64>,
    held: Option<(Key, f64)>,
    interlude: Option<Interlude>,
    seen_chapter: Option<usize>,
    seen_picture: Option<usize>,
    complete: bool,
    immersive: bool,
    entered_fullscreen: bool,
    pending_tap: Option<f64>,
    voice: voice::Voice,
    status: Option<String>,
    total: usize,
}

impl Speed {
    pub(super) fn roles(&mut self, script: Arc<Script>, cast: &Cast) {
        self.roles = Some((script, cast.clone()));
    }
    pub(super) fn release_script(&mut self) {
        self.roles = None;
    }
    pub(super) fn active(&self) -> bool {
        self.visible
    }
    pub(super) fn start(&mut self, ctx: &Context, body: &str, position: usize) {
        let config = Prefs::restore(ctx);
        let at = cursor::anchor(body, position);
        *self = Self {
            visible: !body.trim().is_empty(),
            focus: cursor::chunk(body, at, &config),
            saved: config.clone(),
            config,
            total: body.len(),
            ..Self::default()
        };
        ctx.request_repaint();
    }
    pub(super) fn document(&mut self, doc: &Arc<Document>) {
        self.doc = Some(doc.clone());
        if !doc.images.is_empty() {
            self.pictures = Some(Pictures::new(doc));
        }
    }
    #[cfg(debug_assertions)]
    pub(super) fn preview_settings(&mut self) {
        self.panel = Some(3);
    }

    fn chapter(&self) -> (usize, Range<usize>, &str) {
        if let Some(doc) = self.doc.as_ref() {
            let index = doc
                .chapters
                .partition_point(|(_, at)| *at <= self.focus.start)
                .saturating_sub(1);
            if let Some((name, start)) = doc.chapters.get(index) {
                let limit = doc.chapters.get(index + 1).map_or(self.total, |(_, n)| *n);
                return (index, *start..limit, name);
            }
        }
        (0, 0..self.total, "Книга")
    }

    fn flush(&mut self, ctx: &Context) {
        if self.saved != self.config {
            self.saved = self.config.clone();
            if !self.config.save(ctx) && !cfg!(test) {
                self.status = Some("Не удалось сохранить настройки на диске".into());
            }
        }
    }
    fn pause(&mut self, now: f64) {
        self.pending_tap = None;
        if self.started.take().is_some() {
            self.pause_time = Some(now);
        }
        self.voice.stop();
        self.role_wait = None;
        self.speaker.clear();
        self.interlude = None;
    }

    fn seek(&mut self, body: &str, at: usize, now: f64) {
        self.pause(now);
        self.pause_time = None;
        self.complete = false;
        self.history.clear();
        self.focus = self.span(body, cursor::anchor(body, at));
        self.seen_picture = None;
    }
    fn toggle(&mut self, body: &str, now: f64) {
        self.pending_tap = None;
        if self.started.is_some() {
            if self.interlude.take().is_some() {
                self.schedule(body, now);
            } else {
                self.pause(now);
            }
            return;
        }
        if self.complete {
            self.seek(body, 0, now);
            self.seen_chapter = None;
        }
        if self.config.auto_rewind_after_pause
            && self
                .pause_time
                .take()
                .is_some_and(|t| now - t >= self.config.auto_rewind_threshold_seconds as f64)
        {
            self.seek(body, cursor::sentence_start(body, self.focus.start), now);
        }
        self.status = None;
        self.started = Some(now);
        self.schedule(body, now);
    }

    fn schedule(&mut self, body: &str, now: f64) {
        self.interlude = None;
        let (chapter, bounds, _) = self.chapter();
        if self.seen_chapter != Some(chapter) {
            self.seen_chapter = Some(chapter);
            if self.config.chapter_intro_ms > 0
                && self.focus.start == bounds.start
                && self
                    .doc
                    .as_ref()
                    .is_some_and(|d| chapter > 0 || d.first_is_heading)
            {
                self.interlude = Some(Interlude::Chapter(chapter));
                self.due = now + self.config.chapter_intro_ms as f64 / 1000.;
                return;
            }
        }
        if let Some(at) = self.doc.as_ref().and_then(|d| {
            d.images
                .iter()
                .take(30)
                .map(|i| i.0)
                .find(|at| self.focus.contains(at))
        }) {
            if self.seen_picture != Some(at) {
                self.seen_picture = Some(at);
                self.interlude = Some(Interlude::Artwork(at));
                self.due = now + self.config.image_pause_ms as f64 / 1000.;
                return;
            }
        }
        if self.voice.enabled {
            // Speak a sentence, not one process per word. Estimate the visual
            // cursor until the synthesizer reports the end of that sentence.
            let start = self.focus.start;
            if self.voice.end <= start {
                let limit = omni_book_core::byte_boundary(body, start.saturating_add(2048));
                let mut span = start..cursor::sentence_end(&body[..limit], start);
                let (prefs, spoken) = if let Some((script, cast)) =
                    self.roles.as_ref().filter(|(_, cast)| cast.enabled)
                {
                    let name = script.phrase(&mut span, cast);
                    if !self.speaker.is_empty() && self.speaker != name && cast.gap_ms > 0 {
                        self.role_wait = Some(now + f64::from(cast.gap_ms.min(1500)) / 1000.);
                        self.due = self.role_wait.unwrap_or(now);
                        self.speaker.clear();
                        return;
                    }
                    self.speaker = name.into();
                    narration::profile(&self.config, cast, name, &body[span.clone()])
                } else {
                    (self.config.clone(), body[span.clone()].to_owned())
                };
                self.speech_rate = prefs.narration_rate;
                if self.voice.start(&spoken, span.end, &prefs).is_err() {
                    self.voice_failed(now);
                    return;
                }
            }
            self.focus.end = self.focus.end.min(self.voice.end);
            let count = body[self.focus.clone()].split_whitespace().count().max(1);
            self.due = now + count as f64 / (3. * self.speech_rate.max(0.3) as f64);
        } else {
            let wpm = cursor::effective(&self.config, now - self.started.unwrap_or(now));
            self.due = now + cursor::delay(body, self.focus.clone(), &self.config, wpm);
        }
    }
    fn voice_failed(&mut self, now: f64) {
        self.pause(now);
        self.voice.enabled = false;
        self.status = Some("Голос недоступен. Выберите другой голос в настройках.".into());
    }

    fn span(&self, body: &str, at: usize) -> Range<usize> {
        if self.voice.enabled {
            cursor::word(body, at).unwrap_or(body.len()..body.len())
        } else {
            cursor::chunk(body, at, &self.config)
        }
    }

    fn next(&mut self, body: &str) -> bool {
        let next = self.span(body, self.focus.end);
        if next.is_empty() {
            return false;
        }
        if self.history.len() >= 1024 {
            self.history.pop_front();
        }
        self.history.push_back(self.focus.start);
        self.focus = next;
        true
    }
    fn tick(&mut self, ctx: &Context, body: &str, now: f64) {
        if self.started.is_none() {
            return;
        }
        if now >= self.due {
            if self.role_wait.take().is_some() {
                self.schedule(body, now);
                ctx.request_repaint();
                return;
            }
            if self.voice.enabled && self.interlude.is_none() && self.focus.end >= self.voice.end {
                match self.voice.busy() {
                    Ok(true) => {
                        ctx.request_repaint_after(Duration::from_millis(32));
                        return;
                    }
                    Err(_) => {
                        self.voice_failed(now);
                        return;
                    }
                    Ok(false) => {}
                }
            }
            if self.interlude.is_some() || self.next(body) {
                self.schedule(body, now);
            } else {
                self.pause(now);
                self.complete = true;
                self.pause_time = None;
            }
        }
        if self.started.is_some() {
            ctx.request_repaint_after(Duration::from_secs_f64((self.due - now).max(0.)));
        }
    }

    fn step(&mut self, body: &str, now: f64, forward: bool, sentence: bool) {
        self.pause(now);
        self.pause_time = None;
        self.complete = false;
        self.seen_picture = None;
        let at = self.focus.start;
        if sentence {
            let target = if forward {
                let end = cursor::sentence_end(body, at);
                cursor::token(body, end).map_or(at, |r| r.start)
            } else {
                let start = cursor::sentence_start(body, at);
                if start == at {
                    cursor::sentence_start(body, cursor::before(body, start))
                } else {
                    start
                }
            };
            self.seek(body, target, now);
        } else if forward {
            self.next(body);
        } else {
            let start = self
                .history
                .pop_back()
                .unwrap_or_else(|| cursor::before(body, at));
            self.focus = self.span(body, start);
        }
    }

    fn change_speed(&mut self, ctx: &Context, delta: i32) {
        self.config.wpm = self.config.wpm.saturating_add_signed(delta).clamp(60, 3000);
        self.flush(ctx);
    }

    fn settings(&mut self, body: &str, now: f64, ctx: &Context) {
        self.pause(now);
        self.held = None;
        if self.panel.take().is_some() {
            self.flush(ctx);
            self.focus = self.span(body, self.focus.start);
            self.history.clear();
        } else {
            self.panel = Some(0);
        }
    }
    fn panels(&mut self, ctx: &Context, fullscreen: bool) {
        self.immersive = !self.immersive;
        if self.immersive && fullscreen && !ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))
        {
            self.entered_fullscreen = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        } else if !self.immersive && self.entered_fullscreen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            self.entered_fullscreen = false;
        }
        ctx.request_repaint();
    }

    pub(super) fn return_from_roles(&mut self, ctx: &Context, body: &str, at: Option<usize>) {
        let now = ctx.input(|i| i.time);
        if at.is_some() {
            self.close(now, ctx);
        } else {
            self.seek(body, self.focus.start, now);
        }
    }

    fn close(&mut self, now: f64, ctx: &Context) {
        if self.entered_fullscreen {
            self.panels(ctx, false);
        }
        self.pause(now);
        self.flush(ctx);
        self.visible = false;
        self.doc = None;
        self.pictures = None;
        ctx.request_repaint();
    }

    fn keys(&mut self, ctx: &Context, body: &str, now: f64) {
        if !ctx.input(|i| i.focused) {
            self.pause(now);
            self.held = None;
            return;
        }
        let pressed = |key| ctx.input(|i| i.key_pressed(key));
        if pressed(Key::Escape) {
            if self.panel.is_some() {
                self.settings(body, now, ctx);
            } else {
                self.close(now, ctx);
            }
            return;
        }
        if ctx.wants_keyboard_input() {
            return;
        }
        if pressed(Key::Comma) {
            self.settings(body, now, ctx);
            return;
        }
        if self.panel.is_some() {
            return;
        }
        if pressed(Key::G) {
            self.pause(now);
            self.edit_roles = true;
            return;
        }
        if pressed(Key::H) {
            self.panels(ctx, false);
        }
        if pressed(Key::Space) || pressed(Key::Enter) {
            self.toggle(body, now);
        }
        let sentence = ctx.input(|i| i.modifiers.shift);
        if pressed(Key::ArrowLeft) || pressed(Key::ArrowRight) {
            self.step(body, now, pressed(Key::ArrowRight), sentence);
        } else if pressed(Key::Home) {
            self.seek(body, 0, now);
        } else if pressed(Key::End) {
            self.seek(body, body.len(), now);
        }
        if pressed(Key::ArrowUp) || pressed(Key::Plus) || pressed(Key::Equals) {
            self.change_speed(ctx, 10);
        }
        if pressed(Key::ArrowDown) || pressed(Key::Minus) {
            self.change_speed(ctx, -10);
        }
        if self.config.volume_keys_enabled {
            for key in [Key::PageUp, Key::PageDown] {
                if pressed(key) && self.held.is_none() {
                    self.held = Some((key, now));
                }
                if ctx.input(|i| i.key_released(key)) {
                    if let Some((held, when)) = self.held.take() {
                        if held == key {
                            if now - when >= 0.5 {
                                self.step(body, now, key == Key::PageDown, true);
                            } else {
                                self.toggle(body, now);
                            }
                        }
                    }
                }
            }
        }
    }

    fn controls(ui: &mut Ui) {
        let compact = ui.available_width() < 520.;
        let size = if compact { 13.5 } else { 15. };
        let style = ui.style_mut();
        for kind in [egui::TextStyle::Button, egui::TextStyle::Body] {
            style.text_styles.insert(kind, FontId::proportional(size));
        }
        style.spacing.interact_size.y = if compact { 24. } else { 30. };
        style.spacing.button_padding = if compact { vec2(4., 2.) } else { vec2(9., 4.) };
        style.visuals.override_text_color = Some(if style.visuals.dark_mode {
            Color32::from_gray(224)
        } else {
            Color32::from_gray(44)
        });
    }

    fn top(
        &mut self,
        ui: &mut Ui,
        body: &str,
        now: f64,
        timer: &mut super::sleep_timer::SleepTimer,
    ) {
        Self::controls(ui);
        let wide = ui.available_width() >= 620.;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().interact_size.y = 30.;
            if ui.button("‹ К тексту").on_hover_text("Esc").clicked() {
                self.close(now, ui.ctx());
            }
            if wide {
                ui.label(RichText::new("Скорочтение").strong());
                ui.separator();
            }
            if ui.button("Настройки").on_hover_text("Запятая").clicked() {
                self.settings(body, now, ui.ctx());
            }
            if ui
                .selectable_label(self.voice.enabled, "Голос")
                .on_hover_text("Включить чтение вслух при запуске")
                .clicked()
            {
                self.pause(now);
                self.voice.enabled = !self.voice.enabled;
                self.focus = self.span(body, self.focus.start);
                self.history.clear();
            }
            if ui
                .button("Диалоги")
                .on_hover_text("Реплики и голоса · G")
                .clicked()
            {
                self.pause(now);
                self.edit_roles = true;
            }
            timer.menu(ui);
            if ui
                .button(if wide {
                    "Скрыть панели"
                } else {
                    "Скрыть"
                })
                .on_hover_text("H · Двойной щелчок возвращает панели")
                .clicked()
            {
                self.panels(ui.ctx(), false);
            }
        });
    }

    fn progress(&mut self, ui: &mut Ui, body: &str, now: f64) {
        let (_, range, title) = self.chapter();
        let progress = if self.complete {
            1.
        } else {
            self.focus.start.saturating_sub(range.start) as f32 / range.len().max(1) as f32
        };
        let all = if self.complete {
            1.
        } else {
            self.focus.start as f32 / self.total.max(1) as f32
        };
        let mut go = None;
        let both = self.config.progress_mode == Progress::Both;
        let mut draw = |fraction: f32, label: &str, range: Range<usize>| {
            ui.horizontal(|ui| {
                if both {
                    ui.label(if label == "Вся книга" {
                        "Книга"
                    } else {
                        "Глава"
                    });
                }
                let (r, response) = ui.allocate_exact_size(
                    vec2((ui.available_width() - 72.).max(48.), 18.),
                    Sense::click_and_drag(),
                );
                let track = Rect::from_center_size(r.center(), vec2(r.width(), 4.));
                ui.painter()
                    .rect_filled(track, 2, ui.visuals().extreme_bg_color);
                let mut active = track;
                active.max.x = track.min.x + fraction * track.width();
                ui.painter()
                    .rect_filled(active, 2, ui.visuals().selection.stroke.color);
                if response.dragged() || response.clicked() {
                    if let Some(pos) = response.interact_pointer_pos() {
                        let ratio = ((pos.x - r.min.x) / r.width()).clamp(0., 1.);
                        go = Some(range.start + (range.len() as f32 * ratio) as usize);
                    }
                }
                response.on_hover_text(label);
                ui.label(format!("{:.1} %", fraction * 100.));
            });
        };
        if self.config.progress_mode != Progress::Book {
            draw(progress, title, range.clone());
        }
        if self.config.progress_mode != Progress::Chapter {
            draw(all, "Вся книга", 0..self.total);
        }
        let fragment = &body[self.focus.start..range.end.min(self.total).max(self.focus.start)];
        let sample = &fragment[..omni_book_core::byte_boundary(fragment, 4096)];
        let minutes = fragment.len() as f64 / sample.len().max(1) as f64
            * sample.split_whitespace().count() as f64
            / self.config.wpm as f64;
        let estimate = if self.complete {
            "Готово".into()
        } else if minutes < 1. {
            "Меньше минуты".into()
        } else {
            format!("Около {:.0} мин", minutes)
        };
        ui.add(egui::Label::new(RichText::new(format!("{title}  ·  {estimate}"))).truncate());
        if let Some(at) = go {
            self.seek(body, at, now);
        }
    }

    fn bottom(&mut self, ui: &mut Ui, body: &str, now: f64) {
        if let Some(message) = &self.status {
            ui.label(message);
        }
        Self::controls(ui);
        let width = ui.available_width();
        let compact = width < 610.;
        let tiny = width < 445.;
        let button = |label| {
            egui::Button::new(RichText::new(label).size(if tiny { 17. } else { 20. }))
                .min_size(vec2(if tiny { 25. } else { 38. }, 32.))
        };
        let play = if self.interlude.is_some() {
            "Дальше"
        } else if self.started.is_some() {
            "Пауза"
        } else if self.complete {
            "Сначала"
        } else {
            "Читать"
        };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().interact_size.y = 32.;
            if tiny {
                ui.spacing_mut().item_spacing.x = 3.;
            }
            if ui
                .add(button("‹‹"))
                .on_hover_text("Предыдущее предложение · Shift + ←")
                .clicked()
            {
                self.step(body, now, false, true);
            }
            if ui.add(button("‹")).on_hover_text("Назад · ←").clicked() {
                self.step(body, now, false, false);
            }
            if ui
                .add_sized(
                    [if tiny { 70. } else { 100. }, 32.],
                    egui::Button::new(RichText::new(play).color(Color32::WHITE)).fill(
                        if ui.visuals().dark_mode {
                            Color32::from_rgb(28, 108, 90)
                        } else {
                            Color32::from_rgb(21, 101, 83)
                        },
                    ),
                )
                .on_hover_text("Пробел")
                .clicked()
            {
                self.toggle(body, now);
            }
            if ui.add(button("›")).on_hover_text("Дальше · →").clicked() {
                self.step(body, now, true, false);
            }
            if ui
                .add(button("››"))
                .on_hover_text("Следующее предложение · Shift + →")
                .clicked()
            {
                self.step(body, now, true, true);
            }
            ui.separator();
            if self.voice.enabled {
                ui.label(format!("Речь ×{:.2}", self.config.narration_rate));
            } else {
                if ui.add(button("−")).on_hover_text("Медленнее · ↓").clicked() {
                    self.change_speed(ui.ctx(), -10);
                }
                if compact {
                    ui.label(format!("{} сл/мин", self.config.wpm));
                } else {
                    ui.spacing_mut().slider_width = (ui.available_width() - 176.).clamp(64., 320.);
                    let slider =
                        egui::Slider::new(&mut self.config.wpm, 60..=3000).suffix(" сл/мин");
                    let response = ui.add(slider);
                    if response.changed() && !response.dragged() || response.drag_stopped() {
                        self.flush(ui.ctx());
                    }
                }
                if ui.add(button("+")).on_hover_text("Быстрее · ↑").clicked() {
                    self.change_speed(ui.ctx(), 10);
                }
            }
        });
        if self.config.show_progress {
            self.progress(ui, body, now);
        }
    }

    fn editor(&mut self, ctx: &Context, body: &str, now: f64, dark: bool) {
        let mut tab = self.panel.unwrap_or(0);
        egui::TopBottomPanel::top("reading-speed-editor")
            .frame(
                Frame::new()
                    .inner_margin(12)
                    .fill(ctx.style().visuals.panel_fill),
            )
            .show(ctx, |ui| {
                Self::controls(ui);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("‹ Готово").clicked() {
                        self.settings(body, now, ctx);
                    }
                    for (i, label) in ["Темп", "Паузы", "Шрифт", "Фокус", "Экран", "Голос"]
                        .iter()
                        .enumerate()
                    {
                        ui.selectable_value(&mut tab, i, *label);
                    }
                    if ui
                        .button("Сбросить")
                        .on_hover_text("Стандартные параметры скорочтения")
                        .clicked()
                    {
                        self.config = Prefs::default();
                    }
                });
            });
        self.panel = self.panel.map(|_| tab);
        egui::CentralPanel::default().show(ctx, |ui| {
            Self::controls(ui);
            let width = ui.available_width();
            let height = ui.available_height();
            let side = width > 850.;
            let preview = if side {
                vec2(width * 0.43, height)
            } else {
                vec2(width, (height * 0.35).min(180.))
            };
            let (r, _) = ui.allocate_exact_size(preview, Sense::hover());
            let sample = "Вечерний свет маяка ложился на воду";
            let part = cursor::chunk(sample, 0, &self.config);
            render(ui, r, sample, part, &self.config, dark, true);
            let mut controls = ui.max_rect().shrink(8.);
            if side {
                controls.min.x = r.right() + 18.;
            } else {
                controls.min.y = r.bottom() + 12.;
            }
            ui.scope_builder(egui::UiBuilder::new().max_rect(controls), |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("settings", tab))
                    .show(ui, |ui| {
                        let names = if tab == 5 {
                            self.voice.voices(ctx)
                        } else {
                            &[]
                        };
                        self.config.editor(ui, tab, names);
                    });
            });
        });
        if self.saved != self.config {
            if !ctx.input(|i| i.pointer.any_down()) {
                self.flush(ctx);
            }
            ctx.request_repaint();
        }
    }

    pub(super) fn sleep(&mut self, ctx: &Context) {
        self.pause(ctx.input(|i| i.time));
        self.held = None;
        self.status = Some("Таймер сна · чтение приостановлено".into());
        ctx.request_repaint();
    }

    pub(super) fn show(
        &mut self,
        ctx: &Context,
        body: &str,
        position: &mut usize,
        dark: bool,
        timer: &mut super::sleep_timer::SleepTimer,
    ) {
        if !self.visible {
            return;
        }
        let now = ctx.input(|i| i.time);
        if let (Some(pics), Some(doc)) = (&mut self.pictures, &self.doc) {
            if pics.is_open() {
                self.pause_time = Some(now);
                self.started = None;
                self.interlude = None;
                self.voice.stop();
                pics.show(ctx, doc);
                return;
            }
        }
        if self.panel.is_none() {
            if let Some(message) = timer.shortcut(ctx) {
                self.status = Some(message);
            }
        }
        if !ctx.memory(|m| m.any_popup_open()) {
            self.keys(ctx, body, now);
        }
        if !self.visible {
            return;
        }
        if self.panel.is_some() {
            self.editor(ctx, body, now, dark);
            return;
        }
        self.tick(ctx, body, now);
        let frame = Frame::new()
            .inner_margin(egui::Margin::symmetric(14, 8))
            .fill(ctx.style().visuals.panel_fill);
        if !self.immersive {
            egui::TopBottomPanel::top("speed-top")
                .frame(frame)
                .show(ctx, |ui| self.top(ui, body, now, timer));
            egui::TopBottomPanel::bottom("speed-bottom")
                .frame(frame)
                .show(ctx, |ui| self.bottom(ui, body, now));
        }
        egui::CentralPanel::default()
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                let r = ui.max_rect();
                let palette = Palette::new(&self.config, dark);
                ui.painter().rect_filled(r, 0, palette.base);
                let response = ui.interact(r, ui.id().with("stage"), Sense::click());
                if response.clicked() && self.interlude.is_some() {
                    self.toggle(body, now);
                } else if response.double_clicked() {
                    self.pending_tap = None;
                    self.panels(ctx, true);
                } else if response.clicked() && self.config.tap_to_toggle {
                    // A double click changes the view without starting speech.
                    self.pending_tap =
                        Some(now + ctx.options(|o| o.input_options.max_double_click_delay));
                }
                if let Some(deadline) = self.pending_tap {
                    if deadline <= now {
                        self.toggle(body, now);
                        ctx.request_repaint();
                    } else {
                        ctx.request_repaint_after(Duration::from_secs_f64(deadline - now));
                    }
                }
                match self.interlude {
                    Some(Interlude::Artwork(at)) => {
                        if let (Some(images), Some(doc)) = (&mut self.pictures, &self.doc) {
                            images.paint(ui, doc, at, r.shrink(16.), palette.focus);
                        }
                    }
                    Some(Interlude::Chapter(i)) => {
                        if let Some((name, _)) = self.doc.as_ref().and_then(|d| d.chapters.get(i)) {
                            let g = ui.painter().layout(
                                name.clone(),
                                FontId::proportional(27.),
                                palette.ink,
                                (r.width() - 50.).max(30.),
                            );
                            let pos = r.center() - g.size() * 0.5;
                            ui.painter().galley(pos, g, palette.ink);
                        }
                    }
                    None => {
                        let mut area = r;
                        let preview = self.started.is_none()
                            && self.config.show_pause_preview
                            && r.height() >= 200.;
                        if preview {
                            area.max.y -= (r.height() * 0.24).clamp(82., 132.);
                        }
                        let mut p = self.config.clone();
                        if self.voice.enabled {
                            p.mode = Mode::Rsvp;
                        }
                        if !preview && self.started.is_none() && p.pause_context_enabled {
                            p.lower_segment_mode = Lower::Context;
                        }
                        render(ui, area, body, self.focus.clone(), &p, dark, false);
                        if let Some((script, cast)) =
                            self.roles.as_ref().filter(|(_, cast)| !cast.muted_colors)
                        {
                            if let Some(cue) = script.get(self.focus.start) {
                                let name = cast.resolve(&cue.name);
                                let slot = cast.color(name);
                                if slot != 4
                                    && name != crate::dialogue::AUTHOR
                                    && area.height() >= 120.
                                {
                                    let color = if slot == 3 {
                                        palette.focus
                                    } else {
                                        crate::roles::tint(slot, dark)
                                    };
                                    let label = ui.painter().layout_no_wrap(
                                        name.chars().take(32).collect(),
                                        FontId::proportional(16.),
                                        color,
                                    );
                                    let y = area.top() + 8.;
                                    ui.painter_at(area).galley(
                                        pos2(area.center().x - label.size().x / 2., y),
                                        label,
                                        color,
                                    );
                                    // Keep the fixation point still at speaker changes.
                                }
                            }
                        }
                        if preview {
                            let strip =
                                Rect::from_min_max(pos2(r.left(), area.bottom()), r.right_bottom());
                            if let Some(at) = pause_strip(ui, body, &self.focus, strip, &palette) {
                                self.seek(body, at, now);
                            }
                        }
                    }
                }
                if self.immersive {
                    let restore =
                        Rect::from_min_size(r.left_top() + vec2(12., 10.), vec2(106., 28.));
                    if ui.rect_contains_pointer(restore)
                        && ui.put(restore, egui::Button::new("Панели · H")).clicked()
                    {
                        self.panels(ctx, false);
                    }
                }
            });
        if self.started.is_some() {
            ctx.request_repaint_after(Duration::from_secs_f64((self.due - now).max(0.016)));
        }
        *position = self.focus.start;
    }
}

#[derive(Clone, Copy)]
struct Palette {
    base: Color32,
    ink: Color32,
    focus: Color32,
    guide: Color32,
}
impl Palette {
    fn new(p: &Prefs, dark: bool) -> Self {
        if p.use_reader_theme {
            let (base, ink, focus) = if dark {
                (
                    Color32::from_rgb(27, 31, 34),
                    Color32::from_rgb(230, 228, 215),
                    Color32::from_rgb(138, 208, 182),
                )
            } else {
                (
                    Color32::from_rgb(250, 247, 239),
                    Color32::from_rgb(45, 45, 38),
                    Color32::from_rgb(31, 108, 90),
                )
            };
            return Self {
                base,
                ink,
                focus,
                guide: ink.gamma_multiply(0.42),
            };
        }
        Self {
            base: color(&p.background_color_argb, Color32::BLACK),
            ink: color(&p.text_color_argb, Color32::WHITE),
            focus: color(&p.focus_color_argb, Color32::LIGHT_RED),
            guide: color(&p.guide_color_argb, Color32::WHITE).gamma_multiply(0.4),
        }
    }
}

fn display_family(value: Font) -> FontFamily {
    match value {
        Font::System => FontFamily::Name("System".into()),
        Font::Sans => FontFamily::Proportional,
        Font::Serif => super::serif(),
        Font::Mono => FontFamily::Monospace,
        Font::JetbrainsNerd => FontFamily::Name("JetBrains".into()),
    }
}

fn phrase(
    words: &[&str],
    p: &Prefs,
    palette: Palette,
    size: f32,
    width: f32,
) -> (egui::text::LayoutJob, usize) {
    let (main, pivot) = cursor::pivot(words);
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = width;
    let format = |color| egui::TextFormat {
        font_id: FontId::new(size, display_family(p.font_mode)),
        color,
        line_height: Some(size * p.line_height_multiplier),
        extra_letter_spacing: p.letter_spacing_sp,
        valign: egui::Align::Center,
        ..Default::default()
    };
    let mut index = 0;
    for (i, s) in words.iter().enumerate() {
        if i > 0 {
            job.append(" ", 0., format(palette.ink));
        }
        if i == main {
            index = job.text.chars().count() + pivot;
            if p.focus_style == Focus::Word {
                job.append(s, 0., format(palette.focus));
            } else {
                let mut it = s.char_indices().skip(pivot);
                let a = it.next().map_or(0, |(n, _)| n);
                let b = it.next().map_or(s.len(), |(n, _)| n);
                job.append(&s[..a], 0., format(palette.ink));
                job.append(&s[a..b], 0., format(palette.focus));
                job.append(&s[b..], 0., format(palette.ink));
            }
        } else {
            let ink = if p.mode == Mode::Focus {
                palette.ink.gamma_multiply(p.context_opacity)
            } else {
                palette.ink
            };
            job.append(s, 0., format(ink));
        }
    }
    (job, index)
}

fn guides(
    painter: &egui::Painter,
    r: Rect,
    center: egui::Pos2,
    focus_line: f32,
    p: &Prefs,
    palette: Palette,
) {
    if p.focus_band_enabled {
        let band =
            Rect::from_center_size(pos2(r.center().x, center.y), vec2(r.width(), focus_line));
        painter.rect_filled(band, 4, palette.focus.gamma_multiply(p.focus_band_alpha));
    }
    if !p.show_guide {
        return;
    }
    let stroke = (p.guide_width_dp, palette.guide);
    let h = (r.height() * p.guide_height_fraction * 0.5).max(focus_line * 0.5 + 8.);
    let x = center.x;
    for direction in [-1., 1.] {
        let a = center.y + direction * focus_line * 0.5;
        let b = center.y + direction * h;
        let line = |x1, y1, x2, y2| {
            painter.line_segment([pos2(x1, y1), pos2(x2, y2)], stroke);
        };
        match p.guide_style {
            Guide::Line => line(x, center.y, x, b),
            Guide::Ticks => line(x, a, x, b),
            Guide::Brackets => {
                for edge in [-1., 1.] {
                    line(x + edge * 15., a, x + edge * 15., b);
                    line(x + edge * 15., b, x + edge * 6., b);
                }
            }
        }
        if p.show_focus_ticks {
            line(x - 8., a, x + 8., a);
        }
    }
}

fn render(ui: &Ui, r: Rect, body: &str, part: Range<usize>, p: &Prefs, dark: bool, preview: bool) {
    if !r.is_positive() {
        return;
    }
    let palette = Palette::new(p, dark);
    let painter = ui.painter_at(r);
    painter.rect_filled(r, if preview { 8 } else { 0 }, palette.base);
    let words: Vec<_> = body[part.clone()].split_whitespace().collect();
    if words.is_empty() {
        return;
    }
    let scale = if preview {
        (r.width() / 640.).clamp(0.44, 0.82)
    } else {
        1.
    };
    let width = (r.width() * p.text_width_fraction).max(1.);
    let mut size = p.font_size_sp
        * scale
        * match p.mode {
            Mode::Rsvp => 1.,
            Mode::Phrase => 0.9,
            Mode::Focus => 0.86,
        };
    let limit = p.max_lines as usize;
    let min_size = if p.fixed_font_size || !p.auto_fit_text {
        size
    } else {
        (p.min_font_size_sp * scale).min(size)
    };
    let (galley, pivot) = loop {
        let (job, index) = phrase(
            &words,
            p,
            palette,
            size,
            if limit > 1 { width } else { f32::INFINITY },
        );
        let text = ui.ctx().fonts(|f| f.layout_job(job));
        let fits =
            text.rows.len() <= limit && text.size().x <= width && text.size().y <= r.height() * 0.8;
        if fits || size <= min_size {
            break (text, index);
        }
        size = (size * 0.88).max(min_size);
    };
    let middle = galley
        .rows
        .iter()
        .flat_map(|row| row.glyphs.iter())
        .nth(pivot)
        .map_or_else(
            || galley.rect.center(),
            |glyph| glyph.logical_rect().center(),
        );
    let aim = pos2(
        r.left() + r.width() * p.horizontal_focus_fraction,
        r.top() + r.height() * p.vertical_position,
    );
    let mut start = aim - middle.to_vec2();
    let bounds = Rect::from_center_size(r.center(), vec2(width, r.height()));
    if galley.size().x <= width {
        start.x = start.x.clamp(
            bounds.left(),
            (bounds.right() - galley.size().x).max(bounds.left()),
        );
    }
    if galley.size().y <= r.height() {
        start.y = start
            .y
            .clamp(r.top(), (r.bottom() - galley.size().y).max(r.top()));
    }
    let actual = start + middle.to_vec2();
    guides(
        &painter,
        bounds,
        actual,
        size * p.line_height_multiplier + 6.,
        p,
        palette,
    );
    let ink = palette.ink;
    let weight = p.font_weight as f32;
    // Egui does not interpolate font axes. Accumulate a sub-pixel coverage
    // stroke to retain the selected font family and exact measured anchor.
    if weight > 400. {
        let extra = (weight - 400.) / 500. * (size / 32.).min(2.);
        painter.galley(start + vec2(extra, 0.), galley.clone(), ink);
    }
    painter.galley(start, galley.clone(), ink);
    if p.reedy_flow_enabled && p.mode == Mode::Rsvp && p.peripheral_words > 0 {
        let mut x = start.x + galley.size().x + size * 0.42;
        for word in body[part.end..]
            .split_whitespace()
            .take(p.peripheral_words as usize)
        {
            if word.len() > 512 || x >= bounds.right() {
                break;
            }
            let peripheral = painter.layout_no_wrap(
                word.to_owned(),
                FontId::new(size, display_family(p.font_mode)),
                ink.gamma_multiply(p.context_opacity),
            );
            if x + peripheral.size().x > bounds.right() {
                break;
            }
            let pos = pos2(x, actual.y - peripheral.size().y * 0.5);
            x += peripheral.size().x + size * 0.29;
            painter.galley(pos, peripheral, ink);
        }
    }
    if p.lower_segment_mode != Lower::Off {
        let context = if p.lower_segment_mode == Lower::Context {
            let a = omni_book_core::byte_boundary(body, part.start.saturating_sub(180));
            let b = omni_book_core::byte_boundary(body, part.end.saturating_add(180));
            let left = body[a..part.start]
                .split_whitespace()
                .rev()
                .take(6)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join(" ");
            let right = body[part.end..b]
                .split_whitespace()
                .take(6)
                .collect::<Vec<_>>()
                .join(" ");
            format!("{} {} {}", left, words.join(" "), right)
        } else {
            words.join(" ")
        };
        let font = FontId::proportional((size * 0.31).clamp(13., 20.));
        let g = painter.layout(context, font, ink.gamma_multiply(0.72), width * 0.92);
        let y = (start.y + galley.size().y + 22. * scale)
            .max(actual.y + r.height() * p.guide_height_fraction * 0.5 + 8.);
        let y = y.min(r.bottom() - g.size().y - 4.);
        if y >= start.y + galley.size().y + 4. {
            painter.galley(pos2(r.center().x - g.size().x * 0.5, y), g, ink);
        }
    }
}

fn pause_strip(
    ui: &mut Ui,
    body: &str,
    part: &Range<usize>,
    r: Rect,
    palette: &Palette,
) -> Option<usize> {
    let painter = ui.painter_at(r);
    painter.rect_filled(r, 0, palette.ink.gamma_multiply(0.05));
    let width = (r.width() - 36.).clamp(48., 820.);
    let radius = (width * r.height() / 290.).clamp(42., 380.) as usize;
    let start = cursor::anchor(body, part.start.saturating_sub(radius));
    let end = omni_book_core::byte_boundary(body, part.end.saturating_add(radius));
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = width;
    for (slice, ink) in [
        (&body[start..part.start], palette.ink.gamma_multiply(0.68)),
        (&body[part.clone()], palette.focus),
        (&body[part.end..end], palette.ink.gamma_multiply(0.68)),
    ] {
        job.append(
            slice,
            0.,
            egui::TextFormat {
                font_id: FontId::proportional(16.),
                color: ink,
                line_height: Some(22.),
                ..Default::default()
            },
        );
    }
    let galley = ui.ctx().fonts(|f| f.layout_job(job));
    // Show a whole number of rows around the fixation. The uncut
    // galley keeps pointer hit tests in original text coordinates.
    let center = body[start..part.start].chars().count();
    let row = galley
        .from_ccursor(egui::text::CCursor::new(center))
        .rcursor
        .row;
    let capacity = ((r.height() - 14.) / 22.).floor().max(1.) as usize;
    let count = capacity.min(galley.rows.len());
    if count == 0 {
        return None;
    }
    let first = row.saturating_sub(count / 2).min(galley.rows.len() - count);
    let from = galley.rows[first].rect.top();
    let to = galley.rows[first + count - 1].rect.bottom();
    let clip = Rect::from_center_size(r.center(), vec2(width, to - from));
    let origin = pos2(clip.left(), clip.top() - from);
    ui.painter_at(clip)
        .galley(origin, galley.clone(), palette.ink);
    let response = ui
        .interact(
            galley.rect.translate(origin.to_vec2()).intersect(clip),
            ui.id().with("choose-word"),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if !response.clicked() {
        return None;
    }
    let at = response.interact_pointer_pos()?;
    let cursor = galley.cursor_from_pos(at - origin);
    galley
        .text()
        .char_indices()
        .nth(cursor.ccursor.index)
        .map(|(i, _)| start + i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, RawInput};

    fn frame(
        speed: &mut Speed,
        ctx: &Context,
        body: &str,
        pos: &mut usize,
        width: f32,
        key: Option<Key>,
    ) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 490.))),
            events: key
                .into_iter()
                .map(|key| Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                })
                .collect(),
            focused: true,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            speed.show(ctx, body, pos, false, &mut Default::default())
        });
    }
    #[test]
    fn sleep_stops_pending_start_and_keeps_the_current_word() {
        let ctx = Context::default();
        let mut speed = Speed::default();
        speed.start(&ctx, "Тихий вечер", 0);
        speed.started = Some(0.);
        speed.pending_tap = Some(0.1);
        let focus = speed.focus.clone();
        let _ = ctx.run(Default::default(), |ctx| speed.sleep(ctx));
        assert!(speed.started.is_none() && speed.pending_tap.is_none());
        assert_eq!(speed.focus, focus);
        assert!(speed.active());
    }

    #[test]
    fn heading_markers_share_a_fixation_without_consuming_the_next_line() {
        let body = "# Утро\n  ### Ночь\n#\nТекст # номер";
        assert_eq!(&body[cursor::word(body, 0).unwrap()], "# Утро");
        let offset = body.find("###").unwrap();
        assert_eq!(&body[cursor::word(body, offset).unwrap()], "### Ночь");
        for offset in [body.find("#\n").unwrap(), body.rfind('#').unwrap()] {
            assert_eq!(&body[cursor::word(body, offset).unwrap()], "#");
        }
        assert_eq!(cursor::pivot(&["#", "Утро"]).0, 1);
    }

    #[test]
    fn dialogue_dash_never_occupies_its_own_fixation() {
        let s = "— Добрый вечер!\n—\nУтро";
        let p = Prefs {
            mode: Mode::Rsvp,
            ..Default::default()
        };
        assert_eq!(&s[cursor::chunk(s, 0, &p)], "— Добрый");
        assert_eq!(cursor::pivot(&["—", "Добрый"]).0, 1);
        assert_eq!(&s[cursor::word(s, s.rfind('—').unwrap()).unwrap()], "—");
    }

    #[test]
    fn panel_escapes_first_then_the_session_returns_to_a_valid_offset() {
        let ctx = Context::default();
        let body = "Цитата 🙂 и заметка. Снова текст.";
        let mut pos = body.find('🙂').unwrap() + 2;
        let mut speed = Speed::default();
        speed.start(&ctx, body, pos);
        frame(&mut speed, &ctx, body, &mut pos, 900., None);
        assert!(body[pos..].starts_with('🙂'));
        frame(
            &mut speed,
            &ctx,
            body,
            &mut pos,
            490.,
            Some(Key::ArrowRight),
        );
        assert!(body[pos..].starts_with("и "));
        for tab in 0..6 {
            speed.panel = Some(tab);
            frame(&mut speed, &ctx, body, &mut pos, 450., None);
            frame(&mut speed, &ctx, body, &mut pos, 1100., None);
        }
        frame(&mut speed, &ctx, body, &mut pos, 600., Some(Key::Escape));
        assert!(speed.panel.is_none() && speed.active());
        frame(&mut speed, &ctx, body, &mut pos, 600., Some(Key::Escape));
        assert!(!speed.active());
        assert_eq!(pos, body.find("и ").unwrap());
    }

    #[test]
    fn a_long_pause_rewinds_once_unless_the_reader_has_moved() {
        let ctx = Context::default();
        let s = "Первая. Второе очень длинное предложение. Следующее.";
        let mut speed = Speed::default();
        speed.start(&ctx, s, s.find("длинное").unwrap());
        speed.toggle(s, 1.);
        speed.pause(3.);
        speed.toggle(s, 18.);
        assert_eq!(&s[speed.focus.clone()], "Второе");
        speed.pause(19.);
        speed.seek(s, s.find("предложение").unwrap(), 22.);
        speed.toggle(s, 100.);
        assert_eq!(&s[speed.focus.clone()], "предложение.");
        speed.tick(&ctx, s, 1000.);
        assert_eq!(&s[speed.focus.clone()], "Следующее.");
        speed.tick(&ctx, s, 1001.);
        assert!(speed.complete && speed.started.is_none());
        speed.step(s, 1002., false, false);
        assert_eq!(&s[speed.focus.clone()], "предложение.");
    }

    #[test]
    fn chapter_card_then_image_then_word_without_advancing_twice() {
        let ctx = Context::default();
        let doc = Arc::new(Document {
            body: "Глава первая\nКнига.".into(),
            first_is_heading: true,
            chapters: vec![("Глава первая".into(), 0)],
            images: vec![(0, ".".into(), "Карта".into())],
            ..Document::default()
        });
        let s = &doc.body;
        let mut speed = Speed::default();
        speed.start(&ctx, s, 0);
        speed.document(&doc);
        speed.toggle(s, 1.);
        assert_eq!(speed.interlude, Some(Interlude::Chapter(0)));
        speed.tick(&ctx, s, 3.);
        assert_eq!(speed.interlude, Some(Interlude::Artwork(0)));
        speed.tick(&ctx, s, 6.);
        assert_eq!(speed.interlude, None);
        assert_eq!(speed.focus.start, 0);
        speed.tick(&ctx, s, 7.);
        assert_eq!(&s[speed.focus], "первая");
    }
}
