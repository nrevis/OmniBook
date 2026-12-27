//! Lazy pagination over the same wrapped paragraphs as continuous reading.
//! Breaks are UTF-8 positions in the source. Never rewrap a suffix of a
//! paragraph: the row boundaries must be identical in either direction.
use super::*;

#[derive(Default)]
pub(super) struct Spread {
    pub groups: Vec<LineGroup>,
    pub start: usize,
    pub has_prev: bool,
    pub has_next: bool,
    pub moved: bool,
}

// When jumping into a book we know neither the number of earlier pages nor
// where they break. Fit earlier spreads from the bottom up on demand. Store
// one edge per visited spread so reversing a turn exactly retraces the layout.
#[derive(Clone, Copy)]
enum Edge {
    From(usize),
    Until(usize),
}

#[derive(Default)]
pub(super) struct Pages {
    history: std::collections::VecDeque<Edge>,
    current: usize,
    visible: Range<usize>,
    geometry: (usize, f32, f32),
}

impl Pages {
    pub(super) fn layout(
        &mut self,
        blocks: &[Block],
        columns: &[Rect],
        anchor: Option<usize>,
        turn: i32,
        shape: impl Fn(Block) -> LineGroup,
    ) -> Spread {
        let (Some(last), Some(column)) = (blocks.last(), columns.first()) else {
            return Spread::default();
        };
        let end = last.range().end;
        let geometry = (columns.len(), column.width(), column.height());
        if self.history.is_empty() || self.geometry != geometry || anchor.is_some() {
            self.geometry = geometry;
            self.current = 0;
            self.history.clear();
            let at = anchor.unwrap_or(self.visible.start);
            self.history.push_back(if at >= end {
                Edge::Until(end)
            } else {
                Edge::From(at)
            });
            let spread = self.draw(blocks, columns, end, &shape);
            if turn == 0 {
                return spread;
            }
        }

        let previous = self.visible.start;
        if turn > 0 && self.visible.end < end {
            self.current += 1;
            if self.current == self.history.len() {
                self.history.push_back(Edge::From(self.visible.end));
            }
        } else if turn < 0 && self.visible.start > 0 {
            if self.current == 0 {
                self.history.push_front(Edge::Until(self.visible.start));
            } else {
                self.current -= 1;
            }
        }
        let mut spread = self.draw(blocks, columns, end, &shape);
        spread.moved = turn != 0 && spread.start != previous;
        spread
    }

    fn draw(
        &mut self,
        blocks: &[Block],
        columns: &[Rect],
        end: usize,
        shape: &impl Fn(Block) -> LineGroup,
    ) -> Spread {
        let edge = self.history[self.current];
        let reverse = matches!(edge, Edge::Until(_));
        let mut at = match edge {
            Edge::From(at) | Edge::Until(at) => at,
        };
        let mut leaves = Vec::with_capacity(columns.len());
        for rect in columns {
            if at == (if reverse { 0 } else { end }) {
                break;
            }
            let mut pieces = column(blocks, at, rect.height(), reverse, shape);
            if reverse {
                pieces.reverse();
            }
            let (Some(first), Some(last)) = (pieces.first(), pieces.last()) else {
                break;
            };
            at = if reverse {
                first.range.start
            } else {
                last.range.end
            };
            leaves.push(pieces);
        }
        if reverse {
            leaves.reverse();
        }

        let mut groups = vec![];
        self.visible = 0..0;
        for (pieces, rect) in leaves.into_iter().zip(columns) {
            let mut y = rect.top();
            for piece in pieces {
                if groups.is_empty() {
                    self.visible.start = piece.range.start;
                }
                self.visible.end = piece.range.end;
                let mut g = piece.group;
                g.origin = pos2(rect.left() + g.origin.x, y + g.picture_height - piece.skip);
                g.clip =
                    Rect::from_min_max(pos2(rect.left(), y), pos2(rect.right(), y + piece.height))
                        .intersect(*rect);
                y += piece.height + piece.gap;
                groups.push(g);
            }
        }
        Spread {
            groups,
            start: self.visible.start,
            has_prev: self.visible.start > 0,
            has_next: self.visible.end < end,
            moved: false,
        }
    }
}

struct Piece {
    group: LineGroup,
    range: Range<usize>,
    skip: f32,
    height: f32,
    gap: f32,
}

// Blank paragraphs use a compact vertical gap even when the font's empty
// galley is taller. An illustration belongs to the first row only.
struct Rows<'a>(&'a LineGroup);

impl Rows<'_> {
    fn count(&self) -> usize {
        if self.0.block.role == Role::Blank {
            1
        } else {
            self.0.galley.rows.len()
        }
    }

    fn gap(&self) -> f32 {
        if self.0.block.role == Role::Blank {
            0.0
        } else {
            (self.0.height - self.0.picture_height - self.0.galley.size().y).max(0.0)
        }
    }

    fn row(&self, at: usize) -> usize {
        let start = self.0.block.start as usize;
        if at <= start || self.count() == 1 {
            return 0;
        }
        let text = self.0.text();
        let mut chars = text[..byte_boundary(text, at - start)].chars().count();
        for (index, row) in self.0.galley.rows.iter().enumerate() {
            if chars < row.glyphs.len() {
                return index;
            }
            chars -= row.glyphs.len();
        }
        self.count() - 1
    }

    fn byte(&self, row: usize) -> usize {
        let chars: usize = self.0.galley.rows[..row]
            .iter()
            .map(|r| r.glyphs.len())
            .sum();
        let text = self.0.text();
        self.0.block.start as usize
            + text
                .char_indices()
                .nth(chars)
                .map_or(text.len(), |(n, _)| n)
    }

    fn top(&self, first: usize) -> f32 {
        if first == 0 {
            0.0
        } else {
            self.0.galley.rows[first].rect.top()
        }
    }

    fn height(&self, first: usize, end: usize) -> f32 {
        if self.0.block.role == Role::Blank {
            return self.0.height;
        }
        let picture = if first == 0 {
            self.0.picture_height
        } else {
            0.0
        };
        picture + self.0.galley.rows[end - 1].rect.bottom() - self.top(first)
    }
}

// Reserve the first line of the following paragraph (including its pictures)
// with a heading if both would fit on a fresh page.
fn heading_needs(
    following: &[Block],
    mut height: f32,
    limit: f32,
    shape: &impl Fn(Block) -> LineGroup,
) -> f32 {
    for &block in following {
        let group = shape(block);
        let rows = Rows(&group);
        height += rows.height(0, 1);
        if block.role != Role::Blank || height > limit {
            break;
        }
    }
    height
}

fn column(
    blocks: &[Block],
    at: usize,
    height: f32,
    reverse: bool,
    shape: &impl Fn(Block) -> LineGroup,
) -> Vec<Piece> {
    let mut indices = if reverse {
        0..blocks.partition_point(|b| (b.start as usize) < at)
    } else {
        blocks
            .partition_point(|b| b.start as usize <= at)
            .saturating_sub(1)..blocks.len()
    };
    let mut pieces = vec![];
    let mut space = height;
    while let Some(i) = if reverse {
        indices.next_back()
    } else {
        indices.next()
    } {
        let block = blocks[i];
        let mut group = shape(block);
        if group.picture_height > 0.0 {
            // Reserve the first text row even after an unusually large zoom.
            let overflow = (Rows(&group).height(0, 1) - height).clamp(0.0, group.picture_height);
            group.picture_height -= overflow;
            group.height -= overflow;
        }
        let rows = Rows(&group);
        let gap = rows.gap();
        if reverse && !pieces.is_empty() {
            space -= gap;
        }
        let mut first = if reverse { 0 } else { rows.row(at) };
        let mut end = if reverse && at < block.range().end {
            rows.row(at)
        } else {
            rows.count()
        };
        // A platform font can finish loading between frames. If the
        // old boundary now falls inside row zero, start one block earlier.
        if end == 0 {
            continue;
        }
        let max_height = rows.height(first, end);
        if !pieces.is_empty() && block.role == Role::Heading {
            if max_height > space {
                break;
            }
            if !reverse {
                let need = heading_needs(&blocks[i + 1..], max_height + gap, height, shape);
                if need > space && need <= height {
                    break;
                }
            }
        }

        // Fit a contiguous prefix/suffix. An unusually small window still
        // advances by at least one row, so an oversized line cannot stall it.
        if max_height > space {
            if reverse {
                first = end - 1;
                while first > 0 && rows.height(first - 1, end) <= space {
                    first -= 1;
                }
            } else {
                end = first + 1;
                while end < rows.count() && rows.height(first, end + 1) <= space {
                    end += 1;
                }
            }
        }
        // A single line at either edge of a leaf is distracting. Never
        // reject the first piece on an empty page, even in a tiny window.
        if max_height > space && matches!(block.role, Role::Text | Role::Quote | Role::List) {
            if end - first == 1 && !pieces.is_empty() && max_height <= height {
                break;
            }
            if end - first >= 3 {
                if reverse && first == 1 {
                    first += 1;
                }
                if !reverse && end + 1 == rows.count() {
                    end -= 1;
                }
            }
        }
        let used = rows.height(first, end);
        if !pieces.is_empty() && used > space {
            break;
        }
        let split = if reverse {
            first != 0
        } else {
            end != rows.count()
        };
        let from = rows.byte(first);
        let to = if end == rows.count() {
            // Include the source newline if this really ends a paragraph,
            // not a bounded chunk inside a long paragraph.
            blocks
                .get(i + 1)
                .map_or_else(|| block.range().end, |b| b.start as usize)
        } else {
            rows.byte(end)
        };
        let skip = rows.top(first);
        if first > 0 {
            group.picture_height = 0.0;
        }
        pieces.push(Piece {
            group,
            range: from..to,
            skip,
            height: used,
            gap,
        });
        space -= used;
        if !reverse {
            space -= gap;
        }
        if split || space <= 0.0 {
            break;
        }
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(width: f32) -> Style {
        Style {
            width,
            size: 21.0,
            spacing: 1.4,
            typo: Default::default(),
            serif: false,
        }
    }

    // Read the *painted* rows, independently of the pagination cursor.
    // Reassembling the raw input ranges alone could hide a clipped last row.
    fn printed(spread: &Spread) -> String {
        let mut text = String::new();
        for group in &spread.groups {
            if group.block.role == Role::Blank {
                text.push_str(group.text());
                continue;
            }
            let mut chars = group.text().chars();
            for row in &group.galley.rows {
                let y = group.origin.y + row.rect.center().y;
                let fragment = chars.by_ref().take(row.glyphs.len());
                if (group.clip.top()..group.clip.bottom()).contains(&y) {
                    text.extend(fragment);
                    assert!(group.origin.y + row.rect.top() >= group.clip.top() - 0.02);
                    assert!(group.origin.y + row.rect.bottom() <= group.clip.bottom() + 0.02);
                } else {
                    fragment.for_each(drop);
                }
            }
        }
        text
    }

    #[test]
    fn complete_book_is_lossless_from_either_end_with_one_and_two_leaves() {
        let body = format!(
            "Глава 1. Север\n\n{}\n\nГлава 2. Маяк\n{}\n\nПоследний ряд…",
            "длинный абзац с 🦊 и е\u{301}. ".repeat(310),
            "Ё…無𐐷".repeat(570),
        );
        let doc = Document::plain(body.into_bytes(), true).unwrap();
        let spans = blocks(&doc);
        let illustration = doc.body.find("длинный").unwrap();
        let ctx = Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            for (width, count) in [(183.0, 1), (372.0, 2)] {
                let columns: Vec<_> = (0..count)
                    .map(|n| {
                        Rect::from_min_size(
                            pos2(28.0 + n as f32 * (width + 28.0), 57.0),
                            vec2(width, 230.0),
                        )
                    })
                    .collect();
                for backward in [false, true] {
                    let mut pages = Pages::default();
                    let shape = |b: Block| {
                        let mut g = style(width).shape(ctx, &doc.body, b);
                        if b.start as usize == illustration {
                            g.picture_height = 78.0;
                            g.height += g.picture_height;
                        }
                        g
                    };
                    let anchor = if backward { doc.body.len() } else { 0 };
                    let dir = if backward { -1 } else { 1 };
                    let mut spread = pages.layout(&spans, &columns, Some(anchor), 0, shape);
                    let mut order = vec![];
                    let mut images = 0;
                    loop {
                        assert!(!spread.groups.is_empty());
                        assert!(doc.body.is_char_boundary(spread.start));
                        for g in &spread.groups {
                            assert!(columns.iter().any(|c| c.contains_rect(g.clip)));
                            if g.picture_height > 0.0 {
                                images += 1;
                                assert!(
                                    (g.origin.y - g.picture_height - g.clip.top()).abs() < 0.02
                                );
                                assert!(g.origin.y < g.clip.bottom());
                            }
                        }
                        order.push((spread.start, printed(&spread)));
                        if !(if backward {
                            spread.has_prev
                        } else {
                            spread.has_next
                        }) {
                            break;
                        }
                        assert!(order.len() < 500);
                        spread = pages.layout(&spans, &columns, None, dir, shape);
                    }
                    assert!(order.len() > 5);
                    for (at, text) in order.iter().rev().skip(1) {
                        let revisited = pages.layout(&spans, &columns, None, -dir, shape);
                        assert_eq!(revisited.start, *at);
                        assert_eq!(&printed(&revisited), text);
                    }
                    if backward {
                        order.reverse();
                    }
                    assert_eq!(images, 1);
                    assert_eq!(order.first().unwrap().0, 0);
                    assert!(order.windows(2).all(|pair| pair[0].0 < pair[1].0));
                    let output: String = order.into_iter().map(|(_, text)| text).collect();
                    assert_eq!(output, doc.body.replace('\n', ""));
                }
            }
        });
    }

    #[test]
    fn heading_and_illustrated_first_line_move_together_to_the_right_leaf() {
        let doc = Document::plain("День\nГлава 2\nУ причала".as_bytes().to_vec(), true).unwrap();
        let spans = blocks(&doc);
        let ctx = Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            let shape = |block: Block| {
                let mut g = style(300.).shape(ctx, &doc.body, block);
                if block.start == spans[2].start {
                    g.picture_height = 50.;
                    g.height += g.picture_height;
                }
                g
            };
            let h = shape(spans[1]).height + shape(spans[2]).height + 1.;
            let cols = [
                Rect::from_min_size(Pos2::ZERO, vec2(300., h)),
                Rect::from_min_size(pos2(340., 0.), vec2(300., h)),
            ];
            let mut pages = Pages::default();
            let spread = pages.layout(&spans, &cols, Some(0), 0, shape);
            assert_eq!(spread.groups.len(), 3);
            assert!(cols[0].contains_rect(spread.groups[0].clip));
            assert!(cols[1].contains_rect(spread.groups[1].clip));
            assert!(cols[1].contains_rect(spread.groups[2].clip));
            assert_eq!(spread.groups[2].picture_height, 50.);
            assert!(!spread.has_next);

            let short = [Rect::from_min_size(Pos2::ZERO, vec2(300., 60.))];
            let spread = pages.layout(&spans, &short, Some(spans[2].start as usize), 0, shape);
            assert!(spread.groups[0].picture_height > 0.);
            assert_eq!(printed(&spread), "У причала");
        });
    }

    #[test]
    fn same_frame_jump_then_turn_uses_new_edges_and_reports_only_real_moves() {
        let doc = Document::plain("Путь к берегу. ".repeat(800).into_bytes(), true).unwrap();
        let spans = blocks(&doc);
        let ctx = Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            let shape = |block| style(280.).shape(ctx, &doc.body, block);
            let columns = [Rect::from_min_size(Pos2::ZERO, vec2(280., 195.))];
            let mut pages = Pages::default();
            let at = doc.body.len() / 2;
            let end = doc.body.len();
            let mut frame = |jump, turn| pages.layout(&spans, &columns, jump, turn, shape);

            let last = frame(Some(end), 1);
            assert!(!last.moved && !last.has_next);
            let next = frame(Some(at), 1);
            assert!(next.moved && next.start > at);
            let restored = frame(None, -1);
            assert!(restored.moved && restored.start <= at);
            let first = frame(Some(0), -1);
            assert!(!first.moved && !first.has_prev);
            let prev = frame(Some(at), -1);
            assert!(prev.moved && prev.start < restored.start);
            let same = frame(None, 1);
            assert!(same.moved && same.start == restored.start);
            let final_hit = frame(Some(end - 4), 1);
            assert!(!final_hit.moved && !final_hit.has_next);
        });
    }

    #[test]
    fn jump_shapes_only_nearby_blocks_and_returns_to_the_same_wrapped_row() {
        let line = "Открытый текст абзаца. ".repeat(25);
        let doc = Document::plain(format!("{}\n", line).repeat(1900).into_bytes(), true).unwrap();
        let spans = blocks(&doc);
        let at = 1500 * (line.len() + 1) + line.len() / 2;
        let ctx = Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            let calls = std::cell::Cell::new(0);
            let shape = |block| {
                calls.set(calls.get() + 1);
                style(310.).shape(ctx, &doc.body, block)
            };
            let cols = [Rect::from_min_size(Pos2::ZERO, vec2(310., 180.))];
            let mut pages = Pages::default();
            let mid = pages.layout(&spans, &cols, Some(at), 0, shape);
            assert!(mid.start <= at && pages.visible.end > at);
            assert!(mid.has_prev && mid.has_next);
            assert!(mid.groups[0].origin.y < mid.groups[0].clip.top());
            let prev = pages.layout(&spans, &cols, None, -1, shape);
            assert!(prev.start < mid.start);
            assert_eq!(pages.visible.end, mid.start);
            let same = pages.layout(&spans, &cols, None, 1, shape);
            assert_eq!(same.start, mid.start);
            assert_eq!(printed(&same), printed(&mid));
            assert!(calls.get() < 12);
        });
    }
}
