use std::ops::Range;

/// Clamp foreign positions (or those saved before a book was updated) down
/// to the preceding scalar boundary, including the end of the document.
pub fn byte_boundary(text: &str, pos: usize) -> usize {
    let mut at = pos.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// Find the nearest exact context on either side, including overlapping
/// occurrences. If it disappeared, retain the previous valid byte offset.
pub fn restore_position(text: &str, pos: usize, context: &str) -> usize {
    let pos = byte_boundary(text, pos);
    if text[pos..].starts_with(context) {
        return pos;
    }
    let end = byte_boundary(text, pos.saturating_add(context.len()));
    let left = text[..end].rfind(context);
    let right = text[pos..].find(context).map(|offset| pos + offset);
    left.into_iter()
        .chain(right)
        .min_by_key(|at| at.abs_diff(pos))
        .unwrap_or(pos)
}

// Lowercase can expand a single scalar (İ). In addition, treat the Greek
// final sigma and the German sharp S as their common search equivalents.
fn folded(c: char) -> impl Iterator<Item = char> {
    let sharp_s = matches!(c, 'ß' | 'ẞ');
    let first = match c {
        'ς' => 'σ',
        'ß' | 'ẞ' => 's',
        _ => c,
    };
    first.to_lowercase().chain(sharp_s.then_some('s'))
}

/// Case-insensitive, non-overlapping hits in source bytes. Stream even a
/// single-line book, stopping at the first `limit` matches. Extra memory is
/// proportional to the query and results, never to the book.
pub fn search(text: &str, query: &str, limit: usize) -> Vec<Range<usize>> {
    let query = query.trim();
    if limit == 0 || query.is_empty() || text.is_empty() {
        return vec![];
    }
    let pattern: Vec<_> = query
        .chars()
        .flat_map(folded)
        .take(text.len().saturating_add(1))
        .collect();
    let n = pattern.len();
    if n > text.len() {
        return vec![];
    }
    // KMP prefix lengths keep repeated prefixes linear even on long lines.
    let mut prefix = vec![0; n];
    for i in 1..n {
        let mut j = prefix[i - 1];
        while j > 0 && pattern[i] != pattern[j] {
            j = prefix[j - 1];
        }
        prefix[i] = j + usize::from(pattern[i] == pattern[j]);
    }
    let mut hits = vec![];
    // Ring of source positions for the last n folded characters. Lowercase
    // offsets cannot be used directly, e.g. İ expands and K shrinks.
    let mut starts = vec![0; n];
    let (mut slot, mut matched) = (0, 0);
    for (at, c) in text.char_indices() {
        for ch in folded(c) {
            starts[slot] = at;
            slot += 1;
            if slot == n {
                slot = 0;
            }
            while matched > 0 && pattern[matched] != ch {
                matched = prefix[matched - 1];
            }
            if pattern[matched] == ch {
                matched += 1;
            }
            if matched == n {
                hits.push(starts[slot]..at + c.len_utf8());
                if hits.len() == limit {
                    return hits;
                }
                matched = 0;
                // A second match inside the same source scalar would overlap.
                break;
            }
        }
    }
    hits
}

/// Sparse checkpoints for UTF-16 clients. Keep the text immutable so a
/// checkpoint always describes the exact string from which it was built.
pub struct TextIndex {
    text: String,
    offsets: Vec<(usize, usize)>,
}

impl TextIndex {
    pub fn new(text: String) -> Self {
        const STEP: usize = 512;
        let mut units = 0;
        let mut offsets = Vec::with_capacity(text.len() / STEP + 1);
        offsets.push((0, 0));
        for (i, c) in text.char_indices() {
            if i - offsets.last().unwrap().0 >= STEP {
                offsets.push((i, units));
            }
            units += c.len_utf16();
        }
        Self { text, offsets }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// UTF-16 units to UTF-8 bytes, rounding down inside a surrogate pair.
    pub fn byte(&self, n: usize) -> usize {
        let (base, mut units) = self.offsets[self.offsets.partition_point(|p| p.1 <= n) - 1];
        for (i, c) in self.text[base..].char_indices() {
            units += c.len_utf16();
            if units > n {
                return base + i;
            }
        }
        self.text.len()
    }

    /// UTF-8 bytes to UTF-16 units, rounding down inside a scalar.
    pub fn unit(&self, n: usize) -> usize {
        let (base, units) = self.offsets[self.offsets.partition_point(|p| p.0 <= n) - 1];
        let end = byte_boundary(&self.text, n);
        units + self.text[base..end].encode_utf16().count()
    }
}
