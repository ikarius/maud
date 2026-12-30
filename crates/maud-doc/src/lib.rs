//! Maud's document model.
//!
//! Markdown becomes a tree of typed blocks, independent of any
//! interface: the view is only a projection of it, and everything decided about
//! the content is tested here, without a window.
//!
//! Text lives in the document's **leaves**, a flat sequence in reading
//! order; blocks refer to them by their number. Selection, copy
//! and later search read the leaves, without walking the tree.

use std::ops::Range;
use std::path::{Path, PathBuf};

use comrak::nodes::{AlertType, AstNode, ListType, NodeValue, TableAlignment};
use comrak::{Anchorizer, Arena, Options, parse_document};

pub mod diagram;
pub mod find;
pub mod fonts;
mod html;
pub mod lang;
pub mod math;
pub mod raster;
pub mod selection;
pub mod syntax;
#[cfg(test)]
mod tests;

/// The index of a leaf in `Document::leaves`.
pub type LeafId = usize;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Document {
    pub blocks: Vec<Block>,
    pub leaves: Vec<Leaf>,
    /// The number of front matter leaves, which come first (C79).
    pub front_matter: usize,
}

/// A text of the document, and what separates it from the previous one when copying:
/// `\n\n` between blocks, `\n` between list items or table rows, `\t`
/// between cells.
#[derive(Debug, Clone, PartialEq)]
pub struct Leaf {
    pub text: Text,
    pub sep: &'static str,
    /// A paragraph or a heading centred by its HTML (C184).
    pub center: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading {
        level: u8,
        leaf: LeafId,
        anchor: String,
    },
    Paragraph(LeafId),
    Code {
        lang: Option<String>,
        leaf: LeafId,
    },
    /// A diagram; the leaf is its source (C51).
    Mermaid {
        leaf: LeafId,
    },
    /// A block formula; the leaf is its source, `$$` delimiters included (C56).
    Math {
        leaf: LeafId,
    },
    Quote(Vec<Block>),
    /// `title`: the title written by the author, if there is one.
    Alert {
        kind: AlertKind,
        title: Option<LeafId>,
        body: Vec<Block>,
    },
    /// `start`: `None` for a bulleted list, the first number otherwise.
    List {
        start: Option<u64>,
        items: Vec<Item>,
    },
    Table {
        align: Vec<Align>,
        rows: Vec<Row>,
    },
    Rule,
    /// An image alone in its paragraph; `src` as written (see
    /// `resolve`). From an HTML block (C73): `dark`, the source in dark theme;
    /// `width` and `height` in px. `center`: centred by the HTML it is in, or
    /// that is around it (C184).
    Image {
        src: String,
        alt: String,
        dark: Option<String>,
        width: Option<f32>,
        height: Option<f32>,
        center: bool,
    },
    /// A footnote, numbered in order of first reference;
    /// `name` is its name in the source, targeted by the `#fn-name` reference.
    Footnote {
        number: u32,
        name: String,
        body: Vec<Block>,
    },
    /// The front matter (C79): a key / value table, or its YAML as a code
    /// block when it does not fit in a table.
    FrontMatter(Box<Block>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertKind {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// `Some(checked)` for a task item.
    pub task: Option<bool>,
    pub body: Vec<Block>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    None,
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub header: bool,
    pub cells: Vec<LeafId>,
}

/// Flat text, split into contiguous ranges that cover it entirely.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Text {
    pub content: String,
    pub spans: Vec<Span>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub range: Range<usize>,
    pub style: Style,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Style {
    pub strong: bool,
    pub emphasis: bool,
    pub strike: bool,
    pub code: bool,
    pub link: Option<String>,
    /// The syntax category, in a highlighted code block (C8).
    pub token: Option<syntax::Token>,
    /// An inline formula: the range is its source, `$` delimiters included (C56).
    pub math: bool,
    /// `==text==`, in Obsidian's flavor (C164).
    pub highlight: bool,
}

/// The LaTeX source of a formula, without its `$` or `$$` delimiters (C56).
pub fn math_source(content: &str) -> &str {
    let inner = content.strip_prefix("$$").and_then(|s| s.strip_suffix("$$"));
    let inner = inner.or_else(|| content.strip_prefix('$').and_then(|s| s.strip_suffix('$')));
    inner.unwrap_or(content).trim()
}

impl Text {
    fn push(&mut self, s: &str, style: &Style) {
        if s.is_empty() {
            return;
        }
        let start = self.content.len();
        self.content.push_str(s);
        let end = self.content.len();
        match self.spans.last_mut() {
            // Two adjacent formulas stay two formulas (C56).
            Some(last) if last.style == *style && !style.math => last.range.end = end,
            _ => self.spans.push(Span { range: start..end, style: style.clone() }),
        }
    }
}

impl Document {
    pub fn text(&self, leaf: LeafId) -> &Text {
        &self.leaves[leaf].text
    }
}

/// The Markdown a document is written in: GitHub's, or Obsidian's, which
/// adds `[[links]]` and `![[embeds]]` (note 0009).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Flavor {
    #[default]
    Gfm,
    Obsidian,
}

/// The prefix of a `[[link]]`'s target, and of an `![[image]]`'s source: a
/// name to look for in the vault, not a path (C155, C159).
pub const WIKI: &str = "wiki:";

/// A document in GitHub's Markdown.
pub fn parse(markdown: &str) -> Document {
    parse_with(markdown, Flavor::Gfm)
}

/// A document in `flavor`: in GitHub's, exactly as `parse` (C153).
pub fn parse_with(markdown: &str, flavor: Flavor) -> Document {
    let arena = Arena::new();
    let root = parse_document(&arena, markdown, &options(flavor));
    let mut b = Builder { budget: syntax::BUDGET, ..Builder::default() };
    let blocks = b.blocks(root);
    Document { blocks, leaves: b.leaves, front_matter: b.front_matter }
}

fn options(flavor: Flavor) -> Options<'static> {
    let mut o = Options::default();
    let e = &mut o.extension;
    // `[[note|label]]`, as Obsidian writes it (C155).
    let obsidian = flavor == Flavor::Obsidian;
    e.wikilinks_title_after_pipe = obsidian;
    // Callouts, `%%comments%%`, `^block-ids`, `==highlights==` (C162–C165).
    e.ofm_callouts = obsidian;
    e.ofm_comments = obsidian;
    e.ofm_block_ids = obsidian;
    e.highlight = obsidian;
    e.strikethrough = true;
    e.table = true;
    e.autolink = true;
    e.tasklist = true;
    e.footnotes = true;
    e.alerts = true;
    e.front_matter_delimiter = Some("---".into());
    e.math_dollars = true;
    e.math_dollars_block = true;
    o
}

#[derive(Default)]
struct Builder {
    leaves: Vec<Leaf>,
    front_matter: usize,
    anchors: Anchorizer,
    /// The separator of the next leaf, when a container imposes it.
    next_sep: Option<&'static str>,
    list_depth: usize,
    footnotes: u32,
    /// The HTML tags open around the block being built: whether each centres
    /// its content (C184, C188).
    centers: Vec<bool>,
    /// The parsing time left for the document's highlighting (C44).
    budget: std::time::Duration,
}

impl Builder {
    fn leaf(&mut self, text: Text) -> LeafId {
        let sep = self.next_sep.take().unwrap_or("\n\n");
        let sep = if self.leaves.is_empty() { "" } else { sep };
        self.leaves.push(Leaf { text, sep, center: false });
        self.leaves.len() - 1
    }

    /// The leaf of a paragraph or a heading, the ones HTML can centre (C184).
    fn centred_leaf(&mut self, text: Text) -> LeafId {
        let leaf = self.leaf(text);
        self.leaves[leaf].center = self.center();
        leaf
    }

    fn center(&self) -> bool {
        self.centers.last().is_some_and(|c| *c)
    }

    fn blocks<'a>(&mut self, node: &'a AstNode<'a>) -> Vec<Block> {
        self.siblings(node.children().collect())
    }

    /// The blocks of nodes that follow one another: an HTML tag opened in one
    /// may close in another (C188).
    fn siblings<'a>(&mut self, nodes: Vec<&'a AstNode<'a>>) -> Vec<Block> {
        let mut read: Vec<_> = nodes
            .iter()
            .map(|n| match &n.data.borrow().value {
                NodeValue::HtmlBlock(h) => html::read(&h.literal),
                _ => None,
            })
            .collect();
        html::keep_paired(&mut read);
        let mut out = Vec::new();
        for (node, tokens) in nodes.into_iter().zip(read) {
            match tokens {
                Some(tokens) => self.html(&tokens, &mut out),
                None => self.block(node, &mut out),
            }
        }
        out
    }

    /// An HTML block that was read: paragraphs, headings, images (C183).
    fn html(&mut self, tokens: &[html::Token], out: &mut Vec<Block>) {
        use html::Token;
        let images = tokens.iter().filter(|t| matches!(t, Token::Void(n, _) if n == "img")).count();
        // An image and nothing else keeps its block, even remote (C73).
        let alone = images == 1 && !tokens.iter().any(|t| matches!(t, Token::Text(s) if !s.trim().is_empty()));
        let mut text = Text::default();
        // The style of each open inline tag, those around it included.
        let mut styles = vec![Style::default()];
        let mut level = None;
        let mut dark = None;
        for token in tokens {
            let style = styles.last().cloned().unwrap_or_default();
            match token {
                Token::Text(s) => push_collapsed(&mut text, s, &style),
                Token::Open(name, attributes) if html::is_container(name) => {
                    self.flush(&mut text, level, out);
                    level = html::heading_level(name).or(level);
                    self.centers.push(match attributes.get("align") {
                        _ if name == "center" => true,
                        Some(a) => a.eq_ignore_ascii_case("center"),
                        None => self.center(),
                    });
                }
                Token::Close(name) if html::is_container(name) => {
                    self.flush(&mut text, level, out);
                    level = level.filter(|_| html::heading_level(name).is_none());
                    self.centers.pop();
                }
                Token::Open(name, attributes) => {
                    if name == "picture" {
                        dark = None;
                    }
                    styles.push(styled(name, attributes, style));
                }
                Token::Close(name) => {
                    styles.pop();
                    if name == "picture" {
                        dark = None;
                    }
                }
                Token::Void(name, attributes) => match name.as_str() {
                    "source" => {
                        let media = attributes.get("media").unwrap_or_default().replace(' ', "");
                        if media.contains("prefers-color-scheme:dark") {
                            let first = |s: &str| s.split([' ', ',']).next().map(str::to_owned);
                            dark = attributes.get("srcset").and_then(first);
                        }
                    }
                    "img" => {
                        let src = attributes.get("src").unwrap_or_default().to_owned();
                        let alt = attributes.get("alt").unwrap_or_default().to_owned();
                        let remote = matches!(resolve(&src, Path::new("")), ImageSrc::Remote(_));
                        if remote && !(alone && style.link.is_none()) {
                            push_collapsed(&mut text, if alt.trim().is_empty() { "image" } else { &alt }, &style);
                            continue;
                        }
                        self.flush(&mut text, level, out);
                        let (width, height) = (px_value(attributes.get("width")), px_value(attributes.get("height")));
                        out.push(Block::Image { src, alt, dark: dark.take(), width, height, center: self.center() });
                    }
                    // `<br>`: nothing to break at the start.
                    _ if text.content.is_empty() => {}
                    _ => {
                        let end = text.content.trim_end_matches(' ').len();
                        truncate(&mut text, end);
                        text.push("\n", &style);
                    }
                },
            }
        }
        self.flush(&mut text, level, out);
    }

    /// The text gathered so far becomes a paragraph, or a heading.
    fn flush(&mut self, text: &mut Text, level: Option<u8>, out: &mut Vec<Block>) {
        let mut text = std::mem::take(text);
        trim_end(&mut text);
        if text.content.is_empty() {
            return;
        }
        // A `<br>` counts for nothing, as in a Markdown heading.
        let anchor = level.map(|_| self.anchors.anchorize(&text.content.replace('\n', "")));
        let leaf = self.centred_leaf(text);
        out.push(match level.zip(anchor) {
            Some((level, anchor)) => Block::Heading { level, leaf, anchor },
            None => Block::Paragraph(leaf),
        });
    }

    fn block<'a>(&mut self, node: &'a AstNode<'a>, out: &mut Vec<Block>) {
        let value = node.data.borrow().value.clone();
        match value {
            NodeValue::Heading(h) => {
                let text = inline_text(node);
                // As on GitHub, the anchor ignores HTML tags.
                // A hidden `^id` or `%%comment%%` at the end leaves no space (C163, C165).
                let anchor = self.anchors.anchorize(plain_text(node).trim_end());
                let leaf = self.centred_leaf(text);
                out.push(Block::Heading { level: h.level, leaf, anchor });
            }
            NodeValue::Paragraph => match lone_image(node) {
                Some((src, alt)) => {
                    // `![text|300](x.png)`: a size, in both flavors (C160).
                    let (alt, width, height) = sized_alt(alt);
                    out.push(Block::Image { src, alt, dark: None, width, height, center: self.center() })
                }
                // `![[image.png|300]]` alone: an image of the vault (C159).
                None if let Some((target, label)) = lone_embed(node)
                    && is_image(&target) =>
                {
                    let (width, height) = size(&label).map_or((None, None), |(w, h)| (Some(w), h));
                    let src = format!("{WIKI}{target}");
                    out.push(Block::Image { src, alt: target, dark: None, width, height, center: self.center() })
                }
                // Only `%%comments%%` or `^ids`: nothing to show (C163).
                None if only_hidden(node) => {}
                // `$$x$$` alone in its paragraph: a block formula.
                None if let Some(tex) = lone_display_math(node) => {
                    let leaf = self.leaf(math_block(&tex));
                    out.push(Block::Math { leaf });
                }
                None => {
                    let leaf = self.centred_leaf(inline_text(node));
                    out.push(Block::Paragraph(leaf));
                }
            },
            NodeValue::CodeBlock(c) => {
                let lang = c.info.split_whitespace().next().map(str::to_owned);
                let source = c.literal.strip_suffix('\n').unwrap_or(&c.literal);
                let mermaid = lang.as_deref() == Some("mermaid");
                let text = match lang.as_deref() {
                    Some(l) if !mermaid => syntax::highlight_within(l, source, &mut self.budget),
                    _ => literal(source),
                };
                let leaf = self.leaf(text);
                out.push(if mermaid { Block::Mermaid { leaf } } else { Block::Code { lang, leaf } });
            }
            NodeValue::MathBlock(m) => {
                let leaf = self.leaf(math_block(&m.literal));
                out.push(Block::Math { leaf });
            }
            NodeValue::HtmlBlock(h) => {
                // Not read: as written (C7, C185).
                let html = h.literal.trim_end_matches('\n');
                if !is_comment(html) {
                    let leaf = self.leaf(literal(html));
                    out.push(Block::Paragraph(leaf));
                }
            }
            NodeValue::FootnoteDefinition(d) => {
                self.footnotes += 1;
                let number = self.footnotes;
                let name = d.name.clone();
                out.push(Block::Footnote { number, name, body: self.blocks(node) });
            }
            NodeValue::BlockQuote | NodeValue::MultilineBlockQuote(_) => out.push(Block::Quote(self.blocks(node))),
            NodeValue::Alert(a) => {
                let kind = match a.alert_type {
                    AlertType::Note => AlertKind::Note,
                    AlertType::Tip => AlertKind::Tip,
                    AlertType::Important => AlertKind::Important,
                    AlertType::Warning => AlertKind::Warning,
                    AlertType::Caution => AlertKind::Caution,
                    // Type added by a future comrak version: a note.
                    _ => AlertKind::Note,
                };
                let title = a.title.as_deref().map(|t| {
                    let mut text = Text::default();
                    text.push(t, &Style::default());
                    self.leaf(text)
                });
                out.push(Block::Alert { kind, title, body: self.blocks(node) });
            }
            // An Obsidian callout: the GitHub alert of the nearest colour; its
            // title, or else its type's name; folded or not, open (C162).
            NodeValue::Callout(c) => {
                let (kind, named) = callout_kind(&c.callout_type);
                let written = node.children().find(|n| matches!(n.data.borrow().value, NodeValue::CalloutTitle));
                let title = match written {
                    Some(t) => Some(self.leaf(inline_text(t))),
                    None if !named && !c.callout_type.is_empty() => {
                        let mut text = Text::default();
                        text.push(&c.default_title(), &Style::default());
                        Some(self.leaf(text))
                    }
                    None => None,
                };
                let body =
                    node.children().filter(|n| !matches!(n.data.borrow().value, NodeValue::CalloutTitle)).collect();
                let body = self.siblings(body);
                out.push(Block::Alert { kind, title, body });
            }
            NodeValue::List(l) => out.push(self.list(node, &l)),
            NodeValue::Table(t) => out.push(self.table(node, &t.alignments)),
            NodeValue::ThematicBreak(_) => out.push(Block::Rule),
            NodeValue::FrontMatter(raw) => {
                let start = self.leaves.len();
                if let Some(b) = self.front_matter_block(&raw) {
                    out.push(Block::FrontMatter(Box::new(b)));
                }
                self.front_matter = self.leaves.len() - start;
            }
            // Unknown container: its content stays in the document.
            _ => out.extend(self.blocks(node)),
        }
    }

    fn list<'a>(&mut self, node: &'a AstNode<'a>, l: &comrak::nodes::NodeList) -> Block {
        let start = (l.list_type == ListType::Ordered).then_some(l.start as u64);
        self.list_depth += 1;
        // A bullet stays on the left, its text too (C184).
        self.centers.push(false);
        let mut items = Vec::new();
        for (i, item) in node.children().enumerate() {
            let task = match &item.data.borrow().value {
                NodeValue::TaskItem(t) => Some(t.symbol.is_some()),
                _ => None,
            };
            // Two items copy onto two lines; so does a sublist.
            if i > 0 || self.list_depth > 1 {
                self.next_sep = Some("\n");
            }
            items.push(Item { task, body: self.blocks(item) });
        }
        self.list_depth -= 1;
        self.centers.pop();
        // An empty item has not consumed its separator: it does not carry over to the next
        // block, even in the parent item.
        self.next_sep = None;
        Block::List { start, items }
    }

    /// The front matter, `---` delimiters included: a table if each
    /// value is a scalar or a list of scalars, its YAML otherwise (C79).
    fn front_matter_block(&mut self, raw: &str) -> Option<Block> {
        let mut lines: Vec<&str> = raw.trim_end().lines().collect();
        if lines.len() < 2 {
            return None;
        }
        lines.pop();
        let body = lines[1..].join("\n");
        if body.trim().is_empty() {
            return None;
        }
        match front_matter_rows(&body) {
            Some(rows) if rows.is_empty() => None,
            Some(rows) => {
                let rows = rows
                    .into_iter()
                    .enumerate()
                    .map(|(r, (key, value))| {
                        if r > 0 {
                            self.next_sep = Some("\n");
                        }
                        let key = self.leaf(plain(&key));
                        self.next_sep = Some("\t");
                        let value = self.leaf(plain(&value));
                        Row { header: false, cells: vec![key, value] }
                    })
                    .collect();
                Some(Block::Table { align: vec![Align::None, Align::None], rows })
            }
            None => {
                let text = syntax::highlight_within("yaml", &body, &mut self.budget);
                let leaf = self.leaf(text);
                Some(Block::Code { lang: Some("yaml".into()), leaf })
            }
        }
    }

    fn table<'a>(&mut self, node: &'a AstNode<'a>, alignments: &[TableAlignment]) -> Block {
        let align = alignments
            .iter()
            .map(|a| match a {
                TableAlignment::None => Align::None,
                TableAlignment::Left => Align::Left,
                TableAlignment::Center => Align::Center,
                TableAlignment::Right => Align::Right,
            })
            .collect();
        let mut rows = Vec::new();
        for (r, row) in node.children().enumerate() {
            let header = matches!(&row.data.borrow().value, NodeValue::TableRow(h) if h.header);
            let mut cells = Vec::new();
            for (c, cell) in row.children().enumerate() {
                if c > 0 {
                    self.next_sep = Some("\t");
                } else if r > 0 {
                    self.next_sep = Some("\n");
                }
                cells.push(self.leaf(inline_text(cell)));
            }
            rows.push(Row { header, cells });
        }
        Block::Table { align, rows }
    }
}

/// The plain text of a node, without HTML tags: the one the anchor is derived from.
fn plain_text<'a>(node: &'a AstNode<'a>) -> String {
    let mut out = String::new();
    for child in node.descendants().skip(1) {
        match &child.data.borrow().value {
            NodeValue::Text(s) => out.push_str(s),
            NodeValue::Code(c) => out.push_str(&c.literal),
            NodeValue::Math(m) => out.push_str(&m.literal),
            NodeValue::SoftBreak | NodeValue::LineBreak => out.push(' '),
            _ => {}
        }
    }
    out
}

/// The image of a paragraph that contains only it: (source, alt text).
fn lone_image<'a>(paragraph: &'a AstNode<'a>) -> Option<(String, String)> {
    let mut children = paragraph.children();
    let (only, None) = (children.next()?, children.next()) else {
        return None;
    };
    let NodeValue::Image(link) = &only.data.borrow().value else {
        return None;
    };
    Some((link.url.clone(), plain_text(only)))
}

/// The GitHub alert of an Obsidian callout type, by the nearest colour, and
/// whether it is one of GitHub's five, whose label the view knows (C162).
fn callout_kind(name: &str) -> (AlertKind, bool) {
    let kind = match name {
        "note" | "info" | "todo" | "quote" | "cite" => AlertKind::Note,
        "tip" | "hint" | "abstract" | "summary" | "tldr" | "success" | "check" | "done" => AlertKind::Tip,
        "important" | "example" => AlertKind::Important,
        "warning" | "caution" | "attention" | "question" | "help" | "faq" => AlertKind::Warning,
        "failure" | "fail" | "missing" | "danger" | "error" | "bug" => AlertKind::Caution,
        _ => AlertKind::Note,
    };
    (kind, ["note", "tip", "important", "warning"].contains(&name))
}

/// The `![[embed]]` of a paragraph that contains only it: (target, label).
fn lone_embed<'a>(paragraph: &'a AstNode<'a>) -> Option<(String, String)> {
    let mut children = paragraph.children();
    let (only, None) = (children.next()?, children.next()) else {
        return None;
    };
    let NodeValue::WikiLink(link) = &only.data.borrow().value else {
        return None;
    };
    link.embed.then(|| (link.url.clone(), plain_text(only)))
}

/// An image, by the extension of its name (C159); another embedded file is a
/// link (C161).
fn is_image(name: &str) -> bool {
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e).to_ascii_lowercase();
    ["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "avif"].contains(&ext.as_str())
}

/// `300` or `300x200`: a width, and a height, in px (C159, C160).
fn size(s: &str) -> Option<(f32, Option<f32>)> {
    let px = |v: &str| v.trim().parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.);
    match s.split_once('x') {
        Some((w, h)) => Some((px(w)?, Some(px(h)?))),
        None => Some((px(s)?, None)),
    }
}

/// The alt text of `![text|300](x)`, and the size after its last bar; without
/// a size there, the alt text whole (C160).
fn sized_alt(alt: String) -> (String, Option<f32>, Option<f32>) {
    match alt.rsplit_once('|').and_then(|(text, s)| Some((text, size(s)?))) {
        Some((text, (w, h))) => (text.to_owned(), Some(w), h),
        None => (alt, None, None),
    }
}

/// The URL of a `[[target]]`: `wiki:note#anchor`, the heading written in clear
/// turned into its anchor; `[[#Heading]]`, an anchor of this document (C157).
fn wiki_url(target: &str) -> String {
    let (file, heading) = target.split_once('#').map_or((target, None), |(f, h)| (f, Some(h)));
    let anchor = heading.map(|h| Anchorizer::new().anchorize(h.trim()));
    match (file.trim(), anchor) {
        ("", Some(a)) => format!("#{a}"),
        (f, Some(a)) => format!("{WIKI}{f}#{a}"),
        (f, None) => format!("{WIKI}{f}"),
    }
}

/// Each image source of `blocks`, at any depth, for `f` to rewrite (C159).
pub fn image_sources(blocks: &mut [Block], f: &mut impl FnMut(&mut String)) {
    for block in blocks {
        match block {
            Block::Image { src, dark, .. } => {
                f(src);
                if let Some(dark) = dark {
                    f(dark);
                }
            }
            Block::Quote(body) | Block::Alert { body, .. } | Block::Footnote { body, .. } => image_sources(body, f),
            Block::List { items, .. } => items.iter_mut().for_each(|i| image_sources(&mut i.body, f)),
            _ => {}
        }
    }
}

/// Where to find an image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageSrc {
    Local(PathBuf),
    /// Not loaded: its alt text is shown instead.
    Remote(String),
}

/// Resolves the source of an image written in a document of the `dir` folder:
/// relative → from `dir`, absolute → as is, `%20` and the like decoded;
/// `http(s)://` → remote.
pub fn resolve(src: &str, dir: &Path) -> ImageSrc {
    let lower = src.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return ImageSrc::Remote(src.to_owned());
    }
    let path = PathBuf::from(percent_decode(src.strip_prefix("file://").unwrap_or(src)));
    ImageSrc::Local(if path.is_absolute() { path } else { dir.join(path) })
}

/// Beyond this, a local image is not read: gpui reads the whole file.
pub const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

impl ImageSrc {
    /// The path to load, if the image can be loaded safely: a regular,
    /// local file of at most `MAX_IMAGE_BYTES`. `/dev/zero`, a folder,
    /// a FIFO or a huge file are not read.
    pub fn loadable(&self) -> Option<&Path> {
        let ImageSrc::Local(path) = self else {
            return None;
        };
        let meta = std::fs::metadata(path).ok()?;
        (meta.is_file() && meta.len() <= MAX_IMAGE_BYTES).then_some(path.as_path())
    }
}

/// The `http://` and `https://` URLs of a text, without the punctuation that
/// follows them (C69).
fn urls(s: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = ["https://", "http://"].iter().filter_map(|p| s[from..].find(p)).min() {
        let start = from + i;
        let len = s[start..].find(|c: char| c.is_whitespace() || "<>\"'`".contains(c)).unwrap_or(s.len() - start);
        let url = s[start..start + len].trim_end_matches(|c: char| ".,;:!?)]}".contains(c));
        let end = start + url.len();
        if url.len() > "https://".len() && !url.ends_with("//") {
            out.push(start..end);
        }
        from = start + len.max(1);
    }
    out
}

/// `%20` and the like decoded; anything else as it is.
pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok());
        match (bytes[i], hex.and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(b)) => {
                out.push(b);
                i += 3;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

/// `64` or `64px`; a percentage is not a size in px.
fn px_value(value: Option<&str>) -> Option<f32> {
    let v = value?;
    v.trim().trim_end_matches("px").parse().ok().filter(|v: &f32| v.is_finite() && *v > 0.)
}

/// A lone comment, nothing around it: `<!-- a --> text <!-- b -->` is not one.
fn is_comment(html: &str) -> bool {
    let body = html.trim().strip_prefix("<!--").and_then(|r| r.strip_suffix("-->"));
    body.is_some_and(|b| !b.contains("-->"))
}

/// What Maud does with an inline HTML tag.
#[derive(Debug, PartialEq)]
enum Tag {
    /// `<br>`: a line break.
    Break,
    /// `<kbd>` / `</kbd>`: code-styled text between the two.
    Kbd { open: bool },
    /// Tag removed, its text kept (`<sub>`, `<sup>`), or comment.
    Drop,
    /// Everything else: shown as is.
    Literal,
}

fn tag(html: &str) -> Tag {
    if is_comment(html) {
        return Tag::Drop;
    }
    let inner = html.trim().trim_start_matches('<').trim_end_matches('>');
    let (open, inner) = match inner.strip_prefix('/') {
        Some(rest) => (false, rest),
        None => (true, inner),
    };
    let name: String = inner.chars().take_while(char::is_ascii_alphanumeric).collect();
    // The name ends at a space, a `/` or the end: `<br-x>` is not `<br>`.
    let rest = &inner[name.len()..];
    if !(rest.is_empty() || rest.starts_with(|c: char| c.is_whitespace() || c == '/')) {
        return Tag::Literal;
    }
    match name.to_ascii_lowercase().as_str() {
        "br" => Tag::Break,
        "kbd" => Tag::Kbd { open },
        "sub" | "sup" => Tag::Drop,
        _ => Tag::Literal,
    }
}

/// The leaf of a block formula: its source between two `$$` lines.
fn math_block(tex: &str) -> Text {
    let mut t = Text::default();
    t.push(&format!("$$\n{}\n$$", tex.trim()), &Style { code: true, ..Style::default() });
    t
}

/// The source of a `$$…$$` formula alone in its paragraph.
fn lone_display_math<'a>(node: &'a AstNode<'a>) -> Option<String> {
    let mut children = node.children();
    let only = children.next()?;
    if children.next().is_some() {
        return None;
    }
    match &only.data.borrow().value {
        NodeValue::Math(m) if m.display_math => Some(m.literal.clone()),
        _ => None,
    }
}

/// The key / value rows of a front matter, if each value is a
/// scalar or a list of scalars (joined by ", "); `None` otherwise (C79).
fn front_matter_rows(yaml: &str) -> Option<Vec<(String, String)>> {
    use yaml_rust2::{Yaml, YamlLoader};
    fn scalar(y: &Yaml) -> Option<String> {
        match y {
            Yaml::String(s) | Yaml::Real(s) => Some(s.clone()),
            Yaml::Integer(i) => Some(i.to_string()),
            Yaml::Boolean(b) => Some(b.to_string()),
            Yaml::Null => Some(String::new()),
            _ => None,
        }
    }
    let docs = YamlLoader::load_from_str(yaml).ok()?;
    // Only comments: no rows.
    if docs.is_empty() {
        return Some(Vec::new());
    }
    let [Yaml::Hash(map)] = docs.as_slice() else { return None };
    map.iter()
        .map(|(k, v)| {
            let value = match v {
                Yaml::Array(items) => items.iter().map(scalar).collect::<Option<Vec<_>>>()?.join(", "),
                v => scalar(v)?,
            };
            Some((scalar(k)?, value))
        })
        .collect()
}

/// An unstyled text.
fn plain(s: &str) -> Text {
    let mut t = Text::default();
    t.push(s, &Style::default());
    t
}

fn literal(s: &str) -> Text {
    let mut t = Text::default();
    t.push(s, &Style { code: true, ..Style::default() });
    t
}

fn inline_text<'a>(node: &'a AstNode<'a>) -> Text {
    let mut text = Text::default();
    collect_inlines(node, &Style::default(), &mut text);
    // A hidden `^id` or `%%comment%%` at the end leaves no space (C163, C165).
    if node.last_child().is_some_and(|c| is_hidden(&c.data.borrow().value)) {
        trim_end(&mut text);
    }
    text
}

fn trim_end(text: &mut Text) {
    truncate(text, text.content.trim_end().len());
}

fn truncate(text: &mut Text, end: usize) {
    text.content.truncate(end);
    while text.spans.pop_if(|s| s.range.start >= end).is_some() {}
    if let Some(last) = text.spans.last_mut() {
        last.range.end = last.range.end.min(end);
    }
}

/// The style of the text in an inline tag, `style` being the one around it.
fn styled(name: &str, attributes: &html::Attributes, mut style: Style) -> Style {
    match name {
        "strong" | "b" => style.strong = true,
        "em" | "i" => style.emphasis = true,
        "code" | "kbd" => style.code = true,
        "a" => style.link = attributes.get("href").map(str::to_owned),
        _ => {}
    }
    style
}

/// `s` as HTML shows it: each run of blanks is one space, none at the start of
/// a line; a no-break space is not a blank.
fn push_collapsed(text: &mut Text, s: &str, style: &Style) {
    let mut blank = text.content.is_empty() || text.content.ends_with([' ', '\n']);
    let mut shown = String::with_capacity(s.len());
    for c in s.chars() {
        if !c.is_ascii_whitespace() {
            shown.push(c);
        } else if !blank {
            shown.push(' ');
        }
        blank = c.is_ascii_whitespace();
    }
    text.push(&shown, style);
}

/// What Obsidian's flavor hides: a block id, a comment (C163, C165).
fn is_hidden(value: &NodeValue) -> bool {
    matches!(value, NodeValue::BlockId(_) | NodeValue::CommentInline(_) | NodeValue::MultilineComment(_))
}

/// A paragraph of nothing but hidden marks, and blanks between them (C163).
fn only_hidden<'a>(paragraph: &'a AstNode<'a>) -> bool {
    let mut hidden = false;
    for child in paragraph.children() {
        match &child.data.borrow().value {
            v if is_hidden(v) => hidden = true,
            NodeValue::Text(t) if t.trim().is_empty() => {}
            NodeValue::SoftBreak | NodeValue::LineBreak => {}
            _ => return false,
        }
    }
    hidden
}

fn collect_inlines<'a>(node: &'a AstNode<'a>, outer: &Style, out: &mut Text) {
    // `<kbd>` and `</kbd>` are two sibling nodes: the state lives as long as the siblings.
    let mut kbd = 0usize;
    for child in node.children() {
        let style = &Style { code: outer.code || kbd > 0, ..outer.clone() };
        let mut inner = style.clone();
        match &child.data.borrow().value {
            NodeValue::Text(s) => out.push(s, style),
            NodeValue::Code(c) => {
                let code = Style { code: true, ..style.clone() };
                if code.link.is_some() {
                    out.push(&c.literal, &code);
                } else {
                    // A URL in inline code is followed with a click (C69).
                    let mut at = 0;
                    for url in urls(&c.literal) {
                        out.push(&c.literal[at..url.start], &code);
                        let link = Style { link: Some(c.literal[url.clone()].to_string()), ..code.clone() };
                        out.push(&c.literal[url.clone()], &link);
                        at = url.end;
                    }
                    out.push(&c.literal[at..], &code);
                }
            }
            NodeValue::HtmlInline(s) => match tag(s) {
                Tag::Break => out.push("\n", style),
                Tag::Kbd { open: true } => kbd += 1,
                Tag::Kbd { open: false } => kbd = kbd.saturating_sub(1),
                Tag::Drop => {}
                Tag::Literal => out.push(s, style),
            },
            NodeValue::Math(m) => {
                let fence = if m.display_math { "$$" } else { "$" };
                out.push(&format!("{fence}{}{fence}", m.literal), &Style { math: true, ..style.clone() });
            }
            NodeValue::FootnoteReference(r) => {
                let link = Style { link: Some(format!("#fn-{}", r.name)), ..style.clone() };
                out.push(&format!("[{}]", r.ix), &link);
            }
            NodeValue::SoftBreak => out.push(" ", style),
            NodeValue::LineBreak => out.push("\n", style),
            NodeValue::Emph(_) => inner.emphasis = true,
            NodeValue::Strong(_) => inner.strong = true,
            NodeValue::Strikethrough(_) => inner.strike = true,
            NodeValue::Highlight => inner.highlight = true,
            NodeValue::Link(l) => inner.link = Some(l.url.clone()),
            // `[[note]]`, and an `![[embed]]` within text: a link (C155, C161).
            NodeValue::WikiLink(w) => inner.link = Some(wiki_url(&w.url)),
            _ => {}
        }
        collect_inlines(child, &inner, out);
    }
}
