//! All typographic substitutions are display-only and one character wide.
//! A non-breaking space needs two bytes; source offsets must remain UTF-8
//! offsets in the original document, including during selection and reflow.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Type {
    indent: f32,
    gap: f32,
    tracking: f32,
    justify: bool,
    bind: bool,
}
impl Default for Type {
    fn default() -> Self {
        Self {
            indent: 0.,
            gap: 0.34,
            tracking: 0.,
            justify: false,
            bind: true,
        }
    }
}
impl Type {
    pub(super) fn clean(&mut self) {
        self.indent = self.indent.clamp(0., 2.);
        self.gap = self.gap.clamp(0., 1.2);
        self.tracking = self.tracking.clamp(-0.4, 2.);
    }
    pub(super) fn controls(&mut self, ui: &mut Ui) {
        ui.separator();
        ui.label("Абзацы");
        ui.add(
            egui::Slider::new(&mut self.indent, 0.0..=2.0)
                .fixed_decimals(1)
                .text("Отступ"),
        );
        ui.add(
            egui::Slider::new(&mut self.gap, 0.0..=1.2)
                .fixed_decimals(2)
                .text("После"),
        );
        ui.add(
            egui::Slider::new(&mut self.tracking, -0.4..=2.0)
                .fixed_decimals(1)
                .text("Межбуквенный"),
        );
        ui.checkbox(&mut self.justify, "По ширине")
            .on_hover_text("В узкой колонке сохраняется левый край");
        ui.checkbox(&mut self.bind, "Связывать короткие слова")
            .on_hover_text("Не оставлять предлоги и инициалы в конце строки");
        if ui.button("Сбросить абзацы").clicked() {
            *self = Self::default();
        }
    }
}

fn display(text: &str, list: bool) -> Option<String> {
    let mut out = None;
    let mut start = 0;
    for (i, _) in text.match_indices(' ') {
        let word = &text[start..i];
        let tail = &text[i + 1..];
        start = i + 1;
        if word.is_empty() || tail.is_empty() || tail.starts_with(char::is_whitespace) {
            continue;
        }
        let first = tail.chars().next().unwrap();
        let short = word.len() <= 6
            && matches!(
                word.to_lowercase().as_str(),
                "в" | "к"
                    | "с"
                    | "у"
                    | "о"
                    | "а"
                    | "и"
                    | "я"
                    | "за"
                    | "об"
                    | "во"
                    | "на"
                    | "не"
                    | "ни"
                    | "до"
                    | "по"
                    | "из"
                    | "от"
                    | "со"
                    | "ко"
                    | "но"
                    | "без"
                    | "под"
                    | "над"
                    | "при"
                    | "для"
                    | "—"
                    | "–"
                    | "№"
            );
        let initial = word
            .strip_suffix('.')
            .is_some_and(|s| s.chars().count() == 1 && s.starts_with(char::is_uppercase));
        let pair = (list && !text[..i].contains(' '))
            || (initial && first.is_uppercase())
            || short
            || matches!(
                first,
                ',' | '.' | ':' | ';' | '!' | '?' | '…' | '»' | ')' | ']' | '%' | '°'
            )
            || (word.ends_with(char::is_numeric)
                && ["кг", "км", "мм", "см", "руб."].iter().any(|u| {
                    tail.strip_prefix(*u)
                        .is_some_and(|s| !s.starts_with(char::is_alphabetic))
                }));
        if pair {
            let (s, prev) = out.get_or_insert_with(|| (String::with_capacity(text.len() + 8), 0));
            s.push_str(&text[*prev..i]);
            s.push('\u{a0}');
            *prev = i + 1;
        }
    }
    out.map(|(mut s, last)| {
        s.push_str(&text[last..]);
        s
    })
}

impl Style {
    pub(super) fn shape(self, ctx: &Context, body: &str, block: Block) -> LineGroup {
        let role = block.role;
        let heading = role == Role::Heading;
        let raw = &body[block.range()];
        let prose = matches!(role, Role::Text | Role::Quote);
        let size = self.size
            * if heading {
                1.28
            } else if matches!(role, Role::Table | Role::Code) {
                0.91
            } else {
                1.
            };
        let family = match role {
            Role::Code | Role::Table => FontFamily::Monospace,
            _ if self.serif => serif(),
            _ => FontFamily::Proportional,
        };
        let font = FontId::new(size, family);
        let list = role == Role::List;
        let continuation = block.start != 0 && body.as_bytes()[block.start as usize - 1] != b'\n';
        let marker = if list {
            omni_book_core::list_prefix(raw).unwrap_or(0)
        } else {
            0
        };
        let hang = if marker > 0 {
            ctx.fonts(|f| {
                f.layout_no_wrap(raw[..marker].into(), font.clone(), Color32::WHITE)
                    .size()
                    .x
            })
            .min(self.width * 0.28)
        } else {
            0.
        };
        let indent = match role {
            Role::Verse | Role::Quote => size.min(self.width * 0.15),
            Role::List => hang,
            _ => 0.,
        };
        let width = (self.width
            - indent
            - if role == Role::Quote {
                indent * 0.65
            } else {
                0.
            })
        .max(1.);
        let visual = if self.typo.bind && (prose || list || heading || role == Role::Verse) {
            display(raw, list)
        } else {
            None
        };
        let source = visual.as_ref().map(|_| raw.to_string());
        let mut job = egui::text::LayoutJob::simple(
            visual.unwrap_or_else(|| raw.to_string()),
            font,
            Color32::PLACEHOLDER,
            width,
        );
        let align = self.typo.justify && role == Role::Text && width >= size * 18.;
        job.justify = align;
        let section = &mut job.sections[0];
        let inset = if !continuation && role == Role::Text && !raw.starts_with(char::is_whitespace)
        {
            (self.typo.indent * size).min(width * 0.22)
        } else {
            0.
        };
        section.leading_space = inset - hang;
        section.format.line_height = Some(
            size * if heading {
                self.spacing.min(1.33)
            } else {
                self.spacing
            },
        );
        section.format.valign = egui::Align::Center;
        if !matches!(role, Role::Code | Role::Table) {
            section.format.extra_letter_spacing = self.typo.tracking;
        }
        let mut galley = ctx.fonts(|f| f.layout_job(job.clone()));
        // egui inserts an empty indented row if the first word cannot fit.
        if inset > 0. && galley.rows.first().is_some_and(|r| r.glyphs.is_empty()) && !raw.is_empty()
        {
            job.sections[0].leading_space = 0.;
            galley = ctx.fonts(|f| f.layout_job(job));
        }
        // egui normalizes the left edge of justified rows. Preserve the
        // first line's indentation without inserting a synthetic character.
        else if inset > 0. && align {
            job.justify = false;
            let natural = ctx.fonts(|f| f.layout_job(job));
            if let Some(first) = natural.rows.first() {
                let g = Arc::make_mut(&mut galley);
                g.rows[0] = first.clone();
                g.mesh_bounds = g.mesh_bounds.union(first.visuals.mesh_bounds);
                g.rect = g.rect.union(first.rect);
            }
        }
        let gap = if body
            .as_bytes()
            .get(block.range().end)
            .is_some_and(|&ch| ch != b'\n')
        {
            0.
        } else {
            match role {
                Role::Heading => 0.68,
                Role::Verse | Role::Code | Role::Table => 0.,
                Role::List => self.typo.gap * 0.64,
                _ => self.typo.gap,
            }
        };
        let height = if role == Role::Blank {
            self.size * 0.7
        } else {
            galley.size().y + gap * self.size
        };
        LineGroup {
            block,
            source,
            galley,
            height,
            origin: pos2(indent, 0.),
            clip: Rect::EVERYTHING,
            picture_height: 0.,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn short_words_initials_and_punctuation_keep_their_neighbors() {
        assert_eq!(
            display("В доме А. В. Орлова — свет .", false).unwrap(),
            "В\u{a0}доме А.\u{a0}В.\u{a0}Орлова —\u{a0}свет\u{a0}."
        );
        assert_eq!(display("1. Утро", true).unwrap(), "1.\u{a0}Утро");
        assert_eq!(display("Две  строки", false), None);
    }
    #[test]
    fn indentation_survives_justification_and_list_markers_hang_outside_the_text() {
        let ctx = Context::default();
        let body = "Утро и длинное предложение для проверки переносов. ".repeat(5);
        let doc = Document::plain(format!("{body}\n1. {body}").into_bytes(), true).unwrap();
        let _ = ctx.run(Default::default(), |ctx| {
            let style = Style {
                size: 18.,
                width: 380.,
                serif: false,
                spacing: 1.35,
                typo: Type {
                    indent: 1.,
                    justify: true,
                    ..Default::default()
                },
            };
            let lines = blocks(&doc);
            let paragraph = style.shape(ctx, &doc.body, lines[0]);
            assert!(paragraph.galley.rows[0].glyphs[0].pos.x >= 17.);
            assert!(paragraph.galley.rows[1].glyphs[0].pos.x < 1.);
            let list = style.shape(ctx, &doc.body, lines[1]);
            assert!(list.origin.x > 8.);
            assert!(list.galley.rows[0].glyphs[0].pos.x < 0.);
            assert!(list.galley.rows[1].glyphs[0].pos.x >= 0.);
        });
    }

    #[test]
    fn original_byte_coordinates_survive_nonbreaking_spaces_and_wrapping() {
        let ctx = Context::default();
        let raw = "В лесу у окна в доме на севере 📖. В этом доме тепло.";
        let doc = Document::plain(raw.as_bytes().to_vec(), true).unwrap();
        let _ = ctx.run(Default::default(), |ctx| {
            let g = Style {
                size: 18.,
                width: 172.,
                serif: false,
                spacing: 1.35,
                typo: Type::default(),
            }
            .shape(ctx, &doc.body, blocks(&doc)[0]);
            assert_eq!(g.text(), raw);
            assert!(g.galley.text().len() > raw.len());
            assert!(g.galley.rows.len() > 1);
            let mut chars = 0;
            for row in &g.galley.rows {
                let byte = raw.char_indices().nth(chars).unwrap().0;
                let start = g.byte(pos2(0., row.rect.center().y));
                assert_eq!(start, byte);
                assert!((g.offset(start) - row.rect.top()).abs() < 0.01);
                chars += row.glyphs.len();
            }
            assert_eq!(chars, raw.chars().count());
        });
    }
}
