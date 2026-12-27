//! FB2 and XHTML share inline semantics. Keep the 0.16 paragraph boundaries:
//! formatting, note destinations and illustrations never modify stored offsets.
use super::{artwork, epub, first, href, normalized, plain, tag, Extracted, Mode, Node, MIB};

type Links = Vec<(String, String)>;
type Loader<'a> = dyn FnMut(&str, usize) -> Option<Vec<u8>> + 'a;

pub(super) struct Flow<'a> {
    out: &'a mut Extracted,
    art: Option<artwork::Budget>,
    characters: usize,
    references: usize,
}

impl<'a> Flow<'a> {
    pub(super) fn new(out: &'a mut Extracted, mode: Mode) -> Self {
        Self {
            out,
            art: (mode == Mode::Illustrated).then(artwork::Budget::new),
            characters: 0,
            references: 0,
        }
    }

    pub(super) fn section(
        &mut self,
        node: Node<'_, '_>,
        base: &str,
        load: &mut Loader<'_>,
    ) -> Result<(), String> {
        if !base.is_empty() {
            self.target(base.to_owned())?;
            if !node
                .descendants()
                .any(|n| matches!(tag(n).to_ascii_lowercase().as_str(), "h1" | "h2" | "h3"))
            {
                self.emit(&first(node, "title", 300), true, vec![], "")?;
            }
        }
        Section {
            flow: self,
            base,
            load,
        }
        .walk(node, 0, "")
    }

    fn reserve(&mut self, count: usize) -> Result<(), String> {
        self.characters += count;
        if self.characters > 12_000_000 || self.out.paragraphs.len() > 300_000 {
            return Err("Текст превышает лимит в 12 млн знаков или 300 тысяч абзацев".into());
        }
        Ok(())
    }

    fn reference(&mut self, count: usize) -> Result<(), String> {
        // A single path can be repeated in every anchor/link of an EPUB.
        self.references += count + 64;
        if self.references > 32 * MIB {
            return Err("В книге слишком много ссылок".into());
        }
        Ok(())
    }

    fn target(&mut self, key: String) -> Result<(), String> {
        self.reference(key.len())?;
        self.out.targets.insert(key, self.out.paragraphs.len());
        Ok(())
    }

    fn emit(&mut self, raw: &str, heading: bool, links: Links, role: &str) -> Result<(), String> {
        let text = if role == "code" {
            raw.to_owned()
        } else {
            clean(raw)
        };
        if text.is_empty() {
            return Ok(());
        }
        self.reserve(text.chars().count())?;
        let index = self.out.paragraphs.len();
        if !heading
            && role.is_empty()
            && links.is_empty()
            && !text.contains("...")
            && text.chars().all(|c| ",.;:!?»)".contains(c))
            && !self
                .out
                .blocks
                .last()
                .is_some_and(|(at, _)| *at + 1 == index)
        {
            if let Some((prev, false, _)) = self.out.paragraphs.last_mut() {
                prev.push_str(&text);
                return Ok(());
            }
        }
        if !role.is_empty() && role != "item" {
            self.out.blocks.push((index, role.into()));
        }
        self.out.paragraphs.push((text, heading, links));
        self.reserve(0)
    }
}

fn clean(raw: &str) -> String {
    let line = normalized(raw).replace(". . .", "...");
    let mut result = String::new();
    for word in line.split(' ') {
        if !result.is_empty()
            && !word.starts_with([',', ';', ':', '!', '?', '»', ')'])
            && (!word.starts_with('.') || word.starts_with("..."))
        {
            result.push(' ');
        }
        result.push_str(word);
    }
    result
}

fn style(node: Node<'_, '_>, kind: &str, inherited: &'static str) -> &'static str {
    match kind {
        "poem" | "stanza" | "v" => return "verse",
        "pre" | "code" => return "code",
        "cite" | "epigraph" | "blockquote" | "text-author" | "date" => {
            return if inherited == "verse" {
                "verse"
            } else {
                "quote"
            }
        }
        _ => (),
    }
    if node
        .attributes()
        .filter(|a| matches!(a.name(), "class" | "type"))
        .any(|a| {
            a.value()
                .split(|c: char| c.is_whitespace() || c == '-' || c == '_')
                .any(|v| {
                    matches!(
                        v.to_ascii_lowercase().as_str(),
                        "poem" | "poetry" | "verse" | "stanza"
                    )
                })
        })
    {
        return "verse";
    }
    if kind == "p" {
        let mut content = node.children().filter(|n| {
            n.is_element() || n.is_text() && n.text().is_some_and(|s| !s.trim().is_empty())
        });
        if content.next().is_some_and(|n| tag(n) == "code") && content.next().is_none() {
            return "code";
        }
    }
    inherited
}

fn inline_kind(kind: &str) -> bool {
    matches!(
        kind,
        "b" | "i"
            | "em"
            | "span"
            | "a"
            | "strong"
            | "br"
            | "u"
            | "sup"
            | "sub"
            | "s"
            | "small"
            | "mark"
            | "tt"
            | "q"
            | "abbr"
            | "emphasis"
            | "strikethrough"
            | "img"
            | "image"
    )
}

#[derive(Default)]
struct Line {
    text: String,
    links: Links,
    heading: bool,
    role: &'static str,
    cell: bool,
}

impl Line {
    fn flush(&mut self, flow: &mut Flow<'_>) -> Result<(), String> {
        if self.cell {
            self.text.push(' ');
            return Ok(());
        }
        if self.role == "code" {
            for part in self.text.split('\n') {
                flow.emit(
                    part,
                    self.heading,
                    std::mem::take(&mut self.links),
                    self.role,
                )?;
            }
        } else {
            flow.emit(
                &self.text,
                self.heading,
                std::mem::take(&mut self.links),
                self.role,
            )?;
        }
        self.text.clear();
        Ok(())
    }
}

struct Section<'a, 'b> {
    flow: &'a mut Flow<'b>,
    base: &'a str,
    load: &'a mut Loader<'a>,
}

impl Section<'_, '_> {
    fn visible(&mut self, node: Node<'_, '_>, kind: &str, depth: usize) -> Result<bool, String> {
        if depth > 80 {
            return Err("Слишком глубокая вложенность XML".into());
        }
        if matches!(
            kind,
            "head" | "script" | "binary" | "svg" | "video" | "audio" | "iframe" | "object" | "form"
        ) || (kind == "style" && !self.base.is_empty())
        {
            return Ok(false);
        }
        if let Some(id) = node
            .attributes()
            .find(|a| a.name() == "id" && !a.value().is_empty())
        {
            self.flow.target(format!("{}#{}", self.base, id.value()))?;
        }
        if matches!(kind, "img" | "image") {
            if let Some(art) = &mut self.flow.art {
                art.add(self.flow.out, node, self.load);
            }
            return Ok(false);
        }
        Ok(true)
    }

    fn inline(&mut self, node: Node<'_, '_>, depth: usize, line: &mut Line) -> Result<(), String> {
        let kind = tag(node).to_ascii_lowercase();
        if !self.visible(node, &kind, depth)? {
            return Ok(());
        }
        if kind == "br" {
            return line.flush(self.flow);
        }
        if kind == "a" && !href(node).is_empty() {
            if let Some(dest) = epub::reference(self.base, href(node)) {
                let label = plain(node, 120);
                self.flow.reference(dest.len() + label.len())?;
                line.links.push((label, dest));
            }
        }
        for child in node.children() {
            if child.is_text() {
                line.text.push_str(child.text().unwrap_or_default());
            } else if child.is_element() {
                self.inline(child, depth + 1, line)?;
                if matches!(tag(child), "p" | "div" | "v") {
                    line.flush(self.flow)?;
                }
            }
        }
        Ok(())
    }

    fn row(&mut self, node: Node<'_, '_>, depth: usize) -> Result<(), String> {
        let mut head = false;
        let mut cells = vec![];
        let mut line = Line {
            cell: true,
            ..Default::default()
        };
        for part in node.children().filter(|&n| matches!(tag(n), "td" | "th")) {
            head |= tag(part) == "th";
            self.inline(part, depth + 1, &mut line)?;
            cells.push(normalized(&line.text));
            line.text.clear();
        }
        if cells.iter().any(|cell| !cell.is_empty()) {
            self.flow.emit(
                &cells.join(" │ "),
                false,
                line.links,
                if head { "table-head" } else { "table" },
            )?;
        }
        Ok(())
    }

    fn list(
        &mut self,
        node: Node<'_, '_>,
        depth: usize,
        ordered: bool,
        role: &'static str,
    ) -> Result<(), String> {
        fn ordinal(raw: Option<&str>, default: i64) -> i64 {
            raw.filter(|v| v.trim_start_matches('-').len() <= 8 && !v.starts_with('+'))
                .and_then(|v| v.parse().ok())
                .unwrap_or(default)
        }
        let reverse = node.has_attribute("reversed");
        let start = if reverse {
            node.children().filter(|&n| tag(n) == "li").count() as i64
        } else {
            1
        };
        let mut index = ordinal(node.attribute("start"), start);
        for child in node.children().filter(Node::is_element) {
            if !tag(child).eq_ignore_ascii_case("li") {
                self.walk(child, depth + 1, role)?;
                continue;
            }
            index = ordinal(child.attribute("value"), index);
            let marker = if ordered {
                format!("{index}. ")
            } else {
                "• ".into()
            };
            index += if reverse { -1 } else { 1 };
            let at = self.flow.out.paragraphs.len();
            self.walk(child, depth + 1, "item")?;
            if self.flow.out.paragraphs.len() == at {
                continue;
            }
            let blocks = &mut self.flow.out.blocks;
            match blocks.binary_search_by_key(&at, |&(n, _)| n) {
                Ok(i) if blocks[i].1 == "list" => continue,
                Ok(i) => blocks[i].1 = "list".into(),
                Err(i) => blocks.insert(i, (at, "list".into())),
            }
            self.flow.reserve(marker.chars().count())?;
            self.flow.out.paragraphs[at].0.insert_str(0, &marker);
        }
        Ok(())
    }

    fn walk(
        &mut self,
        node: Node<'_, '_>,
        depth: usize,
        inherited: &'static str,
    ) -> Result<(), String> {
        let name = tag(node).to_ascii_lowercase();
        let kind = name.as_str();
        if !self.visible(node, kind, depth)? {
            return Ok(());
        }
        if kind == "tr" {
            return self.row(node, depth);
        }
        let heading = matches!(
            kind,
            "title" | "subtitle" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
        );
        let role = if heading {
            ""
        } else {
            style(node, kind, inherited)
        };
        if matches!(kind, "ol" | "ul") {
            return self.list(node, depth, kind == "ol", role);
        }
        let inline =
            heading || role == "code" || matches!(kind, "p" | "v" | "td" | "th" | "text-author");
        let mut line = Line {
            heading,
            role,
            ..Default::default()
        };
        for child in node.children() {
            if child.is_text() {
                line.text.push_str(child.text().unwrap_or_default());
            } else if child.is_element() {
                let tag = tag(child).to_ascii_lowercase();
                if inline || inline_kind(&tag) || (self.base.is_empty() && tag == "style") {
                    self.inline(child, depth + 1, &mut line)?;
                    if heading && tag == "p" {
                        line.text.push(' ');
                    }
                } else {
                    line.flush(self.flow)?;
                    self.walk(child, depth + 1, role)?;
                }
            }
        }
        line.flush(self.flow)
    }
}
