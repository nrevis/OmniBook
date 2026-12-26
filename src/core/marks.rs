use std::borrow::Cow;

const MARK_OPEN: char = '\u{E200}';
const MARK_CLOSE: char = '\u{E201}';
const MARK_SEP: char = '\u{E202}';

/// The text with ChatGPT's private-use marks taken out: citations and file
/// references vanish, an entity (`entity["company","OpenAI"]`) leaves its
/// name. Text without marks is returned as it is, without a copy.
pub fn clean_chat_marks(text: &str) -> Cow<'_, str> {
    if !text.contains(MARK_OPEN) && !text.contains(MARK_SEP) && !text.contains(MARK_CLOSE) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(MARK_OPEN) {
        out.push_str(&rest[..at]);
        let inner_start = at + MARK_OPEN.len_utf8();
        let Some(len) = rest[inner_start..].find(MARK_CLOSE) else {
            // An unclosed mark: drop only the mark itself.
            rest = &rest[inner_start..];
            continue;
        };
        let inner = &rest[inner_start..inner_start + len];
        out.push_str(&entity_name(inner).unwrap_or_default());
        rest = &rest[inner_start + len + MARK_CLOSE.len_utf8()..];
        // `текст \u{E200}cite…\u{E201}.` leaves no blank before the full stop,
        // and `слово. \u{E200}cite…\u{E201} Слово` no two blanks in a row.
        if out.ends_with(' ') && rest.starts_with(['.', ',', ';', ':', ')', '!', '?', ' ']) {
            out.pop();
        }
    }
    out.push_str(rest);
    // Stray separators and closers of a broken mark never show.
    out.retain(|ch| ch != MARK_SEP && ch != MARK_CLOSE);
    Cow::Owned(out)
}

/// `entity` + `["kind","Name",…]`: the name, the last quoted piece.
fn entity_name(inner: &str) -> Option<String> {
    let mut parts = inner.split(MARK_SEP);
    if parts.next()? != "entity" {
        return None;
    }
    let data = parts.next()?;
    data.split('"').rfind(|piece| !piece.trim().is_empty() && !matches!(piece.trim(), "[" | "]" | ",")).map(str::to_owned)
}
