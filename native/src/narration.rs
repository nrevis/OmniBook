//! Continuous speech and speed reading share the same utterance boundaries.
//! Keep all offsets in the original book, even when pronunciation changes.
use super::{cursor, settings::Prefs, voice::Voice};
use crate::dialogue::{Cast, Script, Span, AUTHOR};
use eframe::egui::Context;
use std::io;
use std::time::{Duration, Instant};

pub(super) fn profile(base: &Prefs, cast: &Cast, name: &str, phrase: &str) -> (Prefs, String) {
    let mut p = base.clone();
    if let Some(role) = cast.roles.get(name) {
        if !role.voice.is_empty() {
            p.narration_voice_id.clone_from(&role.voice);
        }
        let rate = p.narration_rate * 180. + role.rate.clamp(-100, 100) as f32;
        p.narration_rate = rate.clamp(80., 400.) / 180.;
        p.narration_pitch =
            (p.narration_pitch * 2f32.powf(role.pitch.clamp(-6, 6) as f32 / 12.)).clamp(0.5, 2.);
        let spoken = crate::roles::pronounce(phrase, role);
        (p, spoken.chars().take(2000).collect())
    } else {
        (p, phrase.to_owned())
    }
}

pub(super) fn next<'a>(
    body: &str,
    at: usize,
    script: &'a Script,
    cast: &'a Cast,
) -> Option<(Span, &'a str)> {
    let start = body[at..].find(|c: char| !c.is_whitespace())? + at;
    let limit = omni_book_core::byte_boundary(body, start.saturating_add(2048));
    let mut span = start..cursor::sentence_end(&body[..limit], start);
    let name = script.phrase(&mut span, cast);
    (!span.is_empty()).then_some((span, name))
}

#[derive(Default)]
pub(crate) struct Narration {
    voice: Voice,
    config: Prefs,
    pub range: Span,
    pub name: String,
    pub playing: bool,
    waiting: Option<Instant>,
    testing: bool,
}

impl Narration {
    pub fn choices(&mut self, ctx: &Context) -> &[String] {
        self.voice.voices(ctx)
    }

    pub fn stop(&mut self) {
        self.voice.stop();
        self.playing = false;
        self.range = 0..0;
        self.waiting = None;
        self.name.clear();
        self.testing = false;
    }

    pub fn preview(
        &mut self,
        ctx: &Context,
        cast: &Cast,
        name: &str,
        text: &str,
    ) -> io::Result<()> {
        self.stop();
        let (p, spoken) = profile(
            &Prefs::restore(ctx),
            cast,
            name,
            &text.chars().take(350).collect::<String>(),
        );
        self.testing = true;
        self.voice.start(&spoken, 0, &p)
    }

    pub fn preview_tick(&mut self, ctx: &Context) -> io::Result<()> {
        if self.testing {
            self.testing = self.voice.busy()?;
            if self.testing {
                ctx.request_repaint_after(Duration::from_millis(45));
            }
        }
        Ok(())
    }

    pub fn pause(&mut self) {
        if self.playing {
            self.voice.stop();
            self.playing = false;
            self.waiting = None;
        }
    }

    pub fn start(&mut self, ctx: &Context, body: &str, at: usize) {
        self.stop();
        self.config = Prefs::restore(ctx);
        let start = cursor::anchor(body, at);
        self.range = start..start;
        self.playing = true;
        ctx.request_repaint();
    }

    pub fn tick(
        &mut self,
        ctx: &Context,
        body: &str,
        script: &Script,
        cast: &Cast,
    ) -> io::Result<Option<usize>> {
        if !self.playing {
            return Ok(None);
        }
        ctx.request_repaint_after(Duration::from_millis(45));
        if self.voice.busy()? {
            return Ok(None);
        }
        let Some((span, name)) = next(body, self.range.end, script, cast) else {
            self.stop();
            return Ok(None);
        };
        if !self.name.is_empty() && self.name != name && cast.enabled && cast.gap_ms > 0 {
            let since = self.waiting.get_or_insert_with(Instant::now);
            if since.elapsed() < Duration::from_millis(cast.gap_ms.min(1500).into()) {
                return Ok(None);
            }
        }
        self.waiting = None;
        let (p, spoken) = profile(
            &self.config,
            cast,
            if cast.enabled { name } else { AUTHOR },
            &body[span.clone()],
        );
        if spoken.chars().any(|c| c.is_alphanumeric()) {
            self.voice.start(&spoken, span.end, &p)?;
            self.name = name.to_owned();
        }
        self.range = span;
        Ok(Some(self.range.start))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spoken_turns_keep_narrator_and_utf8_positions() {
        let body = "Снег.\nПойдём, — сказала Ира. Да!";
        let mut cast = Cast {
            enabled: true,
            ..Default::default()
        };
        let from = body.find("Пойдём").unwrap();
        cast.assign(body, from..from + "Пойдём,".len(), Some("Ира".into()))
            .unwrap();
        let script = Script::parse(body, &cast);
        let mut cursor = 0;
        let mut turns = vec![];
        while let Some((span, speaker)) = next(body, cursor, &script, &cast) {
            assert!(span.end > cursor);
            cursor = span.end;
            turns.push((speaker, &body[span]));
        }
        assert_eq!(turns[0], (AUTHOR, "Снег."));
        assert_eq!(turns[1], ("Ира", "Пойдём,"));
        assert_eq!(turns[2].0, AUTHOR);
        assert_eq!(cursor, body.len());
        cast.enabled = false;
        assert_eq!(next(body, from, &script, &cast).unwrap().1, AUTHOR);
    }

    #[test]
    fn role_preferences_do_not_mutate_base_or_source_text() {
        let mut cast = Cast::default();
        let r = cast.roles.entry("Ира".into()).or_default();
        r.voice = "Test".into();
        r.rate = 50;
        r.pitch = -4;
        r.dictionary.push(("рф".into(), "Россия".into()));
        let base = Prefs::default();
        let (p, text) = profile(&base, &cast, "Ира", "РФ");
        assert_eq!(p.narration_voice_id, "Test");
        assert!(p.narration_rate > 1. && p.narration_pitch < 1.);
        assert_eq!(text, "Россия");
        assert_eq!(base, Prefs::default());
    }
}
