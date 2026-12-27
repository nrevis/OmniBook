//! The script is computed by the same worker as the document. Layout only
//! looks at the cues intersecting the visible blocks.
use super::{speed, LineGroup, Reader};
use crate::{
    dialogue::{Cast, Script},
    roles,
};
use eframe::egui::{self, Color32, Context, Frame};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Dialogues {
    script: Arc<Script>,
    cast: Cast,
    dirty: bool,
    panel: roles::Panel,
    speech: speed::Narration,
    location: usize,
    pub(super) cursor: Option<usize>,
    visible: std::ops::Range<usize>,
}
impl Dialogues {
    #[cfg(debug_assertions)]
    pub(super) fn first_cue(&self) -> Option<usize> {
        self.script.cues.first().map(|c| c.span.start)
    }
    pub(super) fn speed(&mut self, reader: &mut speed::Speed) {
        self.stop();
        reader.roles(self.script.clone(), &self.cast);
    }
    pub(super) fn open(&self) -> bool {
        self.panel.open
    }
    pub(super) fn playing(&self) -> bool {
        self.speech.playing
    }
    pub(super) fn active(&self) -> bool {
        self.playing() || !self.speech.range.is_empty()
    }
    pub(super) fn pause(&mut self) {
        self.speech.pause();
    }
    pub(super) fn stop(&mut self) {
        self.speech.stop();
    }
    pub(super) fn paint(
        &self,
        g: &LineGroup,
        painter: &egui::Painter,
        dark: bool,
        response: &egui::Response,
        accent: Color32,
    ) {
        let range = g.block.range();
        if self.active() {
            g.highlight(painter, &self.speech.range, accent.gamma_multiply(0.26));
        }
        if self.cast.muted_colors {
            return;
        }
        let hit = response
            .hover_pos()
            .filter(|p| {
                g.clip.contains(*p) && p.y >= g.origin.y && p.y < g.origin.y + g.galley.size().y
            })
            .map(|p| g.byte(p));
        for cue in self.script.cues[self.script.at(range.start)..]
            .iter()
            .take_while(|c| c.span.start < range.end)
        {
            let name = self.cast.resolve(&cue.name);
            if name == crate::dialogue::AUTHOR {
                continue;
            }
            let slot = self.cast.color(name);
            let tint = match slot {
                4 => continue,
                3 => accent,
                n => roles::tint(n, dark),
            };
            let hover = hit.is_some_and(|at| cue.span.contains(&at));
            g.highlight(
                painter,
                &cue.span,
                tint.gamma_multiply(if hover || slot == 3 {
                    0.24
                } else if dark {
                    0.15
                } else {
                    0.11
                }),
            );
            if hover {
                response
                    .clone()
                    .on_hover_text(format!("{name} · Правая кнопка для настройки"));
            }
        }
    }
}

impl Reader {
    pub(crate) fn set_script(&mut self, script: Script, cast: Cast, open: bool) {
        self.dialogues.script = Arc::new(script);
        self.dialogues.cast = cast;
        if open {
            self.open_dialogues(None);
        }
    }
    pub(crate) fn edited_cast(&mut self) -> Option<(&Cast, &str, usize)> {
        std::mem::take(&mut self.dialogues.dirty).then_some((
            &self.dialogues.cast,
            &self.doc.body,
            self.position,
        ))
    }
    pub(crate) fn reset_cast(&mut self, cast: Cast, message: String) {
        let open = self.dialogues.open();
        self.dialogues = Dialogues::default();
        self.set_script(Script::parse(&self.doc.body, &cast), cast, open);
        self.dialogues.panel.error = message.clone();
        self.notice(message);
    }
    pub(crate) fn take_back(&mut self) -> bool {
        std::mem::take(&mut self.to_shelf)
    }
    pub(super) fn open_dialogues(&mut self, cursor: Option<usize>) {
        self.dialogues.stop();
        self.dialogues.location = if self.selection.is_empty() {
            cursor.unwrap_or(self.position)
        } else {
            self.selection.start
        };
        self.dialogues.panel.open = true;
    }
    pub(super) fn dialogue_panel(&mut self, ctx: &Context) {
        let d = &mut self.dialogues;
        let chapters = &self.doc.chapters;
        let i = chapters.partition_point(|(_, at)| *at <= d.location);
        let start = if i == 0 { 0 } else { chapters[i - 1].1 };
        let end = chapters.get(i).map_or(self.doc.body.len(), |c| c.1);
        let selection = (!self.selection.is_empty()).then(|| self.selection.clone());
        // Speed reading relinquishes its Arc before this panel can be opened.
        let Some(script) = Arc::get_mut(&mut d.script) else {
            self.speed.release_script();
            ctx.request_repaint();
            return;
        };
        let voices = d.speech.choices(ctx);
        d.dirty |= d.panel.show(
            ctx,
            &self.doc.body,
            start..end,
            selection,
            &mut d.cast,
            script,
            voices,
            d.location,
        );
        if let Some((name, text)) = d.panel.preview.take() {
            if let Err(e) = d.speech.preview(ctx, &d.cast, &name, &text) {
                d.panel.error = e.to_string();
            }
        }
        if let Err(e) = d.speech.preview_tick(ctx) {
            d.stop();
            d.panel.error = e.to_string();
        }
        if d.open() {
            return;
        }
        d.stop();
        let listen = d.panel.listen.take();
        let dest = listen.or(d.panel.jump.take());
        if self.speed.active() {
            self.speed.return_from_roles(ctx, &self.doc.body, dest);
            if self.speed.active() {
                d.speed(&mut self.speed);
            }
        }
        if let Some(at) = dest {
            self.back = Some(self.position);
            self.selection = 0..0;
            self.go(at);
            if listen.is_some() {
                self.dialogues.speech.start(ctx, &self.doc.body, at);
            }
        }
        ctx.request_repaint();
    }

    pub(super) fn listen(&mut self, ctx: &Context) {
        let d = &mut self.dialogues;
        if d.playing() {
            d.pause();
            return;
        }
        let at = if !self.selection.is_empty() {
            self.selection.start
        } else if d.active() {
            d.speech.range.start
        } else {
            self.position
        };
        self.selection = 0..0;
        d.speech.start(ctx, &self.doc.body, at);
    }

    pub(super) fn listen_bar(&mut self, ctx: &Context, frame: Frame) {
        let d = &mut self.dialogues;
        if !d.active() {
            return;
        }
        let mut jump = None;
        match d.speech.tick(ctx, &self.doc.body, &d.script, &d.cast) {
            Ok(Some(pos)) if !d.visible.contains(&pos) || d.speech.range.end > d.visible.end => {
                jump = Some(pos)
            }
            Ok(_) => {}
            Err(e) => {
                d.stop();
                self.notice(format!("Не удалось прочитать фрагмент · {e}"));
                return;
            }
        }
        if !d.active() {
            return;
        }
        let mut panel = false;
        egui::TopBottomPanel::top("reading-aloud")
            .frame(frame)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .button(if d.playing() {
                            "Пауза"
                        } else {
                            "Продолжить"
                        })
                        .clicked()
                    {
                        if d.playing() {
                            d.pause();
                        } else {
                            d.speech.start(ctx, &self.doc.body, d.speech.range.start);
                        }
                    }
                    if ui.button("Стоп").clicked() {
                        d.stop();
                    }
                    if ui.button("Голоса").clicked() {
                        panel = true;
                    }
                    ui.add(egui::Label::new(&d.speech.name).truncate());
                });
            });
        if panel {
            self.open_dialogues(Some(self.dialogues.speech.range.start));
        }
        if let Some(at) = jump {
            self.go(at);
        }
    }
    pub(super) fn visible_text(&mut self, groups: &[LineGroup]) {
        let mut lines = groups.iter().filter(|g| g.clip.is_positive());
        self.dialogues.visible = if let Some(first) = lines.next() {
            let last = lines.next_back().unwrap_or(first);
            first.byte(first.clip.left_top())..last.byte(last.clip.right_bottom()).saturating_add(1)
        } else {
            0..0
        };
    }
}
