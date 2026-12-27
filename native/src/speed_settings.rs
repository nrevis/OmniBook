//! A single version-tolerant settings format shared with the desktop reader.
use eframe::egui::{self, Color32, Context, Ui};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Mode {
    Rsvp,
    Phrase,
    Focus,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Pacing {
    Constant,
    Smart,
    Deep,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Lower {
    Off,
    Current,
    Context,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Font {
    System,
    Serif,
    Sans,
    Mono,
    JetbrainsNerd,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Focus {
    Character,
    Word,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Progress {
    Chapter,
    Book,
    Both,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Guide {
    Ticks,
    Line,
    Brackets,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Prefs {
    pub(super) mode: Mode,
    pub(super) wpm: u32,
    pub(super) words_per_fixation: u32,
    pub(super) pacing_mode: Pacing,
    pub(super) smart_chunking: bool,
    pub(super) paragraph_pause: bool,
    pub(super) micro_pauses_enabled: bool,
    pub(super) sentence_pause_ms: u32,
    pub(super) clause_pause_ms: u32,
    pub(super) paragraph_pause_ms: u32,
    pub(super) adaptive_sentence_pause: bool,
    pub(super) sentence_length_bonus_ms: u32,
    pub(super) long_word_slowdown_percent: u32,
    pub(super) gradual_acceleration: bool,
    pub(super) acceleration_seconds: u32,
    pub(super) acceleration_start_percent: u32,
    pub(super) adaptive_chunk_size: bool,
    pub(super) pause_context_enabled: bool,
    pub(super) lower_segment_mode: Lower,
    pub(super) reedy_flow_enabled: bool,
    pub(super) peripheral_words: u32,
    pub(super) tap_to_toggle: bool,
    pub(super) volume_keys_enabled: bool,
    pub(super) show_pause_preview: bool,
    pub(super) image_pause_ms: u32,
    pub(super) chapter_intro_ms: u32,
    pub(super) auto_rewind_after_pause: bool,
    pub(super) auto_rewind_threshold_seconds: u32,
    pub(super) text_color_argb: String,
    pub(super) focus_color_argb: String,
    pub(super) background_color_argb: String,
    pub(super) guide_color_argb: String,
    pub(super) font_size_sp: f32,
    pub(super) fixed_font_size: bool,
    pub(super) min_font_size_sp: f32,
    pub(super) font_mode: Font,
    pub(super) font_weight: u32,
    pub(super) letter_spacing_sp: f32,
    pub(super) line_height_multiplier: f32,
    pub(super) text_width_fraction: f32,
    pub(super) horizontal_focus_fraction: f32,
    pub(super) vertical_position: f32,
    pub(super) max_lines: u32,
    pub(super) auto_fit_text: bool,
    pub(super) focus_style: Focus,
    pub(super) context_opacity: f32,
    pub(super) show_guide: bool,
    pub(super) show_focus_ticks: bool,
    pub(super) guide_height_fraction: f32,
    pub(super) guide_width_dp: f32,
    pub(super) show_progress: bool,
    pub(super) progress_mode: Progress,
    pub(super) focus_band_enabled: bool,
    pub(super) focus_band_alpha: f32,
    pub(super) use_reader_theme: bool,
    pub(super) guide_style: Guide,
    pub(super) narration_voice_id: String,
    pub(super) narration_rate: f32,
    pub(super) narration_pitch: f32,
    #[serde(flatten)]
    pub(super) extra: serde_json::Map<String, serde_json::Value>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            mode: Mode::Rsvp,
            wpm: 350,
            words_per_fixation: 1,
            pacing_mode: Pacing::Smart,
            smart_chunking: true,
            paragraph_pause: true,
            micro_pauses_enabled: true,
            sentence_pause_ms: 170,
            clause_pause_ms: 65,
            paragraph_pause_ms: 260,
            adaptive_sentence_pause: true,
            sentence_length_bonus_ms: 120,
            long_word_slowdown_percent: 18,
            gradual_acceleration: true,
            acceleration_seconds: 5,
            acceleration_start_percent: 72,
            adaptive_chunk_size: true,
            pause_context_enabled: true,
            lower_segment_mode: Lower::Current,
            reedy_flow_enabled: true,
            peripheral_words: 3,
            tap_to_toggle: true,
            volume_keys_enabled: true,
            show_pause_preview: true,
            image_pause_ms: 2800,
            chapter_intro_ms: 1800,
            auto_rewind_after_pause: true,
            auto_rewind_threshold_seconds: 8,
            text_color_argb: "#f4f4f4".into(),
            focus_color_argb: "#ff5d73".into(),
            background_color_argb: "#050507".into(),
            guide_color_argb: "#ffffff".into(),
            font_size_sp: 54.,
            fixed_font_size: true,
            min_font_size_sp: 24.,
            font_mode: Font::Sans,
            font_weight: 650,
            letter_spacing_sp: 0.,
            line_height_multiplier: 1.16,
            text_width_fraction: 0.9,
            horizontal_focus_fraction: 0.3,
            vertical_position: 0.5,
            max_lines: 1,
            auto_fit_text: true,
            focus_style: Focus::Character,
            context_opacity: 0.45,
            show_guide: true,
            show_focus_ticks: true,
            guide_height_fraction: 0.4,
            guide_width_dp: 1.,
            show_progress: true,
            progress_mode: Progress::Chapter,
            focus_band_enabled: false,
            focus_band_alpha: 0.08,
            use_reader_theme: false,
            guide_style: Guide::Ticks,
            narration_voice_id: String::new(),
            narration_rate: 1.,
            narration_pitch: 1.,
            extra: Default::default(),
        }
    }
}

impl Prefs {
    pub(super) fn clean(&mut self) {
        self.wpm = self.wpm.clamp(60, 3000);
        self.words_per_fixation = self.words_per_fixation.clamp(1, 7);
        self.sentence_pause_ms = self.sentence_pause_ms.min(700);
        self.clause_pause_ms = self.clause_pause_ms.min(350);
        self.paragraph_pause_ms = self.paragraph_pause_ms.min(1200);
        self.sentence_length_bonus_ms = self.sentence_length_bonus_ms.min(400);
        self.long_word_slowdown_percent = self.long_word_slowdown_percent.min(60);
        self.acceleration_seconds = self.acceleration_seconds.clamp(1, 20);
        self.acceleration_start_percent = self.acceleration_start_percent.clamp(45, 100);
        self.peripheral_words = self.peripheral_words.min(6);
        self.image_pause_ms = self.image_pause_ms.clamp(500, 12000);
        self.chapter_intro_ms = self.chapter_intro_ms.min(8000);
        self.auto_rewind_threshold_seconds = self.auto_rewind_threshold_seconds.clamp(3, 60);
        self.font_size_sp = self.font_size_sp.clamp(24., 104.);
        self.min_font_size_sp = self.min_font_size_sp.clamp(16., self.font_size_sp);
        self.font_weight = self.font_weight.clamp(300, 900);
        self.letter_spacing_sp = self.letter_spacing_sp.clamp(-2., 6.);
        self.line_height_multiplier = self.line_height_multiplier.clamp(1., 1.8);
        self.text_width_fraction = self.text_width_fraction.clamp(0.55, 1.);
        self.horizontal_focus_fraction = self.horizontal_focus_fraction.clamp(0.18, 0.5);
        self.vertical_position = self.vertical_position.clamp(0.25, 0.75);
        self.max_lines = self.max_lines.clamp(1, 3);
        self.context_opacity = self.context_opacity.clamp(0.08, 1.);
        self.guide_height_fraction = self.guide_height_fraction.clamp(0.15, 0.8);
        self.guide_width_dp = self.guide_width_dp.clamp(0.5, 4.);
        self.focus_band_alpha = self.focus_band_alpha.clamp(0.02, 0.35);
        self.narration_rate = self.narration_rate.clamp(0.5, 2.);
        self.narration_pitch = self.narration_pitch.clamp(0.5, 2.);
        self.words_per_fixation = match self.mode {
            Mode::Rsvp => 1,
            Mode::Phrase => self.words_per_fixation.max(2),
            Mode::Focus => self.words_per_fixation.max(3),
        };
        if self.narration_voice_id.len() > 512 || self.narration_voice_id.contains(char::is_control)
        {
            self.narration_voice_id.clear();
        }
    }
    fn path() -> Option<std::path::PathBuf> {
        if cfg!(test) {
            return None;
        }
        crate::state_path().map(|p| p.with_file_name("speed-reading.json"))
    }
    fn load(path: &Path) -> Option<Self> {
        let file = std::fs::File::open(path).ok()?;
        let meta = file.metadata().ok()?;
        if !meta.is_file() || meta.len() > 32768 {
            return None;
        }
        let mut prefs: Self = serde_json::from_reader(file).ok()?;
        prefs.clean();
        Some(prefs)
    }
    fn save_to(&self, path: &Path) -> io::Result<()> {
        let parent = path
            .parent()
            .ok_or_else(|| io::Error::other("Нет папки настроек"))?;
        let data = serde_json::to_vec(self)?;
        if data.len() > 32768 {
            return Err(io::Error::other("Слишком большой файл настроек"));
        }
        std::fs::create_dir_all(parent)?;
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        std::io::Write::write_all(&mut file, &data)?;
        file.persist(path)?;
        Ok(())
    }
    pub(super) fn restore(ctx: &Context) -> Self {
        Self::path()
            .and_then(|path| Self::load(&path))
            .or_else(|| ctx.data(|d| d.get_temp(egui::Id::new("speed-fallback"))))
            .unwrap_or_default()
    }
    pub(super) fn save(&self, ctx: &Context) -> bool {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("speed-fallback"), self.clone()));
        Self::path().is_some_and(|path| self.save_to(&path).is_ok())
    }

    fn preset(&mut self, pace: Pacing) {
        let (end, clause, para, long) = match pace {
            Pacing::Smart => (170, 65, 260, 18),
            Pacing::Deep => (230, 95, 380, 28),
            Pacing::Constant => (0, 0, 0, 0),
        };
        self.pacing_mode = pace;
        self.micro_pauses_enabled = pace != Pacing::Constant;
        self.gradual_acceleration = pace != Pacing::Constant;
        self.sentence_pause_ms = end;
        self.clause_pause_ms = clause;
        self.paragraph_pause_ms = para;
        self.long_word_slowdown_percent = long;
    }

    pub(super) fn editor(&mut self, ui: &mut Ui, tab: usize, voices: &[String]) {
        let p = self;
        ui.spacing_mut().slider_width = (ui.available_width() * 0.32).clamp(72., 184.);
        ui.spacing_mut().item_spacing.y = 9.;
        macro_rules! slider {
            ($field:ident,$range:expr,$name:expr,$unit:expr) => {
                ui.add(
                    egui::Slider::new(&mut p.$field, $range)
                        .text($name)
                        .suffix($unit),
                );
            };
        }
        macro_rules! fraction {
            ($field:ident,$range:expr,$name:expr) => {
                let mut percent = p.$field * 100.;
                if ui
                    .add(
                        egui::Slider::new(&mut percent, $range)
                            .integer()
                            .text($name)
                            .suffix(" %"),
                    )
                    .changed()
                {
                    p.$field = percent * 0.01;
                }
            };
        }
        macro_rules! flag {
            ($field:ident,$name:expr) => {
                ui.checkbox(&mut p.$field, $name);
            };
        }
        macro_rules! options {($field:ident,$title:expr,$($variant:path=>$text:expr),+)=>{
    ui.horizontal_wrapped(|ui|{
        ui.label($title);
        $(ui.selectable_value(&mut p.$field,$variant,$text);)+
    });
 };}
        match tab {
            0 => {
                slider!(wpm, 60..=3000, "Скорость", " сл/мин");
                options!(mode,"Режим",Mode::Rsvp=>"По слову",Mode::Phrase=>"Фраза",Mode::Focus=>"Фокус");
                if p.mode != Mode::Rsvp {
                    let min = if p.mode == Mode::Phrase { 2 } else { 3 };
                    slider!(words_per_fixation, min..=7, "Слов за фиксацию", "");
                    flag!(smart_chunking, "Объединять слова по смыслу");
                    flag!(adaptive_chunk_size, "Укорачивать сложные фразы");
                }
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.label("Ритм");
                    for (value, label) in [
                        (Pacing::Constant, "Ровный"),
                        (Pacing::Smart, "Умный"),
                        (Pacing::Deep, "Вдумчивый"),
                    ] {
                        if ui.selectable_label(value == p.pacing_mode, label).clicked() {
                            p.preset(value);
                        }
                    }
                });
                flag!(gradual_acceleration, "Плавно набирать скорость");
                if p.gradual_acceleration {
                    slider!(acceleration_seconds, 1..=20, "Время разгона", " с");
                    slider!(
                        acceleration_start_percent,
                        45..=100,
                        "Начальная скорость",
                        " %"
                    );
                }
            }
            1 => {
                if p.pacing_mode == Pacing::Constant {
                    ui.weak("В ровном ритме длительность зависит только от числа слов.");
                }
                if p.pacing_mode != Pacing::Constant {
                    slider!(
                        long_word_slowdown_percent,
                        0..=60,
                        "Замедление на сложных словах",
                        " %"
                    );
                    flag!(micro_pauses_enabled, "Паузы на знаках препинания");
                    if p.micro_pauses_enabled {
                        slider!(sentence_pause_ms, 0..=700, "Конец предложения", " мс");
                        slider!(clause_pause_ms, 0..=350, "Запятая, двоеточие, тире", " мс");
                        flag!(
                            adaptive_sentence_pause,
                            "Дополнительная пауза после длинного предложения"
                        );
                        if p.adaptive_sentence_pause {
                            slider!(
                                sentence_length_bonus_ms,
                                0..=400,
                                "Максимальная прибавка",
                                " мс"
                            );
                        }
                    }
                    flag!(paragraph_pause, "Пауза между абзацами");
                    if p.paragraph_pause {
                        slider!(paragraph_pause_ms, 0..=1200, "Конец абзаца", " мс");
                    }
                }
                ui.separator();
                flag!(
                    auto_rewind_after_pause,
                    "После перерыва вернуться к началу предложения"
                );
                if p.auto_rewind_after_pause {
                    slider!(
                        auto_rewind_threshold_seconds,
                        3..=60,
                        "Длительность перерыва",
                        " с"
                    );
                }
                slider!(image_pause_ms, 500..=12000, "Показ иллюстрации", " мс");
                slider!(chapter_intro_ms, 0..=8000, "Заставка главы", " мс");
            }
            2 => {
                options!(font_mode,"Гарнитура",Font::System=>"Системная",Font::Serif=>"С засечками",Font::Sans=>"Без засечек",Font::Mono=>"Моно",Font::JetbrainsNerd=>"JetBrains");
                slider!(font_size_sp, 24.0..=104.0, "Размер", " пт");
                slider!(font_weight, 300..=900, "Насыщенность", "");
                flag!(fixed_font_size, "Фиксировать кегль");
                if !p.fixed_font_size {
                    flag!(auto_fit_text, "Подгонять по ширине");
                    if p.auto_fit_text {
                        slider!(
                            min_font_size_sp,
                            16.0..=p.font_size_sp,
                            "Минимальный размер",
                            " пт"
                        );
                    }
                }
                slider!(
                    letter_spacing_sp,
                    -2.0..=6.0,
                    "Межбуквенный интервал",
                    " пт"
                );
                slider!(max_lines, 1..=3, "Строк во фразе", "");
                slider!(
                    line_height_multiplier,
                    1.0..=1.8,
                    "Межстрочный интервал",
                    "×"
                );
                fraction!(text_width_fraction, 55.0..=100.0, "Ширина текста");
            }
            3 => {
                options!(focus_style,"Выделять",Focus::Character=>"Букву",Focus::Word=>"Слово");
                fraction!(horizontal_focus_fraction, 18.0..=50.0, "По горизонтали");
                fraction!(vertical_position, 25.0..=75.0, "По вертикали");
                flag!(show_guide, "Направляющая");
                if p.show_guide {
                    options!(guide_style,"Вид",Guide::Ticks=>"Метки",Guide::Line=>"Линия",Guide::Brackets=>"Скобки");
                    flag!(show_focus_ticks, "Поперечные штрихи");
                    fraction!(guide_height_fraction, 15.0..=80.0, "Длина");
                    slider!(guide_width_dp, 0.5..=4.0, "Толщина", " пт");
                }
                flag!(focus_band_enabled, "Полоса фокуса");
                if p.focus_band_enabled {
                    fraction!(focus_band_alpha, 2.0..=35.0, "Непрозрачность полосы");
                }
                flag!(use_reader_theme, "Брать цвета из темы книги");
                if !p.use_reader_theme {
                    ui.horizontal_wrapped(|ui| {
                        for (value, name) in [
                            (&mut p.text_color_argb, "Текст"),
                            (&mut p.focus_color_argb, "Фокус"),
                            (&mut p.background_color_argb, "Фон"),
                            (&mut p.guide_color_argb, "Линия"),
                        ] {
                            let mut rgb = rgb(value).unwrap_or([255; 3]);
                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                *value = format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
                            }
                            ui.label(name);
                        }
                    });
                }
            }
            4 => {
                flag!(show_progress, "Показывать прогресс");
                if p.show_progress {
                    options!(progress_mode,"Шкала",Progress::Chapter=>"Глава",Progress::Book=>"Книга",Progress::Both=>"Обе");
                }
                options!(lower_segment_mode,"Под словом",Lower::Off=>"Ничего",Lower::Current=>"Фраза",Lower::Context=>"Контекст");
                fraction!(context_opacity, 8.0..=100.0, "Непрозрачность контекста");
                flag!(
                    reedy_flow_enabled,
                    "Следующие слова справа в режиме «По слову»"
                );
                if p.reedy_flow_enabled {
                    slider!(peripheral_words, 0..=6, "Следующих слов", "");
                }
                flag!(
                    show_pause_preview,
                    "Выбирать слово в предпросмотре на паузе"
                );
                flag!(
                    pause_context_enabled,
                    "Краткий контекст, если предпросмотр отключён"
                );
                ui.separator();
                flag!(
                    tap_to_toggle,
                    "Щелчок по тексту запускает чтение и ставит на паузу"
                );
                flag!(
                    volume_keys_enabled,
                    "Page Up и Page Down для управления чтением"
                );
                ui.weak("Нажатие ставит на паузу или продолжает чтение. Удержание полсекунды переключает предложение.");
            }
            _ => {
                let selected = if p.narration_voice_id.is_empty() {
                    "Системный"
                } else {
                    p.narration_voice_id.as_str()
                };
                egui::ComboBox::from_label("Голос на устройстве")
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut p.narration_voice_id, String::new(), "Системный");
                        for voice in voices {
                            ui.selectable_value(&mut p.narration_voice_id, voice.clone(), voice);
                        }
                    });
                slider!(narration_rate, 0.5..=2.0, "Скорость речи", "×");
                slider!(narration_pitch, 0.5..=2.0, "Высота голоса", "×");
                ui.weak("Чтение вслух включается кнопкой «Голос». Для озвучки используются голоса, установленные на этом компьютере.");
            }
        }
        p.clean();
    }
}

fn rgb(text: &str) -> Option<[u8; 3]> {
    let s = text.strip_prefix('#')?;
    if s.len() != 6 || !s.is_ascii() {
        return None;
    }
    Some([
        u8::from_str_radix(&s[..2], 16).ok()?,
        u8::from_str_radix(&s[2..4], 16).ok()?,
        u8::from_str_radix(&s[4..], 16).ok()?,
    ])
}
pub(super) fn color(text: &str, default: Color32) -> Color32 {
    rgb(text).map_or(default, |[r, g, b]| Color32::from_rgb(r, g, b))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_settings_survive_dirty_values_and_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        std::fs::write(
            &path,
            br#"{"mode":"focus","wpm":99999,"vertical_position":-1,"voice_filter":"future"}"#,
        )
        .unwrap();
        let p = Prefs::load(&path).unwrap();
        assert_eq!(p.wpm, 3000);
        assert_eq!(p.vertical_position, 0.25);
        assert_eq!(p.words_per_fixation, 3);
        p.save_to(&path).unwrap();
        let q = Prefs::load(&path).unwrap();
        assert_eq!(p, q);
        assert_eq!(q.extra["voice_filter"], "future");
        assert!(rgb("#ffaa00").is_some());
        assert!(rgb("#☀☀").is_none());
    }
}
