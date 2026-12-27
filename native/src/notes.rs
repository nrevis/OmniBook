//! Edits always carry the original annotation. A conflict leaves the draft
//! visible, so the reader can copy it before reloading the book.
use super::*;
use crate::{Book, Mark, QuoteEdit};
use std::io;

const QUOTE: &str = "desktop-quote";
const NOTE: &str = "desktop";
const SWATCHES: [u32; 5] = [0xE2B23A, 0x4AB695, 0x649BED, 0xAE82DA, 0xDE7875];

fn rgb(color: u32) -> Color32 {
    Color32::from_rgb((color >> 16) as u8, (color >> 8) as u8, color as u8)
}
fn number(color: Color32) -> u32 {
    u32::from_be_bytes([0, color.r(), color.g(), color.b()])
}

#[derive(Clone)]
pub(crate) struct Change {
    original: Option<Mark>,
    edited: Mark,
    remove: bool,
}

impl Change {
    pub(crate) fn apply(self, book: &mut Book, text: &str) -> io::Result<()> {
        let m = self.edited;
        let old = self.original.as_ref();
        if m.kind == QUOTE {
            if text.get(m.pos..m.end) != Some(&m.excerpt) {
                return Err(io::Error::other("Фрагмент книги изменился"));
            }
            return QuoteEdit {
                range: m.pos..m.end,
                note: &m.comment,
                color: Some(m.color),
                previous: old.map(|o| o.comment.as_str()),
                previous_color: old.map(|o| o.color),
                remove: self.remove,
            }
            .apply(book, text);
        }
        let existing = book
            .marks
            .iter()
            .position(|v| v.kind == NOTE && v.text && v.pos == m.pos);
        if m.kind != NOTE
            || !m.text
            || !text.is_char_boundary(m.pos)
            || old.map(|v| (&v.comment, &v.label))
                != existing.map(|i| (&book.marks[i].comment, &book.marks[i].label))
        {
            return Err(io::Error::other("Заметка изменилась в другом окне"));
        }
        match (existing, self.remove) {
            (Some(i), true) => {
                book.marks.remove(i);
            }
            (Some(i), false) => book.marks[i].comment = m.comment,
            (None, false) => book.marks.push(m),
            (None, true) => return Err(io::Error::other("Заметка уже удалена")),
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Notes {
    marks: Vec<Mark>,
    ranges: Vec<usize>,
    max_end: Vec<usize>,
    list: bool,
    query: String,
    draft: Option<Change>,
    focus: bool,
    confirm: bool,
    discard: bool,
    error: String,
    pub(super) pending: Option<Change>,
}

impl Notes {
    pub(super) fn set(&mut self, marks: &[Mark], text: &str) {
        self.marks = marks.iter().filter(|m| m.text).cloned().collect();
        self.marks.sort_by_key(|m| m.pos);
        self.ranges.clear();
        self.max_end.clear();
        // Keep overlapping highlights searchable without scanning a long
        // notebook on each frame. Never apply old ranges to unrelated text.
        let mut end = 0;
        for (i, m) in self.marks.iter().enumerate() {
            if m.kind == QUOTE && m.pos < m.end && text.get(m.pos..m.end) == Some(&m.excerpt) {
                end = end.max(m.end);
                self.ranges.push(i);
                self.max_end.push(end);
            }
        }
    }

    pub(super) fn active(&self) -> bool {
        self.list || self.draft.is_some()
    }

    pub(super) fn dirty(&self) -> bool {
        self.draft.as_ref().is_some_and(|d| {
            d.edited.comment != d.original.as_ref().map_or("", |o| o.comment.as_str())
                || d.edited.color != d.original.as_ref().and_then(|o| o.color)
        })
    }

    pub(super) fn block_close(&mut self) -> bool {
        if self.dirty() {
            self.discard = true;
            self.confirm = false;
            true
        } else {
            false
        }
    }

    pub(super) fn finish(&mut self, result: io::Result<()>) {
        self.confirm = false;
        if let Some(d) = &mut self.draft {
            d.remove = false;
        }
        match result {
            Ok(()) => {
                self.draft = None;
                self.error.clear();
            }
            Err(e) => self.error = e.to_string(),
        }
    }

    fn edit(&mut self, edited: Mark, original: Option<Mark>) {
        self.draft = Some(Change {
            edited,
            original,
            remove: false,
        });
        self.confirm = false;
        self.discard = false;
        self.error.clear();
        self.focus = true;
    }

    pub(super) fn begin(&mut self, body: &str, range: Range<usize>) -> Result<(), &'static str> {
        let at = range.start;
        let quote = !range.is_empty();
        let kind = if quote { QUOTE } else { NOTE };
        let excerpt = body.get(range.clone()).ok_or("Недоступная позиция")?;
        if quote && (excerpt.len() > 32000 || excerpt.trim().is_empty()) {
            return Err("Выберите непустой фрагмент до 32 000 байт");
        }
        let label = if quote { excerpt } else { &body[at..] };
        let old = self
            .marks
            .iter()
            .find(|m| m.pos == at && m.kind == kind && (!quote || m.end == range.end))
            .cloned();
        if old.as_ref().is_some_and(|m| quote && m.excerpt != excerpt) {
            return Err("Этот текст уже изменился");
        }
        self.edit(
            old.clone().unwrap_or_else(|| Mark {
                text: true,
                pos: at,
                end: if quote { range.end } else { 0 },
                label: label
                    .chars()
                    .take(90)
                    .collect::<String>()
                    .replace('\n', " "),
                page: (at / 2500 + 1) as u32,
                kind: kind.into(),
                excerpt: excerpt.into(),
                ..Mark::default()
            }),
            old,
        );
        Ok(())
    }

    pub(super) fn highlight(
        &self,
        g: &LineGroup,
        painter: &egui::Painter,
        accent: Color32,
        dark: bool,
        hover: Option<Pos2>,
    ) -> Option<usize> {
        let block = g.block.range();
        let first = self.max_end.partition_point(|&e| e <= block.start);
        let mut hit = None;
        for &idx in &self.ranges[first..] {
            let mark = &self.marks[idx];
            if mark.pos >= block.end {
                break;
            }
            if mark.end <= block.start {
                continue;
            }
            let bounds = mark.pos..mark.end;
            let col = mark.color.map_or(accent, rgb);
            let active = hover.is_some_and(|p| {
                g.clip.contains(p)
                    && p.y >= g.origin.y
                    && p.y < g.origin.y + g.galley.size().y
                    && bounds.contains(&g.byte(p))
            });
            if active {
                hit = Some(idx);
            }
            let alpha = if active {
                0.4
            } else if dark {
                0.28
            } else {
                0.23
            };
            g.highlight(painter, &bounds, col.gamma_multiply(alpha));
        }
        hit
    }

    pub(super) fn existing(&mut self, index: usize) {
        let m = self.marks[index].clone();
        self.edit(m.clone(), Some(m));
    }

    pub(super) fn open_list(&mut self) {
        self.query.clear();
        self.list = true;
    }

    pub(super) fn show(
        &mut self,
        ctx: &Context,
        paper: Color32,
        accent: Color32,
        body: &str,
    ) -> Option<usize> {
        let mut jump = None;
        let esc = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        let frame = Frame::new()
            .fill(paper)
            .inner_margin(egui::Margin::symmetric(20, 14));
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            let rect = ui.available_rect_before_wrap();
            let rect =
                Rect::from_center_size(rect.center(), vec2(rect.width().min(710.), rect.height()));
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                ui.spacing_mut().item_spacing.y = 9.;
                ui.spacing_mut().button_padding = vec2(10., 6.);
                let style = ui.style_mut();
                style
                    .text_styles
                    .insert(egui::TextStyle::Button, FontId::proportional(14.5));
                style
                    .text_styles
                    .insert(egui::TextStyle::Body, FontId::proportional(16.));
                style.visuals.override_text_color = Some(if style.visuals.dark_mode {
                    Color32::from_rgb(230, 228, 215)
                } else {
                    Color32::from_rgb(45, 45, 38)
                });
                if self.draft.is_some() {
                    self.editor(ui, accent, esc);
                } else {
                    jump = self.list_ui(ui, accent, esc, body);
                }
            });
        });
        jump
    }

    fn list_ui(&mut self, ui: &mut Ui, accent: Color32, esc: bool, body: &str) -> Option<usize> {
        let mut jump = None;
        let mut close = esc;
        ui.horizontal(|ui| {
            close |= ui.button("‹ К тексту").clicked();
            ui.heading(format!("Метки · {}", self.marks.len()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Копировать всё").clicked() {
                    let all = self
                        .marks
                        .iter()
                        .map(|m| {
                            format!(
                                "{}\n{}",
                                if m.excerpt.is_empty() {
                                    &m.label
                                } else {
                                    &m.excerpt
                                },
                                m.comment
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n\n");
                    ui.ctx().copy_text(all);
                }
            });
        });
        ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .desired_width(f32::INFINITY)
                .hint_text("Искать в цитатах, заметках и закладках"),
        );
        let query = self.query.trim().to_lowercase();
        let mut edit = None;
        let list = egui::ScrollArea::vertical()
            .id_salt("notes-list")
            .auto_shrink([false, false]);
        list.show(ui,|ui|{
            let mut count=0;
            for (i,m) in self.marks.iter().enumerate() {
                if !query.is_empty() && ![&m.comment,&m.label,&m.excerpt].iter().any(|s|s.to_lowercase().contains(&query)) {continue;}
                count+=1;
                let quote=m.kind==QUOTE;
                let valid=body.is_char_boundary(m.pos) && (!quote || body.get(m.pos..m.end)==Some(&m.excerpt));
                let kind=if quote {"Цитата"} else if m.comment.is_empty() {"Закладка"} else {"Заметка"};
                ui.separator();
                ui.horizontal(|ui|{
                    ui.colored_label(accent,format!("{kind}  ·  {:.1} %",100.*m.pos as f64/body.len().max(1) as f64));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                        if ui.add_enabled(valid,egui::Button::new("К тексту")).clicked() {jump=Some(m.pos);}
                        if valid && (quote || m.kind==NOTE) && ui.button("Изменить").clicked(){edit=Some(i);}
                    });
                });
                if !valid {ui.label("Текст изменился. Сохранена прежняя запись.");}
                let label=if m.excerpt.is_empty(){&m.label}else{&m.excerpt};
                let label=RichText::new(label).size(17.);
                if quote {
                    ui.label(label.background_color(m.color.map_or(accent,rgb).gamma_multiply(0.20)));
                } else {
                    ui.label(label);
                }
                if !m.comment.is_empty(){ui.label(RichText::new(&m.comment).color(accent));}
            }
            if count==0 {
                ui.add_space(20.);
                let empty = "Выделите фрагмент и нажмите N для цитаты. Без выделения N добавит заметку к текущему месту.";
                ui.label(if query.is_empty() {empty} else {"Нет совпадений"});
            }
        });
        if let Some(i) = edit {
            self.existing(i);
        }
        if close || jump.is_some() {
            self.list = false;
        }
        jump
    }

    fn editor(&mut self, ui: &mut Ui, accent: Color32, esc: bool) {
        let mut cancel = esc;
        let mut save = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter));
        let d = self.draft.as_mut().unwrap();
        let m = &mut d.edited;
        let quote = m.kind == QUOTE;
        let caption = if quote {
            "Цитата"
        } else {
            "Заметка"
        };
        ui.horizontal(|ui| {
            cancel |= ui
                .button(if self.list {
                    "‹ Все метки"
                } else {
                    "‹ К тексту"
                })
                .clicked();
            ui.heading(caption);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                save |= ui
                    .button(RichText::new("Сохранить").color(accent).strong())
                    .on_hover_text("Ctrl/⌘ Enter")
                    .clicked();
            });
        });
        ui.separator();
        let mut discard_now = false;
        if self.discard || self.confirm {
            let removing = self.confirm;
            let mut yes = false;
            let mut no = esc;
            cancel = false;
            save = false;
            ui.horizontal_wrapped(|ui| {
                ui.label(if removing {
                    "Удалить эту запись?"
                } else {
                    "Отменить правки?"
                });
                no |= ui.button("Продолжить правку").clicked();
                yes |= ui
                    .button(if removing {
                        "Удалить"
                    } else {
                        "Не сохранять"
                    })
                    .clicked();
            });
            if no {
                self.confirm = false;
                self.discard = false;
            }
            if yes {
                if removing {
                    d.remove = true;
                    save = true;
                } else {
                    discard_now = true;
                }
            }
        }
        if !self.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &self.error);
        }
        egui::ScrollArea::vertical()
            .id_salt("edit-annotation")
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let compact = ui.ctx().screen_rect().height() < 450.;
                if compact {
                    ui.spacing_mut().item_spacing.y = 5.;
                }
                let excerpt = if quote { &m.excerpt } else { &m.label };
                let color = m.color.map_or(accent, rgb);
                Frame::new()
                    .fill(color.gamma_multiply(0.14))
                    .corner_radius(6)
                    .inner_margin(if compact { 6 } else { 14 })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::ScrollArea::vertical()
                            .max_height(if compact {
                                44.
                            } else {
                                (ui.ctx().screen_rect().height() * 0.26).clamp(74., 210.)
                            })
                            .show(ui, |ui| {
                                ui.label(RichText::new(excerpt).size(18.));
                            });
                    });
                if quote {
                    ui.horizontal_wrapped(|ui| {
                        if ui.available_width() > 430. {
                            ui.label("Выделение");
                        }
                        ui.selectable_value(&mut m.color, None, "Авто");
                        for (swatch, name) in SWATCHES.into_iter().zip([
                            "Янтарный",
                            "Мятный",
                            "Голубой",
                            "Сиреневый",
                            "Коралловый",
                        ]) {
                            let (rect, response) =
                                ui.allocate_exact_size(vec2(28., 28.), Sense::click());
                            let response = response
                                .on_hover_text(name)
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if response.clicked() {
                                m.color = Some(swatch);
                            }
                            ui.painter().circle_filled(rect.center(), 9., rgb(swatch));
                            if m.color == Some(swatch) || response.hovered() || response.has_focus()
                            {
                                ui.painter().circle_stroke(
                                    rect.center(),
                                    12.,
                                    egui::Stroke::new(1.5_f32, accent),
                                );
                            }
                        }
                        let mut custom = color;
                        if ui
                            .color_edit_button_srgba(&mut custom)
                            .on_hover_text("Другой цвет")
                            .changed()
                        {
                            m.color = Some(number(custom.to_opaque()));
                        }
                    });
                }
                ui.add_space(5.);
                ui.label("Мой комментарий");
                let input = ui.add(
                    egui::TextEdit::multiline(&mut m.comment)
                        .desired_rows(if compact { 2 } else { 5 })
                        .desired_width(f32::INFINITY)
                        .font(egui::TextStyle::Body)
                        .char_limit(4000)
                        .hint_text("Добавить заметку…"),
                );
                if std::mem::take(&mut self.focus) {
                    input.request_focus();
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Скопировать").clicked() {
                        ui.ctx()
                            .copy_text(format!("{}\n{}", excerpt, m.comment).trim_end().to_owned());
                    }
                    if d.original.is_some() && ui.button("Удалить…").clicked() {
                        self.confirm = true;
                        self.discard = false;
                    }
                    if ui.available_width() > 100. {
                        ui.weak(format!("{} / 4000", m.comment.chars().count()));
                    }
                });
            });
        if discard_now || (cancel && !self.block_close()) {
            self.draft = None;
        } else if save {
            let mut item = self.draft.clone().unwrap();
            item.edited.comment = item.edited.comment.trim().to_string();
            self.pending = Some(item);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{library, update, Session, TEST_CATALOG};

    #[test]
    fn native_quotes_merge_with_the_desktop_catalog_and_reject_stale_edits() {
        let home = tempfile::tempdir().unwrap();
        TEST_CATALOG.with(|p| *p.borrow_mut() = Some(home.path().join("books.json")));
        let body = "Луна 📖\nнад морем и маяк";
        let range = body.find('📖').unwrap()..body.find(" и ").unwrap();
        let mut session = Session::new(Book::new(home.path().join("Маяк.txt")), None, 0);
        let mut notes = Notes::default();
        notes.begin(body, range.clone()).unwrap();
        let change = notes.draft.as_mut().unwrap();
        change.edited.color = Some(0x664499);
        change.edited.comment = "Переход между строками".into();
        assert!(notes.block_close());
        session
            .annotate(body, 0, notes.draft.take().unwrap())
            .unwrap();
        let mut saved = library().unwrap().remove(0);
        assert_eq!(saved.marks[0].excerpt, "📖\nнад морем");
        assert_eq!(saved.marks[0].kind, QUOTE);
        assert_eq!(saved.marks[0].color, Some(0x664499));
        notes.set(&saved.marks, body);
        notes.existing(0);
        let mut stale = notes.draft.take().unwrap();
        stale.remove = true;
        update(|rows| {
            let b = &mut rows[0];
            b.marks[0].color = Some(0x114499);
            b.marks.push(Mark {
                text: true,
                label: "TUI".into(),
                ..Mark::default()
            });
            b.pos = body.find("маяк").unwrap();
        })
        .unwrap();
        assert!(session.annotate(body, 0, stale).is_err());
        saved = library().unwrap().remove(0);
        assert_eq!(saved.marks.len(), 2);
        notes.set(&saved.marks, body);
        notes.begin(body, range.clone()).unwrap();
        let mut next = notes.draft.take().unwrap();
        next.edited.comment = "Новая заметка".into();
        session.annotate(body, 0, next).unwrap();
        assert_eq!(session.book.marks[0].comment, "Новая заметка");
        notes.set(&session.book.marks, body);
        notes.begin(body, range).unwrap();
        let mut remove = notes.draft.take().unwrap();
        remove.remove = true;
        session.annotate(body, 0, remove).unwrap();
        saved = library().unwrap().remove(0);
        assert_eq!(saved.pos, body.find("маяк").unwrap());
        assert_eq!(saved.marks.len(), 1);
        assert_eq!(saved.marks[0].label, "TUI");
    }

    #[test]
    fn notes_without_selection_preserve_bookmarks_and_keep_unsaved_text() {
        let body = "Начало главы";
        let mut book = Book::new("книга.txt".into());
        let mut notes = Notes::default();
        assert!(notes.begin(body, 1..2).is_err());
        notes.begin(body, 0..0).unwrap();
        notes.draft.as_mut().unwrap().edited.comment = "Вернуться".into();
        assert!(notes.block_close());
        notes.finish(Err(io::Error::other("Нет места")));
        assert!(notes.dirty());
        notes.draft.take().unwrap().apply(&mut book, body).unwrap();
        assert_eq!(book.marks[0].comment, "Вернуться");
        notes.set(&book.marks, body);
        notes.begin(body, 0..0).unwrap();
        notes.draft.as_mut().unwrap().edited.comment.clear();
        notes.draft.take().unwrap().apply(&mut book, body).unwrap();
        assert_eq!(book.marks.len(), 1);
        assert_eq!(book.marks[0].kind, NOTE);
    }

    #[test]
    fn keys_edit_a_quote_without_advancing_the_underlying_page() {
        let ctx = Context::default();
        let doc = Document::plain("Снег на крыше".as_bytes().to_vec(), true).unwrap();
        let mut r = Reader::from_context(&ctx, "Снег".into(), doc, 0);
        r.selection = 0.."Снег".len();
        let run = |r: &mut Reader, events| {
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(420., 320.))),
                    ..Default::default()
                },
                |ctx| r.show(ctx),
            );
        };
        run(&mut r, vec![super::super::tests::key(Key::N)]);
        assert!(r.notes.active());
        run(&mut r, vec![egui::Event::Text("Мысль".into())]);
        assert!(r.notes.dirty());
        run(&mut r, vec![super::super::tests::key(Key::Escape)]);
        assert!(r.notes.active());
        assert_eq!(r.position, 0);
        assert!(r.notes.discard);
    }
}
