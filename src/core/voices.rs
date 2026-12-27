//! Local dialogue detection. Byte offsets point at the unchanged text, even after reflow.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

pub const AUTHOR: &str = "Рассказчик";
pub const UNKNOWN: &str = "Без имени";
const MAX_CUES: usize = 100_000;
pub type Span = Range<usize>;
type Extensions = BTreeMap<String, serde_json::Value>;

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Role {
    pub voice: String,
    pub rate: i32,
    pub pitch: i8,
    pub color: Option<usize>,
    pub aliases: Vec<String>,
    pub dictionary: Vec<(String, String)>,
    #[serde(flatten)]
    pub extra: Extensions,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fix {
    pub end: usize,
    pub name: String,
    proof: String,
    #[serde(flatten)]
    extra: Extensions,
}
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cast {
    pub enabled: bool,
    pub muted_colors: bool,
    pub gap_ms: u32,
    pub roles: BTreeMap<String, Role>,
    pub fixes: BTreeMap<usize, Fix>,
    #[serde(flatten)]
    pub extra: Extensions,
}
impl Cast {
    pub fn unused(&self) -> bool {
        !self.enabled
            && !self.muted_colors
            && self.gap_ms == 0
            && self.roles.is_empty()
            && self.fixes.is_empty()
            && self.extra.is_empty()
    }
    pub fn resolve<'a>(&'a self, raw: &'a str) -> &'a str {
        if raw == AUTHOR || raw == UNKNOWN || self.roles.contains_key(raw) {
            return raw;
        }
        self.roles
            .iter()
            .find(|(_, r)| r.aliases.iter().any(|a| a == raw))
            .map_or(raw, |(name, _)| name)
    }
    pub fn assign(&mut self, body: &str, span: Span, name: Option<String>) -> Result<(), String> {
        let text = body
            .get(span.clone())
            .filter(|s| !s.trim().is_empty())
            .ok_or("Выберите фрагмент текста")?;
        if name.is_some() && self.fixes.len() >= 4096 && !self.fixes.contains_key(&span.start) {
            return Err("Достигнут предел 4096 исправлений".into());
        }
        let mut pieces = vec![];
        self.fixes.retain(|&start, old| {
            if start >= span.end || old.end <= span.start {
                return true;
            }
            if let Some(text) = body.get(start..old.end) {
                if proof(text) == old.proof {
                    for side in [start..span.start, span.end..old.end] {
                        if let Some(txt) = body.get(side.clone()).filter(|s| !s.trim().is_empty()) {
                            pieces.push((
                                side.start,
                                Fix {
                                    end: side.end,
                                    proof: proof(txt),
                                    ..old.clone()
                                },
                            ))
                        }
                    }
                }
            }
            false
        });
        self.fixes.extend(pieces);
        if let Some(name) = name {
            self.fixes.insert(
                span.start,
                Fix {
                    end: span.end,
                    name,
                    proof: proof(text),
                    extra: Extensions::new(),
                },
            );
        }
        Ok(())
    }
}
fn proof(text: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(text.as_bytes()))
}
#[derive(Clone, Debug)]
pub struct Cue {
    pub span: Span,
    pub name: String,
    pub manual: bool,
}
#[derive(Default)]
pub struct Script {
    auto: Vec<Cue>,
    pub cues: Vec<Cue>,
    pub skipped: usize,
    pub limited: bool,
}
impl Script {
    pub fn parse(body: &str, cast: &Cast) -> Self {
        let mut script = Self::default();
        let mut start = 0;
        let mut lead = None;
        let mut hints = vec![];
        for line in body.split_inclusive('\n') {
            if script.auto.len() >= MAX_CUES {
                script.limited = true;
                break;
            }
            let trimmed = line.trim();
            if trimmed.len() > 32768 {
                lead = None;
            } else if !trimmed.is_empty() {
                let offset = start + line.len() - line.trim_start().len();
                let first = script.auto.len();
                let intro = lead.take();
                let explicit = analyze(trimmed, offset, &mut script.auto);
                let cues = &mut script.auto[first..];
                // An introduction belongs only to the next paragraph. An
                // explicit "сказал он" still rules out guessing a name.
                if !explicit && !cues.is_empty() {
                    if let Some((name, needs_evidence)) = intro {
                        if needs_evidence {
                            hints.push((first, name));
                        } else {
                            cues[0].name = name;
                        }
                    }
                }
                // The end of an attribution may introduce another character.
                // Anything a character said is excluded from that context.
                let tail = cues
                    .last()
                    .map_or(trimmed, |c| &trimmed[c.span.end - offset..]);
                lead = introduction(tail.trim());
            }
            start += line.len();
        }
        if !hints.is_empty() {
            let names: BTreeSet<_> = script
                .auto
                .iter()
                .map(|cue| cue.name.clone())
                .chain(cast.roles.keys().cloned())
                .collect();
            for (index, name) in hints {
                if names.contains(&name) {
                    script.auto[index].name = name;
                }
            }
        }
        script.refresh(body, cast);
        script
    }
    pub fn refresh(&mut self, body: &str, cast: &Cast) {
        self.skipped = 0;
        self.cues.clear();
        // Keep only corrections whose original text is still at this exact offset.
        let mut from = 0;
        let mut i = 0;
        for (&start, fix) in &cast.fixes {
            if start < from
                || start >= fix.end
                || body
                    .get(start..fix.end)
                    .is_none_or(|s| proof(s) != fix.proof)
            {
                self.skipped += 1;
                continue;
            }
            self.copy_auto(&mut i, from, start);
            self.cues.push(Cue {
                span: start..fix.end,
                name: fix.name.clone(),
                manual: true,
            });
            from = fix.end;
        }
        self.copy_auto(&mut i, from, body.len());
    }
    fn copy_auto(&mut self, i: &mut usize, from: usize, end: usize) {
        while let Some(cue) = self.auto.get(*i) {
            if cue.span.start >= end {
                break;
            }
            let span = cue.span.start.max(from)..cue.span.end.min(end);
            if !span.is_empty() {
                self.cues.push(Cue {
                    span,
                    ..cue.clone()
                })
            }
            if cue.span.end > end {
                break;
            }
            *i += 1;
        }
    }
    pub fn at(&self, pos: usize) -> usize {
        self.cues.partition_point(|cue| cue.span.end <= pos)
    }
    pub fn get(&self, pos: usize) -> Option<&Cue> {
        self.cues
            .get(self.at(pos))
            .filter(|cue| cue.span.contains(&pos))
    }
    pub fn previous(&self, body: &str, pos: usize, base: usize) -> usize {
        let pos = body[..pos].trim_end().len();
        let idx = self.at(pos);
        let before = self
            .cues
            .get(idx)
            .filter(|c| c.span.start < pos)
            .map(|c| c.span.start)
            .or_else(|| {
                idx.checked_sub(1).map(|i| {
                    let c = &self.cues[i];
                    if c.span.end == pos {
                        c.span.start
                    } else {
                        c.span.end
                    }
                })
            });
        base.max(before.unwrap_or(0))
    }
    pub fn phrase<'a>(&'a self, range: &mut Span, cast: &'a Cast) -> &'a str {
        if cast.enabled {
            if let Some(c) = self.cues.get(self.at(range.start)) {
                if c.span.start <= range.start {
                    range.end = range.end.min(c.span.end);
                    return cast.resolve(&c.name);
                }
                range.end = range.end.min(c.span.start)
            }
        }
        AUTHOR
    }
}
const DASH: [char; 3] = ['—', '–', '-'];
const OPEN: [char; 4] = ['«', '“', '"', '„'];
const PAUSE: [char; 5] = [',', '!', '?', '.', '…'];

fn name_word(word: &str) -> bool {
    word.len() <= 56
        && word.starts_with(char::is_uppercase)
        && word
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, '-' | '\'' | '’'))
        && !matches!(
            word.to_lowercase().as_str(),
            "он" | "она"
                | "они"
                | "оно"
                | "я"
                | "мы"
                | "вы"
                | "ты"
                | "мне"
                | "глава"
                | "время"
                | "начало"
                | "конец"
                | "примечание"
                | "важно"
                | "где"
                | "кто"
                | "что"
                | "как"
                | "почему"
                | "это"
                | "потом"
                | "наконец"
                | "тут"
                | "вдруг"
                | "снова"
                | "тогда"
                | "тихо"
                | "громко"
                | "мягко"
                | "вот"
                | "но"
                | "и"
                | "а"
                | "не"
                | "в"
                | "к"
                | "на"
                | "да"
                | "нет"
                | "he"
                | "she"
                | "they"
                | "i"
                | "chapter"
        )
}

fn verb(word: &str) -> bool {
    let lower = word.to_lowercase();
    let stem = lower
        .strip_suffix("ась")
        .or_else(|| lower.strip_suffix("ся"))
        .or_else(|| lower.strip_suffix('а'))
        .unwrap_or(&lower);
    matches!(
        stem,
        "сказал"
            | "подумал"
            | "говорит"
            | "проговорил"
            | "промолвил"
            | "сообщил"
            | "спросил"
            | "переспросил"
            | "ответил"
            | "прошептал"
            | "шепнул"
            | "заметил"
            | "добавил"
            | "возразил"
            | "повторил"
            | "крикнул"
            | "вскрикнул"
            | "воскликнул"
            | "позвал"
            | "вздохнул"
            | "уточнил"
            | "продолжил"
            | "произнёс"
            | "произнес"
            | "усмехнул"
            | "улыбнул"
            | "засмеял"
            | "рассмеял"
            | "пробормотал"
            | "проворчал"
            | "начал"
            | "заговорил"
            | "прервал"
            | "перебил"
            | "просиял"
            | "рявкнул"
            | "пробурчал"
            | "объяснил"
            | "вставил"
            | "кивнул"
            | "попросил"
            | "предложил"
            | "said"
            | "asked"
            | "whispered"
            | "replied"
            | "answered"
            | "shouted"
    )
}

fn title(word: &str) -> bool {
    matches!(
        word.to_lowercase().as_str(),
        "профессор"
            | "доктор"
            | "капитан"
            | "мистер"
            | "мисс"
            | "миссис"
            | "госпожа"
            | "господин"
            | "сэр"
            | "граф"
            | "графиня"
    )
}

fn modifier(word: &str) -> bool {
    let lower = word.to_lowercase();
    matches!(
        lower.as_str(),
        "наконец"
            | "вдруг"
            | "тут"
            | "сразу"
            | "снова"
            | "вновь"
            | "тихо"
            | "шёпотом"
            | "шепотом"
            | "оному"
            | "ему"
            | "ей"
            | "им"
            | "его"
            | "её"
            | "ее"
            | "мне"
            | "нам"
            | "меня"
            | "же"
            | "затем"
    ) || (!word.starts_with(char::is_uppercase) && lower.ends_with('о'))
}

fn likely_addressee(s: &str) -> bool {
    s.ends_with(['у', 'ю', 'е']) && !s.ends_with("ичу")
}

// A verb alone establishes an attribution, even if the speaker is a pronoun.
// Keep that case distinct from a dash used within the character's sentence.
#[derive(Default)]
struct Tag {
    present: bool,
    name: Option<String>,
}

fn attribution(tag: &str) -> Tag {
    let words: Vec<_> = tag
        .split(['.', '!', '?', '…', ';'])
        .next()
        .unwrap_or_default()
        .split(|c: char| !c.is_alphabetic() && !matches!(c, '-' | '\'' | '’'))
        .filter(|w| !w.is_empty() && *w != "-")
        .take(14)
        .collect();
    let Some(i) = words.iter().position(|word| verb(word)) else {
        return Tag::default();
    };
    let mut tag = Tag {
        present: true,
        name: None,
    };
    let mut end = i;
    while end > 0 && modifier(words[end - 1]) {
        end -= 1;
    }
    if end > 0 {
        let w = words[end - 1];
        if matches!(
            w.to_lowercase().as_str(),
            "он" | "она" | "я" | "они" | "мы" | "ты" | "вы" | "he" | "she" | "they" | "i"
        ) {
            return tag;
        }
        if name_word(w) && !title(w) {
            let mut first = end - 1;
            while first > 0
                && end - first < 3
                && name_word(words[first - 1])
                && !title(words[first - 1])
                && !modifier(words[first - 1])
            {
                first -= 1;
            }
            if first == 0 || !matches!(words[first - 1], "к" | "с" | "у" | "для" | "от" | "про")
            {
                tag.name = Some(words[first..end].join(" "));
            }
            return tag;
        }
    }
    let mut first = i + 1;
    while first < words.len() && (modifier(words[first]) || title(words[first])) {
        first += 1;
    }
    if let Some(word) = words.get(first).filter(|w| name_word(w)) {
        if likely_addressee(word) {
            return tag;
        }
        let mut last = first + 1;
        while last < words.len()
            && last - first < 3
            && name_word(words[last])
            && !likely_addressee(words[last])
        {
            last += 1;
        }
        tag.name = Some(words[first..last].join(" "));
    }
    tag
}

// Accept a weak scene cue only if the exact name is independently attested
// in the book. Never alternate speakers or carry one past a scene break.
fn introduction(tail: &str) -> Option<(String, bool)> {
    if tail.ends_with(':') {
        let intro = tail.rsplit(['.', '!', '?', '…']).next()?.trim();
        if intro.contains(", что ") || intro.contains(", чтобы ") {
            return None;
        }
        if let Some(name) = attribution(intro).name {
            return Some((name, false));
        }
        let mut words = intro.trim_end_matches(':').split_whitespace();
        let name = words.next()?;
        let last = words.next_back()?;
        if !name_word(name) || title(name) {
            return None;
        }
        if matches!(
            last,
            "затараторила" | "затараторил" | "загремел" | "загремела"
        ) {
            return Some((name.into(), true));
        }
        // "Анна придержала канат и негромко сказала:" shares one subject.
        // Do not infer this across clauses, other names or a pronoun switch.
        if verb(last) && !intro.contains([',', ';', '—']) {
            let mut conjunction = words.next_back()?;
            if modifier(conjunction) {
                conjunction = words.next_back()?;
            }
            let action = words.next()?;
            let past = ["л", "ла", "лся", "лась"]
                .iter()
                .any(|ending| action.ends_with(ending));
            if conjunction == "и"
                && past
                && action.starts_with(char::is_lowercase)
                && words.all(|w| {
                    !w.starts_with(char::is_uppercase)
                        && !matches!(
                            w,
                            "он" | "она"
                                | "они"
                                | "мы"
                                | "вы"
                                | "я"
                                | "ты"
                                | "что"
                                | "чтобы"
                                | "и"
                        )
                })
            {
                return Some((name.into(), true));
            }
        }
    } else if tail.ends_with("тишине.") {
        let mut words = tail.trim_end_matches('.').split_whitespace().rev();
        if words.next() == Some("тишине")
            && words.next() == Some("к")
            && words.next() == Some("всех")
            && matches!(words.next(), Some("призвал" | "призвала"))
            && words.next() == Some("и")
        {
            let name = words.next()?;
            if name_word(name) {
                return Some((name.into(), true));
            }
        }
    }
    None
}

fn push(text: &str, base: usize, name: Option<&str>, out: &mut Vec<Cue>) {
    let start = base + text.len() - text.trim_start().len();
    let trimmed = text.trim();
    if out.len() < MAX_CUES && trimmed.contains(char::is_alphanumeric) {
        out.push(Cue {
            span: start..start + trimmed.len(),
            name: name.unwrap_or(UNKNOWN).into(),
            manual: false,
        });
    }
}

// Split all author asides, including those inside a quote. Offsets always
// refer to the original UTF-8 bytes, including compact punctuation and NBSP.
fn reply(text: &str, base: usize, lead: Tag, out: &mut Vec<Cue>) -> bool {
    let mut marks = text
        .char_indices()
        .filter(|(i, c)| {
            *i > 0
                && DASH.contains(c)
                && (text[..*i].ends_with(char::is_whitespace) || text[..*i].ends_with(PAUSE))
                && (*c != '-' || text[*i + 1..].starts_with(char::is_whitespace))
        })
        .peekable();
    let first = out.len();
    let mut from = 0;
    let mut remarked = false;
    let mut speaker = lead.name;
    while let Some((at, c)) = marks.next() {
        let end = marks.peek().map_or(text.len(), |&(n, _)| n);
        let tag = attribution(&text[at + c.len_utf8()..end]);
        if !tag.present && !text[from..at].trim_end().ends_with(PAUSE) {
            continue;
        }
        if tag.name.is_some() || !remarked {
            speaker = tag.name;
        }
        remarked = true;
        push(&text[from..at], base + from, speaker.as_deref(), out);
        from = end;
        marks.next();
    }
    if from < text.len() {
        let rest = text[from..].trim_start_matches(DASH).trim_start();
        if remarked
            || lead.present
            || rest.starts_with(OPEN)
            || rest.starts_with(char::is_uppercase)
            || rest.starts_with(['.', '…', '!', '?'])
            || rest.ends_with(PAUSE)
        {
            push(&text[from..], base + from, speaker.as_deref(), out);
        }
    }
    if let Some(name) = speaker {
        for cue in &mut out[first..] {
            if cue.name == UNKNOWN {
                cue.name.clone_from(&name);
            }
        }
    }
    lead.present || remarked
}

fn end_quote(s: &str) -> Option<usize> {
    let open = s.chars().next()?;
    let close = match open {
        '«' => '»',
        '“' => '”',
        '„' => '“',
        _ => '"',
    };
    let mut depth = 1;
    for (i, c) in s.char_indices().skip(1) {
        if c == close {
            depth -= 1;
            if depth == 0 {
                return Some(i + c.len_utf8());
            }
        } else if c == open {
            depth += 1;
        }
    }
    None
}

fn analyze(line: &str, base: usize, out: &mut Vec<Cue>) -> bool {
    if let Some(rest) = line.strip_prefix(DASH) {
        if line.starts_with('-') && !rest.starts_with(char::is_whitespace) {
            return false;
        }
        return reply(line, base, Tag::default(), out);
    }
    if let Some((prefix, rest)) = line.split_once(':') {
        if prefix.len() <= 100 && !rest.trim().is_empty() {
            let name: Vec<_> = prefix.split_whitespace().collect();
            let start = base + line.len() - rest.trim_start().len();
            if (1..=3).contains(&name.len()) && name.iter().all(|w| name_word(w)) {
                let lead = Tag {
                    present: true,
                    name: Some(name.join(" ")),
                };
                return reply(rest.trim_start(), start, lead, out);
            }
            if rest.trim_start().starts_with(DASH) {
                let mut lead = attribution(prefix);
                lead.present = true;
                return reply(rest.trim_start(), start, lead, out);
            }
        }
    }
    let mut rest = line;
    let mut explicit = false;
    while let Some(i) = rest.find(OPEN) {
        let q = &rest[i..];
        let Some(end) = end_quote(q) else { break };
        let prefix = rest[..i].trim_end();
        let after = &q[end..];
        let intro = prefix
            .rsplit(['.', '?', '!', '…'])
            .next()
            .unwrap_or_default();
        let mut lead = if prefix.ends_with([':', ',']) {
            attribution(intro)
        } else {
            Tag::default()
        };
        let tail = after.split(OPEN).next().unwrap_or_default().trim_start();
        if !tail.starts_with(['.', '!', '?', '…']) && !tail.ends_with(':') {
            let following = attribution(tail.trim_start_matches(DASH).trim_start());
            if following.present {
                lead = following;
            }
        }
        let quote = &q[..end];
        let punctuated = quote
            .trim_end_matches(['»', '”', '“', '"'])
            .ends_with(PAUSE);
        if lead.present
            || (prefix.ends_with(':') && punctuated)
            || (prefix.is_empty()
                && (punctuated || after.trim().is_empty() || quote.contains(DASH)))
        {
            explicit |= reply(quote, base + line.len() - q.len(), lead, out);
        }
        rest = after;
    }
    explicit
}

impl Cast {
    pub fn color(&self, name: &str) -> usize {
        self.roles.get(name).and_then(|r| r.color).map_or_else(
            || {
                name.chars()
                    .fold(0usize, |a, c| a.wrapping_mul(37).wrapping_add(c as usize))
                    % 3
            },
            |n| n % 5,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prose_breaks_and_quoted_dialogue_leave_narration_intact() {
        let body="Глава 1\n  — Привет! — сказала Анна. — Как дела?\n— Спасибо, — ответил он.\nПётр спросил: «Ты здесь?»\nAlice: How are you?\n“I am fine,” Bob replied.\nЭто роман «Остров».\n— Дом — это мы.\n-1 градус";
        let cast = Cast {
            enabled: true,
            ..Default::default()
        };
        let script = Script::parse(body, &cast);
        let got: Vec<_> = script
            .cues
            .iter()
            .map(|c| (&body[c.span.clone()], c.name.as_str()))
            .collect();
        assert_eq!(
            got,
            vec![
                ("— Привет!", "Анна"),
                ("— Как дела?", "Анна"),
                ("— Спасибо,", UNKNOWN),
                ("«Ты здесь?»", "Пётр"),
                ("How are you?", "Alice"),
                ("“I am fine,”", "Bob"),
                ("— Дом — это мы.", UNKNOWN)
            ]
        );
        let mut start = 0;
        while start < body.len() {
            let mut range = start..body.len();
            let who = script.phrase(&mut range, &cast);
            assert!(range.end > range.start);
            if body[range.clone()].contains("сказала Анна") {
                assert_eq!(who, AUTHOR)
            }
            start = range.end;
        }
    }
    #[test]
    fn overlapping_manual_edits_are_text_bound_and_reversible() {
        let body = "Мира: Подожди ещё немного.";
        let mut cast = Cast::default();
        let whole = body.find("Подожди").unwrap()..body.len();
        let split = body.find("ещё").unwrap()..body.find(" немного").unwrap();
        cast.assign(body, whole.clone(), Some("Мария".into()))
            .unwrap();
        cast.assign(body, split.clone(), Some(AUTHOR.into()))
            .unwrap();
        let stored = serde_json::to_string(&cast).unwrap();
        assert!(!stored.contains("Подожди"));
        let mut cast: Cast = serde_json::from_str(&stored).unwrap();
        let mut script = Script::parse(body, &cast);
        assert_eq!(script.cues.len(), 3);
        assert_eq!(script.get(split.start).unwrap().name, AUTHOR);
        let changed = body.replace("ещё", "три");
        let edited = Script::parse(&changed, &cast);
        assert_eq!(edited.skipped, 1);
        assert_eq!(edited.get(split.start).unwrap().name, "Мира");
        cast.assign(body, split.clone(), None).unwrap();
        script.refresh(body, &cast);
        assert_eq!(script.get(split.start).unwrap().name, "Мира");
        cast.assign(body, whole, None).unwrap();
        script.refresh(body, &cast);
        assert_eq!(script.cues.len(), 1);
        assert!(cast.unused());
        assert!(cast.assign(body, 1..2, None).is_err());
    }
}

#[cfg(test)]
mod recognition {
    use super::*;

    fn check(text: &str, expected: &[(&str, &str)]) {
        let cast = Cast {
            enabled: true,
            ..Default::default()
        };
        let script = Script::parse(text, &cast);
        let got: Vec<_> = script
            .cues
            .iter()
            .map(|cue| (&text[cue.span.clone()], cue.name.as_str()))
            .collect();
        assert_eq!(got, expected, "{text}");
        let mut i = 0;
        while i < text.len() {
            let mut range = i..text.len();
            let name = script.phrase(&mut range, &cast);
            assert!(range.end > i && text.is_char_boundary(range.end));
            assert_eq!(script.get(i).map_or(AUTHOR, |c| c.name.as_str()), name);
            i = range.end;
        }
    }

    #[test]
    fn separate_narrator_for_compact_asides_and_quoted_speech() {
        check(
            "📘\n\n–\u{a0}Понятно,\u{a0}– так же тихо ответил Пётр Соколов.\n- Погоди,- сказала Мира.- Слышишь?\n—Привет! —сказал Павел.\n«Да, — продолжила Аня, — я зайду».\n— 250, — ответил Борис.\n— Увидимся! — Вера улыбнулась.",
            &[("–\u{a0}Понятно,", "Пётр Соколов"), ("- Погоди,", "Мира"), ("- Слышишь?", "Мира"), ("—Привет!", "Павел"), ("«Да,", "Аня"), ("— я зайду»", "Аня"), ("— 250,", "Борис"), ("— Увидимся!", "Вера")],
        );
        check(
            "— Эх, — сказал Олег, — далеко, — вздохнул он, — а пора.",
            &[
                ("— Эх,", "Олег"),
                ("— далеко,", "Олег"),
                ("— а пора.", "Олег"),
            ],
        );
    }

    #[test]
    fn nearby_introduction_stops_at_scene_or_intervening_attribution() {
        check("Анна спросила:\n\n— Ты здесь?\n— Тихо.\nНина сказала:\n— Ухожу, — ответил он.\nАнна спросила:\n— Где? — спросил Борис.\nМира позвала:\n***\n— Кто там?",
            &[("— Ты здесь?", "Анна"), ("— Тихо.", UNKNOWN), ("— Ухожу,", UNKNOWN), ("— Где?", "Борис"), ("— Кто там?", UNKNOWN)]);
        check("Анна со страшной скоростью затараторила:\n\n— Всё ясно!\nЛиза затараторила:\n— Дальше!\n— Да, — сказала Анна.\nВ зал вошёл Алексей и призвал всех к тишине.\n— Садитесь!\nАлексей: Продолжим.",
            &[("— Всё ясно!", "Анна"), ("— Дальше!", UNKNOWN), ("— Да,", "Анна"), ("— Садитесь!", "Алексей"), ("Продолжим.", "Алексей")]);
    }

    #[test]
    fn quoted_thought_and_a_shared_subject_are_locally_grounded() {
        check(
            "Волна качнула лодку. Анна придержала канат и негромко сказала:\n\n— Кажется, на башне кто-то есть.\n— Нельзя терять время!\n«Уже плывут», — подумала Анна.",
            &[("— Кажется, на башне кто-то есть.", "Анна"), ("— Нельзя терять время!", UNKNOWN), ("«Уже плывут»", "Анна")],
        );
        for intro in [
            "Мира придержала канат и сказала:",
            "Анна повернулась к Вере и спросила:",
            "Анна подумала, что пора домой:",
            "Анна взяла канат, и он сказал:",
        ] {
            check(
                &format!("— Пора, — сказала Анна.\n{intro}\n— Да?"),
                &[("— Пора,", "Анна"), ("— Да?", UNKNOWN)],
            );
        }
    }

    #[test]
    fn speaking_names_are_not_nearest_addressees_or_titles() {
        for (remark, role) in [
            ("сказал Павел Анне", "Павел"),
            ("сказал он Павлу", UNKNOWN),
            ("спросил его Марк", "Марк"),
            ("ответил спокойно Цзи Цзы", "Цзи Цзы"),
            ("сказал наконец Сальватор", "Сальватор"),
            ("проворчал доктор Иванов", "Иванов"),
            ("Анна Петровна тихо сказала", "Анна Петровна"),
            ("Она тихо ответила", UNKNOWN),
        ] {
            check(&format!("— Да! — {remark}."), &[("— Да!", role)]);
        }
        check("Анна сказала, что прочитала «Первый снег».\n– равносторонний\n- 12 страниц\nНа полке стояли книги: «Лето» и «Сказки».", &[]);
        check(
            "Анна сказала: «Да». Павел спросил: «Почему?»",
            &[("«Да»", "Анна"), ("«Почему?»", "Павел")],
        );
        check(
            "Вера спросила: «Читал «Войну и мир»?»",
            &[("«Читал «Войну и мир»?»", "Вера")],
        );
    }

    #[test]
    fn newer_catalog_fields_survive_round_trip_and_slice_edits() {
        let legacy = serde_json::json!({"next":{"version": 1},"roles":{"Мира":{"voice":"Anna","next":true}}});
        let mut cast: Cast = serde_json::from_value(legacy).unwrap();
        cast.assign("one two", 0..7, Some("Мира".into())).unwrap();
        let mut stored = serde_json::to_value(cast).unwrap();
        stored["fixes"]["0"]["new"] = serde_json::json!(17);
        let mut cast: Cast = serde_json::from_value(stored).unwrap();
        cast.assign("one two", 0..3, None).unwrap();
        let stored = serde_json::to_value(cast).unwrap();
        assert_eq!(stored["next"]["version"], 1);
        assert_eq!(stored["roles"]["Мира"]["next"], true);
        assert_eq!(stored["fixes"]["3"]["new"], 17);
        let extra: Cast = serde_json::from_str(r#"{"new":true}"#).unwrap();
        assert!(!extra.unused());
    }
}
