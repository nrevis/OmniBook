//! All positions refer to the unmodified UTF-8 document, including the
//! words in the pause strip. Avoid indexing the entire book on entry.
use super::settings::{Mode, Pacing, Prefs};
use omni_book_core::byte_boundary;
use std::ops::Range;

const LIMIT: usize = 512;

pub(super) fn token(body: &str, from: usize) -> Option<Range<usize>> {
    let tail = body[byte_boundary(body, from)..].trim_start();
    if tail.is_empty() {
        return None;
    }
    let start = body.len() - tail.len();
    let part = &tail[..byte_boundary(tail, LIMIT)];
    Some(start..start + part.find(char::is_whitespace).unwrap_or(part.len()))
}

pub(super) fn before(body: &str, from: usize) -> usize {
    let head = body[..byte_boundary(body, from)].trim_end();
    let start = byte_boundary(head, head.len().saturating_sub(LIMIT));
    head[start..]
        .rsplit_once(char::is_whitespace)
        .map_or(start, |(_, word)| head.len() - word.len())
}

pub(super) fn anchor(body: &str, from: usize) -> usize {
    let from = byte_boundary(body, from);
    if body[from..].starts_with(char::is_whitespace) || from == body.len() {
        return token(body, from).map_or_else(|| before(body, from), |r| r.start);
    }
    if body[..from].ends_with(char::is_whitespace) {
        from
    } else {
        before(body, from)
    }
}

fn lexical(word: &str) -> &str {
    word.trim_matches(|c| "“”«»()[]{}’'\",;:.!?…—–".contains(c))
}

fn ending(word: &str) -> &str {
    word.trim_end_matches(|c| "”’»)]}'\"".contains(c))
}

fn terminal(word: &str) -> bool {
    let core = ending(word);
    if core.ends_with(['!', '?', '…']) {
        return true;
    }
    if !core.ends_with('.') {
        return false;
    }
    if core.ends_with("...") {
        return true;
    }
    let bare = core.trim_end_matches('.');
    if bare.chars().count() == 1 && bare.starts_with(char::is_uppercase)
        || bare.contains('.') && bare.contains(char::is_numeric)
    {
        return false;
    }
    !matches!(
        bare.to_lowercase().as_str(),
        "т.д"
            | "т.п"
            | "т.е"
            | "т.к"
            | "и.т.д"
            | "и.т.п"
            | "г"
            | "гг"
            | "стр"
            | "рис"
            | "табл"
            | "см"
            | "им"
            | "ул"
            | "д"
            | "кв"
            | "корп"
            | "ред"
            | "пер"
            | "ок"
            | "проф"
            | "доц"
            | "акад"
            | "тов"
            | "г-н"
            | "г-жа"
    )
}

fn clause(word: &str) -> bool {
    ending(word).ends_with([',', ';', ':', '—', '–', '-'])
}

fn glue(word: &str) -> bool {
    matches!(
        lexical(word).to_lowercase().as_str(),
        "а" | "без"
            | "в"
            | "во"
            | "для"
            | "до"
            | "за"
            | "и"
            | "из"
            | "к"
            | "как"
            | "ко"
            | "на"
            | "не"
            | "ни"
            | "но"
            | "о"
            | "об"
            | "от"
            | "по"
            | "при"
            | "с"
            | "со"
            | "у"
            | "что"
            | "чтобы"
            | "если"
            | "когда"
            | "или"
    )
}

fn newline(body: &str, pos: usize) -> bool {
    body[pos..]
        .chars()
        .take_while(|c| c.is_whitespace())
        .any(|c| c == '\n')
}

pub(super) fn sentence_start(body: &str, pos: usize) -> usize {
    let mut at = byte_boundary(body, pos);
    while at > 0 {
        let start = before(body, at);
        let last = &body[start..at];
        if terminal(last.trim_end()) || last.contains('\n') {
            break;
        }
        at = start;
    }
    at
}

pub(super) fn sentence_end(body: &str, pos: usize) -> usize {
    let mut cursor = pos;
    while let Some(r) = token(body, cursor) {
        cursor = r.end;
        if terminal(&body[r]) || newline(body, cursor) {
            break;
        }
    }
    cursor
}

/// Return the central word and the offset (in chars) of its recognition point.
pub(super) fn pivot(words: &[&str]) -> (usize, usize) {
    let lengths: Vec<_> = words.iter().map(|w| w.chars().count()).collect();
    let mid = lengths.iter().sum::<usize>() + words.len() - 1;
    let mut x = 0;
    let index = lengths
        .iter()
        .enumerate()
        .min_by_key(|(i, len)| {
            let d = (2 * x + **len).abs_diff(mid);
            x += **len + 1;
            if words[*i].contains(char::is_alphanumeric) {
                d
            } else {
                usize::MAX
            }
        })
        .map_or(0, |(i, _)| i);
    let word = words[index];
    let trimmed = lexical(word);
    let opening = word.find(trimmed).unwrap_or(0);
    let at = match trimmed.chars().count() {
        0..=1 => 0,
        2..=5 => 1,
        6..=9 => 2,
        10..=13 => 3,
        _ => 4,
    };
    (index, word[..opening].chars().count() + at)
}

fn count(body: &str, pos: usize, p: &Prefs) -> usize {
    let base = match p.mode {
        Mode::Rsvp => return 1,
        Mode::Phrase => p.words_per_fixation.max(2),
        Mode::Focus => p.words_per_fixation.max(3),
    } as usize;
    if !p.adaptive_chunk_size {
        return base;
    }
    let mut offset = pos;
    let mut total = 0;
    let mut complex = false;
    for _ in 0..base {
        let Some(r) = token(body, offset) else {
            return base;
        };
        offset = r.end;
        let s = lexical(&body[r]);
        let len = s.chars().count();
        complex |= len >= 13
            || s.contains(char::is_numeric)
            || s.contains(['/', '@'])
            || s.starts_with("http");
        total += len;
    }
    let deep = p.pacing_mode == Pacing::Deep;
    let average = total as f32 / base as f32;
    let mut target = base;
    if complex || average >= if deep { 7. } else { 8.5 } {
        target -= 1;
    }
    if deep && average >= 10. {
        target -= 1;
    }
    if !deep && !complex && average <= 4.2 && token(body, offset).is_some() {
        target += 1;
    }
    target.clamp(2, 7)
}

/// Keep a dialogue dash or a Markdown heading marker with the first
/// word. Never borrow the start of the next paragraph for it.
pub(super) fn word(body: &str, pos: usize) -> Option<Range<usize>> {
    let mut s = token(body, pos)?;
    let prefix = &body[s.clone()];
    let heading = prefix.len() <= 6 && prefix.bytes().all(|b| b == b'#') && {
        let before = &body[..s.start];
        let line = before.trim_end_matches(' ');
        before.len() - line.len() <= 3 && (line.is_empty() || line.ends_with('\n'))
    };
    if (heading || matches!(prefix, "—" | "–" | "-" | "«" | "“" | "„")) && !newline(body, s.end)
    {
        if let Some(next) = token(body, s.end) {
            s.end = next.end;
        }
    }
    Some(s)
}

pub(super) fn chunk(body: &str, pos: usize, p: &Prefs) -> Range<usize> {
    let Some(mut out) = word(body, pos) else {
        return body.len()..body.len();
    };
    let target = count(body, out.start, p);
    let mut n = 1;
    let mut start = out.start;
    while n < 7 && target > 1 && !newline(body, out.end) {
        let s = &body[start..out.end];
        if p.smart_chunking && (terminal(s) || clause(s) && (n >= 2 || target <= 2)) {
            break;
        }
        if n >= target && !(n == target && p.smart_chunking && glue(s)) {
            break;
        }
        let Some(next) = token(body, out.end) else {
            break;
        };
        start = next.start;
        out.end = next.end;
        n += 1;
    }
    out
}

pub(super) fn effective(p: &Prefs, elapsed: f64) -> f32 {
    let target = p.wpm as f32;
    if !p.gradual_acceleration {
        return target;
    }
    let t = (elapsed as f32 / p.acceleration_seconds as f32).clamp(0., 1.);
    let start = p.acceleration_start_percent as f32 * 0.01;
    (target * (start + (1. - start) * t * t * (3. - 2. * t))).clamp(60., target)
}

pub(super) fn delay(body: &str, part: Range<usize>, p: &Prefs, wpm: f32) -> f64 {
    let per = 60000. / wpm;
    let phrase = &body[part.clone()];
    if p.pacing_mode == Pacing::Constant {
        return f64::from((per * phrase.split_whitespace().count() as f32).clamp(25., 3000.))
            / 1000.;
    }
    let deep = p.pacing_mode == Pacing::Deep;
    let complexity = if deep { 1.30 } else { 1. };
    let mut units = 0.;
    let mut last = "";
    for word in phrase.split_whitespace() {
        last = word;
        let s = lexical(word);
        let len = s.chars().count();
        let slow = match len {
            0..=7 => 0.,
            8..=11 => 0.45,
            12..=16 => 0.90,
            _ => 1.35,
        };
        let mut extra = p.long_word_slowdown_percent as f32 * 0.01 * slow;
        if s.contains(char::is_numeric) {
            extra += 0.1;
        }
        if len >= 3 && s.chars().filter(|c| c.is_uppercase()).count() >= len * 2 / 3 {
            extra += 0.08;
        }
        if s.contains(['/', '@']) || s.starts_with("http") {
            extra += 0.16;
        }
        if s.chars()
            .any(|c| !c.is_alphanumeric() && !matches!(c, '-' | '–' | '—'))
        {
            extra += 0.04;
        }
        units += if len <= 3 { 0.92 } else { 1. } + extra * complexity;
    }
    let mut extra = 0.;
    if p.micro_pauses_enabled {
        let suffix = ending(last);
        if terminal(last) {
            extra += p.sentence_pause_ms as f32
                * if suffix.ends_with(['!', '?']) {
                    1.1
                } else if suffix.ends_with('…') {
                    1.25
                } else {
                    1.
                };
            if p.adaptive_sentence_pause {
                let prior = body[..part.end]
                    .split_whitespace()
                    .rev()
                    .take(36)
                    .skip(1)
                    .take_while(|s| !terminal(s))
                    .count();
                extra += p.sentence_length_bonus_ms as f32 * prior.saturating_sub(9) as f32 / 26.;
            }
        } else if clause(last) {
            extra += p.clause_pause_ms as f32
                * if suffix.ends_with([';', ':']) {
                    1.25
                } else if suffix.ends_with(',') {
                    1.
                } else {
                    0.8
                };
        }
    }
    if p.paragraph_pause && newline(body, part.end) {
        extra += p.paragraph_pause_ms as f32;
    }
    f64::from((per * units + extra * if deep { 1.28 } else { 1. }).clamp(25., 4500.)) / 1000.
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn russian_clauses_abbreviations_and_phrases() {
        let text = "А. Пушкин в театре.  Число 3.14. Потом…» Далее";
        let p = Prefs {
            mode: Mode::Phrase,
            words_per_fixation: 3,
            adaptive_chunk_size: false,
            ..Prefs::default()
        };
        assert_eq!(&text[chunk(text, 0, &p)], "А. Пушкин в театре.");
        let start = anchor(text, text.find("Число").unwrap() + 1);
        assert_eq!(
            &text[start..sentence_end(text, start)],
            "Число 3.14. Потом…»"
        );
        assert_eq!(sentence_start(text, text.find("Потом").unwrap()), start);
        assert_eq!(pivot(&["«привет!»"]), (0, 3));
    }
    #[test]
    fn preserve_offsets_in_long_text_with_multibyte_tokens() {
        let s = format!("  🌱 со мной.\n  {}  Ещё раз.  ", "р".repeat(9000));
        for mode in [Mode::Rsvp, Mode::Phrase, Mode::Focus] {
            let p = Prefs {
                mode,
                ..Prefs::default()
            };
            let mut at = 0;
            let mut all = String::new();
            while at < s.len() {
                let next = chunk(&s, at, &p);
                assert!(next.end > at);
                all.extend(s[next.clone()].split_whitespace());
                at = next.end;
            }
            assert_eq!(all, s.split_whitespace().collect::<String>());
        }
    }
    #[test]
    fn timing_respects_fixed_semantic_and_deep_modes() {
        let s = "замечательное!\n";
        let mut p = Prefs {
            wpm: 600,
            ..Prefs::default()
        };
        assert_eq!(effective(&p, 0.).round(), 432.);
        assert_eq!(effective(&p, 10.), 600.);
        let measure = |p: &Prefs| delay(s, 0..s.len() - 1, p, 600.);
        let usual = measure(&p);
        p.pacing_mode = Pacing::Deep;
        assert!(measure(&p) > usual);
        p.pacing_mode = Pacing::Constant;
        assert!((measure(&p) - 0.1).abs() < 0.001);
    }
}
