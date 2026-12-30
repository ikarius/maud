//! Entity-relationship diagrams, read and drawn here: mermaid-rs-renderer 0.3.1
//! wraps an attribute before reading it, which loses words, and hides the crow's
//! feet under the entities. It still places the entities and routes the relations.

use std::collections::HashMap;
use std::fmt::Write;

use mermaid_rs_renderer::{DiagramKind, Direction, Edge, EdgeStyle, Graph, LayoutConfig, NodeShape, compute_layout};

use super::{Look, hex, theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cardinality {
    One,
    ZeroOrOne,
    OneOrMore,
    ZeroOrMore,
}

#[derive(Debug, Default, PartialEq)]
struct Attribute {
    kind: String,
    name: String,
    keys: Vec<String>,
    comment: String,
}

#[derive(Debug)]
struct Entity {
    id: String,
    title: String,
    attributes: Vec<Attribute>,
}

#[derive(Debug)]
struct Relation {
    from: usize,
    to: usize,
    ends: [Cardinality; 2],
    dotted: bool,
    /// The lines of the label.
    label: Vec<String>,
}

#[derive(Debug)]
struct Diagram {
    title: String,
    direction: Direction,
    entities: Vec<Entity>,
    relations: Vec<Relation>,
}

/// What is left to read of a source.
struct Cursor<'a>(&'a str);

impl<'a> Cursor<'a> {
    /// Skips the blanks, line ends included.
    fn skip(&mut self) {
        self.0 = self.0.trim_start();
    }

    /// Skips the blanks of the line.
    fn blanks(&mut self) {
        self.0 = self.0.trim_start_matches([' ', '\t']);
    }

    fn eat(&mut self, s: &str) -> bool {
        self.0.strip_prefix(s).map(|rest| self.0 = rest).is_some()
    }

    fn line_ends(&mut self) -> bool {
        self.blanks();
        self.0.is_empty() || self.0.starts_with('\n')
    }

    fn quoted(&mut self) -> Option<&'a str> {
        let (text, rest) = self.0.strip_prefix('"')?.split_once('"')?;
        self.0 = rest;
        Some(text)
    }

    fn take(&mut self, keep: impl Fn(char) -> bool) -> Option<&'a str> {
        let end = self.0.find(|c| !keep(c)).unwrap_or(self.0.len());
        let (text, rest) = self.0.split_at(end);
        self.0 = rest;
        (!text.is_empty()).then_some(text)
    }

    /// An entity's name. A hyphen belongs to it, unless it starts a line (`--`).
    fn name(&mut self) -> Option<&'a str> {
        if self.0.starts_with('"') {
            return self.quoted();
        }
        let mut end = 0;
        for (i, c) in self.0.char_indices() {
            let rest = &self.0[i..];
            let inside = c.is_alphanumeric() || matches!(c, '_' | '-' | '.');
            if !inside || ["--", "..", "-.", ".-"].iter().any(|l| rest.starts_with(l)) {
                break;
            }
            end = i + c.len_utf8();
        }
        let (text, rest) = self.0.split_at(end);
        self.0 = rest;
        (!text.is_empty()).then_some(text)
    }

    /// A cardinality, in signs or in words; the signs face the line, so they
    /// read the other way round at its other end.
    fn cardinality(&mut self) -> Option<Cardinality> {
        use Cardinality::*;
        const FORMS: [(&str, Cardinality); 22] = [
            ("||", One),
            ("|o", ZeroOrOne),
            ("o|", ZeroOrOne),
            ("}|", OneOrMore),
            ("|{", OneOrMore),
            ("}o", ZeroOrMore),
            ("o{", ZeroOrMore),
            ("one or zero", ZeroOrOne),
            ("zero or one", ZeroOrOne),
            ("one or more", OneOrMore),
            ("one or many", OneOrMore),
            ("many(1)", OneOrMore),
            ("many(0)", ZeroOrMore),
            ("1+", OneOrMore),
            ("0+", ZeroOrMore),
            ("zero or more", ZeroOrMore),
            ("zero or many", ZeroOrMore),
            ("only one", One),
            ("one", One),
            ("many", ZeroOrMore),
            ("1 ", One),
            ("1\t", One),
        ];
        self.blanks();
        FORMS.iter().find(|(s, _)| self.eat(s)).map(|f| f.1)
    }

    /// The line of a relation: dotted or not.
    fn line(&mut self) -> Option<bool> {
        self.blanks();
        [("--", false), ("..", true), ("-.", true), (".-", true), ("optionally to", true), ("to", false)]
            .iter()
            .find(|(s, _)| self.eat(s))
            .map(|l| l.1)
    }
}

/// `line` without the comment that ends it.
fn uncommented(line: &str) -> &str {
    let quotes = |i: usize| line[..i].matches('"').count();
    line.match_indices("%%").find(|(i, _)| quotes(*i) % 2 == 0).map_or(line, |(i, _)| line[..i].trim_end())
}

/// `text` with its `<br>` turned into line ends.
fn broken(text: &str) -> String {
    ["<br/>", "<br />", "<br>", "\\n"].iter().fold(text.to_owned(), |t, tag| t.replace(tag, "\n"))
}

/// `text` on one line.
fn joined(text: &str) -> String {
    broken(text).split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_key(word: &str) -> bool {
    ["PK", "FK", "UK"].iter().any(|k| k.eq_ignore_ascii_case(word))
}

/// The attributes up to the closing brace; `None` if one cannot be read.
fn attributes(c: &mut Cursor) -> Option<Vec<Attribute>> {
    let mut all = Vec::new();
    loop {
        c.skip();
        if c.eat("}") {
            return Some(all);
        }
        let word = |ch: char| !ch.is_whitespace() && !matches!(ch, '{' | '}' | '"');
        let mut a = Attribute { kind: c.take(word)?.to_owned(), ..Default::default() };
        // Between two `~`, a type may hold blanks: `Map~string, int~`.
        if a.kind.matches('~').count() % 2 == 1 {
            a.kind.push_str(c.take(|ch| !matches!(ch, '~' | '\n'))?);
            a.kind.push_str(c.take(word)?);
        }
        c.blanks();
        a.name = c.take(word)?.to_owned();
        if is_key(&a.kind) || is_key(&a.name) {
            return None;
        }
        loop {
            c.blanks();
            let end = c.0.find(|ch: char| !ch.is_alphanumeric() && ch != '_').unwrap_or(c.0.len());
            let (key, rest) = c.0.split_at(end);
            if !is_key(key) {
                break;
            }
            c.0 = rest;
            a.keys.push(key.to_ascii_uppercase());
            c.blanks();
            if !c.eat(",") {
                break;
            }
        }
        c.blanks();
        if c.0.starts_with('"') {
            a.comment = broken(c.quoted()?);
        }
        all.push(a);
    }
}

/// Whether `word` is a list of names, as `style` and `class` take.
fn is_list(word: &str) -> bool {
    word.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | ','))
}

/// Whether nothing follows the `;` that may end `line`.
fn alone(line: &str) -> bool {
    line.split_once(';').is_none_or(|(_, after)| after.trim().is_empty())
}

/// `source` read whole, or `None`: the engine then takes it (C197).
fn parse(source: &str) -> Option<Diagram> {
    let mut lines = source.lines().map(|l| uncommented(l.trim())).skip_while(|l| l.is_empty());
    let mut first = lines.next()?;
    let mut title = String::new();
    if first == "---" {
        let front: Vec<&str> = lines.by_ref().take_while(|l| *l != "---").collect();
        if let Some(t) = front.iter().find_map(|l| l.strip_prefix("title:")) {
            title = joined(t.trim().trim_matches(['"', '\'']));
        }
        first = lines.by_ref().find(|l| !l.is_empty())?;
    }
    if first != "erDiagram" {
        return None;
    }
    let body = lines.collect::<Vec<_>>().join("\n");
    let mut c = Cursor(&body);
    let mut d = Diagram { title, direction: Direction::TopDown, entities: Vec::new(), relations: Vec::new() };
    loop {
        c.skip();
        if c.0.is_empty() {
            return (!d.entities.is_empty()).then_some(d);
        }
        let (line, rest) = c.0.split_once('\n').unwrap_or((c.0, ""));
        let mut words = line.split_whitespace();
        match (words.next(), words.next(), words.next()) {
            (Some("direction"), Some(to), None) => {
                d.direction = match to {
                    "TB" | "TD" => Direction::TopDown,
                    "BT" => Direction::BottomTop,
                    "LR" => Direction::LeftRight,
                    "RL" => Direction::RightLeft,
                    _ => return None,
                };
                c.0 = rest;
                continue;
            }
            // The colors are the reader's (C18).
            (Some("style" | "classDef"), Some(names), Some(style)) if is_list(names) && style.contains(':') => {
                c.0 = alone(line).then_some(rest)?;
                continue;
            }
            (Some("class"), Some(names), Some(class)) if is_list(names) && is_list(class) && words.next().is_none() => {
                c.0 = rest;
                continue;
            }
            (Some("title"), Some(_), _) if !line.contains(['{', '|', '}']) => {
                d.title = joined(&line["title".len()..]);
                c.0 = rest;
                continue;
            }
            // Written for screen readers: Mermaid does not show them either.
            (Some("accDescr"), Some("{"), None) | (Some("accDescr{"), None, None) => {
                c.0 = rest.split_once('}')?.1;
                continue;
            }
            (Some(word), ..) if word.starts_with("accTitle:") || word.starts_with("accDescr:") => {
                c.0 = rest;
                continue;
            }
            _ => {}
        }
        let from = entity(&mut c, &mut d)?;
        c.blanks();
        if c.eat("{") {
            let more = attributes(&mut c)?;
            d.entities[from].attributes.extend(more);
        } else if !c.line_ends() {
            let left = c.cardinality()?;
            let dotted = c.line()?;
            let right = c.cardinality()?;
            c.blanks();
            let to = entity(&mut c, &mut d)?;
            c.blanks();
            let mut label = "";
            if c.eat(":") {
                c.blanks();
                label = if c.0.starts_with('"') { c.quoted()? } else { c.take(|ch| ch != '\n').unwrap_or("").trim() };
            }
            d.relations.push(Relation {
                from,
                to,
                ends: [left, right],
                dotted,
                label: broken(label).lines().map(joined).collect(),
            });
        }
        if !c.line_ends() {
            return None;
        }
    }
}

/// The entity named here, with its alias (`p[Person]`), added if it is new.
fn entity(c: &mut Cursor, d: &mut Diagram) -> Option<usize> {
    let id = c.name()?;
    let index = d.entities.iter().position(|e| e.id == id).unwrap_or_else(|| {
        d.entities.push(Entity { id: id.to_owned(), title: id.to_owned(), attributes: Vec::new() });
        d.entities.len() - 1
    });
    if c.eat("[") {
        let title = if c.0.starts_with('"') { c.quoted()? } else { c.take(|ch| !matches!(ch, ']' | '\n'))? };
        d.entities[index].title = joined(title);
        if !c.eat("]") {
            return None;
        }
    }
    if c.eat(":::") {
        c.take(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '-' | ','))?;
    }
    Some(index)
}

const PAD: f32 = 10.;
const ROW_PAD: f32 = 5.;
/// The widest line of a comment.
const COMMENT: f32 = 260.;
/// The widest line of a relation's label.
const LABEL: f32 = 200.;
/// How far a cardinality goes from the entity, and the room kept around the
/// entity for it: the engine sees the entity with this room.
const SIGN: f32 = 20.;
const STUB: f32 = 28.;
/// The distance between two signs of a side, and from a sign to its ends.
const GAP: f32 = 22.;
const CORNER: f32 = 12.;

/// An entity laid out: the lines of its comments and the widths of its columns.
struct Card {
    width: f32,
    height: f32,
    head: f32,
    /// Type, name, keys, comment; zero for an empty column.
    columns: [f32; 4],
    rows: Vec<(f32, Vec<String>)>,
}

impl Card {
    /// Makes room for `ends` signs side by side, up to a point: a hub keeps its
    /// size, and its signs get closer.
    fn hold(&mut self, ends: usize, across: bool) {
        let room = 2. * CORNER + GAP * ends.clamp(1, 8).saturating_sub(1) as f32;
        if across {
            let more = (room - self.height).max(0.);
            self.head += more;
            self.height += more;
        } else {
            let more = (room - self.width).max(0.);
            self.width += more;
            if let Some(last) = self.columns.iter_mut().rev().find(|c| **c > 0.) {
                *last += more;
            }
        }
    }
}

/// The label of a relation laid out.
struct Label {
    width: f32,
    height: f32,
    lines: Vec<String>,
}

struct Text {
    size: f32,
    line: f32,
    family: String,
}

impl Text {
    /// The width of each of `texts`, in the font that draws them.
    fn widths(&self, texts: &[&str]) -> Vec<f32> {
        let mut svg = String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\">");
        for (i, t) in texts.iter().enumerate() {
            let _ = write!(svg, "<text id=\"t{i}\" {}>{}</text>", self.attributes(self.size), escape(t));
        }
        svg.push_str("</svg>");
        crate::raster::text_widths(&svg, texts.len())
    }

    fn attributes(&self, size: f32) -> String {
        format!("font-family=\"{}\" font-size=\"{size}\"", self.family)
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The width of each word of some texts, and of the blank between two.
struct Widths<'a> {
    words: HashMap<&'a str, f32>,
    blank: f32,
}

impl<'a> Widths<'a> {
    fn of(texts: impl Iterator<Item = &'a str>, t: &Text) -> Self {
        let mut words: Vec<&str> = texts.flat_map(str::split_whitespace).collect();
        words.sort_unstable();
        words.dedup();
        let widths = t.widths(&words);
        Self { words: words.into_iter().zip(widths).collect(), blank: t.size * 0.3 }
    }

    fn line(&self, line: &str) -> f32 {
        (line.split_whitespace().map(|w| self.words[w] + self.blank).sum::<f32>() - self.blank).max(0.)
    }

    /// `text` on lines of at most `max`, a word wider than that being alone on its own.
    fn wrap(&self, text: &str, max: f32) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for part in text.lines() {
            let (mut line, mut width) = (String::new(), 0.);
            for word in part.split_whitespace() {
                let more = self.words[word] + self.blank;
                if !line.is_empty() && width + more - self.blank > max {
                    lines.push(std::mem::take(&mut line));
                    width = 0.;
                }
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(word);
                width += more;
            }
            if !line.is_empty() {
                lines.push(line);
            }
        }
        lines
    }
}

fn badge_width(size: f32) -> f32 {
    size * 1.9
}

fn card(e: &Entity, text: &Text) -> Card {
    let mut texts: Vec<&str> = vec![&e.title];
    texts.extend(e.attributes.iter().flat_map(|a| [a.kind.as_str(), a.name.as_str()]));
    let widths = text.widths(&texts);
    let comments = Widths::of(e.attributes.iter().map(|a| a.comment.as_str()), text);
    let mut columns = [0f32; 4];
    let mut rows = Vec::new();
    for (i, a) in e.attributes.iter().enumerate() {
        let lines = comments.wrap(&a.comment, COMMENT);
        columns[0] = columns[0].max(widths[1 + 2 * i]);
        columns[1] = columns[1].max(widths[2 + 2 * i]);
        columns[2] = columns[2].max(a.keys.len() as f32 * (badge_width(text.size) + 4.) - 4.);
        columns[3] = lines.iter().map(|l| comments.line(l)).fold(columns[3], f32::max);
        rows.push((lines.len().max(1) as f32 * text.line + 2. * ROW_PAD, lines));
    }
    let table: f32 = columns.iter().filter(|c| **c > 0.).map(|c| c + 2. * PAD).sum();
    let width = table.max(widths[0] + 4. * PAD).max(80.);
    // What the title asks beyond the table goes to the last column.
    if let Some(last) = columns.iter_mut().rev().find(|c| **c > 0.) {
        *last += width - table;
    }
    let head = text.line + 2. * PAD;
    Card { width, height: head + rows.iter().map(|r| r.0).sum::<f32>(), head, columns, rows }
}

type Point = (f32, f32);

/// The top-left corner of each entity, and the way of each relation: the
/// engine's, around boxes of the sizes of `cards`.
fn place(d: &Diagram, cards: &[Card], labels: &[Label], look: &Look) -> (Vec<Point>, Vec<Vec<Point>>) {
    // A line of label is one pixel high, and no padding is added: a label then
    // gives its box its size.
    let mut theme = theme(look);
    theme.font_size = 16.;
    let mut config = LayoutConfig {
        node_padding_x: 0.,
        node_padding_y: 0.,
        label_line_height: 1. / 16.,
        max_label_width_chars: usize::MAX / 1024,
        ..LayoutConfig::default()
    };
    // Otherwise the engine tightens the ranks of small entities.
    config.flowchart.auto_spacing.enabled = false;
    let empty = || {
        let mut g = Graph::new();
        g.kind = DiagramKind::Er;
        g
    };
    let mut single = empty();
    single.ensure_node("n", Some("i".repeat(200)), Some(NodeShape::Rectangle));
    let unit = compute_layout(&single, &theme, &config).nodes["n"].width / 200.;
    let across = matches!(d.direction, Direction::LeftRight | Direction::RightLeft);
    // Along the ranks, room for the labels of the relations between two entities.
    let mut stacks: HashMap<(usize, usize), f32> = HashMap::new();
    for (r, l) in d.relations.iter().zip(labels) {
        let stack = stacks.entry((r.from.min(r.to), r.from.max(r.to))).or_default();
        *stack = if across { stack.max(l.width) } else { *stack + l.height + 2. };
    }
    let stack = stacks.values().copied().fold(0., f32::max);
    // The engine takes a fifth off the spacings of these diagrams.
    config.rank_spacing = (2. * PAD + stack) / 0.8;
    config.node_spacing = 2. * PAD / 0.8;
    let mut graph = empty();
    graph.direction = d.direction;
    // Names of its own: the entities' are free text.
    let id = |i: usize| format!("e{i:05}");
    for (i, c) in cards.iter().enumerate() {
        let mut label = "i".repeat(((c.width + 2. * STUB) / unit).ceil() as usize);
        label.push_str(&"\n".repeat(((c.height + 2. * STUB).ceil() as usize).saturating_sub(1)));
        graph.ensure_node(&id(i), Some(label), Some(NodeShape::Rectangle));
    }
    for r in &d.relations {
        graph.edges.push(Edge {
            from: id(r.from),
            to: id(r.to),
            label: None,
            start_label: None,
            end_label: None,
            directed: false,
            arrow_start: false,
            arrow_end: false,
            arrow_start_kind: None,
            arrow_end_kind: None,
            start_decoration: None,
            end_decoration: None,
            style: EdgeStyle::Solid,
        });
    }
    let layout = compute_layout(&graph, &theme, &config);
    let corners = cards.iter().enumerate().map(|(i, c)| {
        let n = &layout.nodes[&id(i)];
        (n.x + (n.width - c.width) / 2., n.y + (n.height - c.height) / 2.)
    });
    (corners.collect(), layout.edges.iter().map(|e| e.points.clone()).collect())
}

/// The SVG of `source`, or `None` if it is not an entity-relationship diagram
/// that can be read whole.
pub(super) fn svg(source: &str, look: &Look) -> Option<String> {
    let d = parse(source)?;
    let theme = theme(look);
    let size = theme.font_size;
    let text = Text { size, line: size * 1.4, family: escape(&theme.font_family) };
    let mut cards: Vec<Card> = d.entities.iter().map(|e| card(e, &text)).collect();
    for (i, c) in cards.iter_mut().enumerate() {
        let ends = d.relations.iter().map(|r| usize::from(r.from == i) + usize::from(r.to == i)).sum();
        c.hold(ends, matches!(d.direction, Direction::LeftRight | Direction::RightLeft));
    }
    let words = Widths::of(d.relations.iter().flat_map(|r| r.label.iter().map(String::as_str)), &text);
    let label = |r: &Relation| {
        let lines: Vec<String> = r.label.iter().flat_map(|l| words.wrap(l, LABEL)).collect();
        let width = lines.iter().map(|l| words.line(l)).fold(0., f32::max);
        Label { width: width + 8., height: lines.len() as f32 * text.line, lines }
    };
    let labels: Vec<Label> = d.relations.iter().map(label).collect();
    let (corners, ways) = place(&d, &cards, &labels, look);
    Some(draw(&d, &cards, &corners, &ways, &labels, &text, look))
}

/// A rectangle: left, top, right, bottom.
type Rect = (f32, f32, f32, f32);

/// Where a way that starts at `p`, around the entity `r`, leaves the entity, and
/// the way out from there; clear of the round corners, for the sign.
fn border(r: Rect, p: Point) -> (Point, Point) {
    let (x, y) = (p.0.clamp(r.0 + CORNER, r.2 - CORNER), p.1.clamp(r.1 + CORNER, r.3 - CORNER));
    let sides = [
        ((x, r.1), (0., -1.), r.1 - p.1),
        ((x, r.3), (0., 1.), p.1 - r.3),
        ((r.0, y), (-1., 0.), r.0 - p.0),
        ((r.2, y), (1., 0.), p.0 - r.2),
    ];
    let side = sides.into_iter().reduce(|a, b| if b.2 > a.2 { b } else { a }).unwrap();
    (side.0, side.1)
}

/// Puts two facing ends that are nearly opposite right in front of each other.
fn straighten(ends: &mut [(Point, Point); 2], boxes: [Rect; 2]) {
    let [(a, out), (b, back)] = *ends;
    if (out.0, out.1) != (-back.0, -back.1) {
        return;
    }
    let vertical = out.0 == 0.;
    let (from, to) = if vertical { (a.0, b.0) } else { (a.1, b.1) };
    let middle = (from + to) / 2.;
    let within = |r: Rect| {
        let (low, high) = if vertical { (r.0, r.2) } else { (r.1, r.3) };
        middle >= low + CORNER && middle <= high - CORNER
    };
    if (from - to).abs() > 16. || !boxes.into_iter().all(within) {
        return;
    }
    for (p, _) in ends {
        if vertical {
            p.0 = middle;
        } else {
            p.1 = middle;
        }
    }
}

/// The sign of `c`, at the edge `at` of an entity, `out` being the way out.
fn sign(c: Cardinality, at: Point, out: Point, ink: &str, background: &str) -> String {
    let p = |along: f32, across: f32| {
        format!("{:.1} {:.1}", at.0 + out.0 * along - out.1 * across, at.1 + out.1 * along + out.0 * across)
    };
    let bar = |along: f32| format!("M {} L {} ", p(along, -6.), p(along, 6.));
    // The toes touch the entity.
    let foot = format!("M {} L {} L {} ", p(0., -7.), p(11., 0.), p(0., 7.));
    let (path, ring) = match c {
        Cardinality::One => (bar(7.) + &bar(12.), None),
        Cardinality::ZeroOrOne => (bar(7.), Some(15.)),
        Cardinality::OneOrMore => (foot + &bar(15.), None),
        Cardinality::ZeroOrMore => (foot, Some(15.5)),
    };
    let ring = ring.map_or(String::new(), |along| {
        let (x, y) = (at.0 + out.0 * along, at.1 + out.1 * along);
        format!("<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"4.5\" fill=\"{background}\"/>")
    });
    format!("<g class=\"{c:?}\" fill=\"none\" stroke=\"{ink}\" stroke-width=\"1.3\"><path d=\"{path}\"/>{ring}</g>")
}

/// Moves apart the signs on one side of an entity, as far as it has room.
fn spread(d: &Diagram, boxes: &[Rect], ends: &mut [[(Point, Point); 2]]) {
    for (entity, r) in boxes.iter().enumerate() {
        for side in [(0., -1.), (0., 1.), (-1., 0.), (1., 0.)] {
            let vertical = side.0 == 0.;
            let (low, high) = if vertical { (r.0 + CORNER, r.2 - CORNER) } else { (r.1 + CORNER, r.3 - CORNER) };
            let place = |p: Point| if vertical { p.0 } else { p.1 };
            let mut here: Vec<(usize, usize)> = (0..ends.len())
                .flat_map(|i| [(i, 0), (i, 1)])
                .filter(|&(i, e)| [d.relations[i].from, d.relations[i].to][e] == entity && ends[i][e].1 == side)
                .collect();
            here.sort_by(|a, b| place(ends[a.0][a.1].0).total_cmp(&place(ends[b.0][b.1].0)));
            let gap = GAP.min((high - low) / here.len().saturating_sub(1).max(1) as f32);
            let mut at: Vec<f32> = here.iter().map(|&(i, e)| place(ends[i][e].0)).collect();
            for k in 1..at.len() {
                at[k] = at[k].max(at[k - 1] + gap);
            }
            let mut limit = high;
            for a in at.iter_mut().rev() {
                *a = a.min(limit);
                limit = *a - gap;
            }
            for (&(i, e), a) in here.iter().zip(at) {
                let p = &mut ends[i][e].0;
                *(if vertical { &mut p.0 } else { &mut p.1 }) = a;
            }
        }
    }
}

/// Whether the line from `a` to `b` goes over `r`.
fn crosses(a: Point, b: Point, r: Rect) -> bool {
    let (mut enter, mut leave) = (0f32, 1f32);
    for (from, to, low, high) in [(a.0, b.0, r.0, r.2), (a.1, b.1, r.1, r.3)] {
        let step = to - from;
        if step.abs() < 1e-3 {
            if from <= low || from >= high {
                return false;
            }
            continue;
        }
        let (one, two) = ((low - from) / step, (high - from) / step);
        enter = enter.max(one.min(two));
        leave = leave.min(one.max(two));
    }
    enter < leave
}

/// The shortest way from `a` to `b` that is `clear`, along the sides of the
/// entities. `channels`: the lines (vertical or not) that other detours took.
fn detour(
    boxes: &[Rect],
    a: Point,
    b: Point,
    channels: &mut Vec<(bool, f32)>,
    clear: impl Fn(&[Point]) -> bool,
) -> Option<Vec<Point>> {
    let free = |vertical: bool, at: &f32| !channels.iter().any(|c| c.0 == vertical && (c.1 - at).abs() < 10.);
    let rooms = [0., 12., 24., 36.].map(|more| STUB + 8. + more);
    let lines = |low: fn(&Rect) -> f32, high: fn(&Rect) -> f32, vertical: bool| -> Vec<f32> {
        let all = boxes.iter().flat_map(|r| rooms.map(|room| [low(r) - room, high(r) + room])).flatten();
        all.filter(|at| free(vertical, at)).collect()
    };
    let (xs, ys) = (lines(|r| r.0, |r| r.2, true), lines(|r| r.1, |r| r.3, false));
    type Way = (Vec<Point>, Vec<(bool, f32)>);
    let length = |w: &Way| w.0.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum::<f32>();
    let shortest = |mut ways: Vec<Way>| {
        ways.sort_by(|v, w| length(v).total_cmp(&length(w)));
        ways.into_iter().find(|w| clear(&w.0))
    };
    let down = xs.iter().map(|&x| (vec![a, (x, a.1), (x, b.1), b], vec![(true, x)]));
    let across = ys.iter().map(|&y| (vec![a, (a.0, y), (b.0, y), b], vec![(false, y)]));
    let two = shortest(down.chain(across).collect());
    // One more corner, where the ranks are uneven; not on the largest schemas,
    // for its cost.
    let three = || {
        let both = xs.iter().flat_map(|&x| ys.iter().map(move |&y| (x, y)));
        let ways = both.flat_map(|(x, y)| {
            let used = vec![(true, x), (false, y)];
            [(vec![a, (x, a.1), (x, y), (b.0, y), b], used.clone()), (vec![a, (a.0, y), (x, y), (x, b.1), b], used)]
        });
        shortest(ways.collect())
    };
    let (way, used) = two.or_else(|| (boxes.len() <= 40).then(three).flatten())?;
    channels.extend(used);
    Some(way)
}

/// The ends of each relation and its way between them: the engine's, or one
/// around the entities where the engine's goes over one of them.
fn route(d: &Diagram, boxes: &[Rect], ways: &[Vec<Point>]) -> (Vec<[(Point, Point); 2]>, Vec<Vec<Point>>) {
    let mut ends: Vec<_> = d
        .relations
        .iter()
        .zip(ways)
        .map(|(r, way)| {
            let (from, to) = (boxes[r.from], boxes[r.to]);
            let first = way.first().copied().unwrap_or((from.2, from.3));
            let last = way.last().copied().unwrap_or((to.0, to.1));
            let mut ends = [border(from, first), border(to, last)];
            straighten(&mut ends, [from, to]);
            ends
        })
        .collect();
    spread(d, boxes, &mut ends);
    let clear = |route: &[Point]| {
        !route.windows(2).any(|w| boxes.iter().any(|b| crosses(w[0], w[1], (b.0 - 6., b.1 - 6., b.2 + 6., b.3 + 6.))))
    };
    let mut channels = Vec::new();
    let routes = ends.iter().zip(ways).map(|(ends, way)| {
        // Straight out of the entity, over the length of the sign.
        let [a, b] = ends.map(|(p, out)| (p.0 + out.0 * STUB, p.1 + out.1 * STUB));
        let mut inner = way.get(1..way.len().saturating_sub(1)).unwrap_or_default().to_vec();
        // The corners follow the ends that moved.
        for (end, stub, corner) in [(way.first(), a, 0), (way.last(), b, inner.len().saturating_sub(1))] {
            if let (Some(end), Some(p)) = (end, inner.get_mut(corner)) {
                if (p.0 - end.0).abs() < 1. {
                    p.0 = stub.0;
                } else if (p.1 - end.1).abs() < 1. {
                    p.1 = stub.1;
                }
            }
        }
        let between = |inner: Vec<Point>| [vec![a], inner, vec![b]].concat();
        let mut middle = between(inner);
        if !clear(&middle) {
            middle = detour(boxes, a, b, &mut channels, clear).unwrap_or(middle);
        }
        [vec![ends[0].0], middle, vec![ends[1].0]].concat()
    });
    let routes = routes.collect();
    (ends, routes)
}

/// The point at `part` (0 to 1) of the length of `way`.
fn along(way: &[Point], part: f32) -> Point {
    let length = |w: &[Point]| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
    let mut left = way.windows(2).map(length).sum::<f32>() * part;
    for w in way.windows(2) {
        let l = length(w);
        if left <= l && l > 0. {
            return (w[0].0 + (w[1].0 - w[0].0) * left / l, w[0].1 + (w[1].1 - w[0].1) * left / l);
        }
        left -= l;
    }
    way[way.len() - 1]
}

/// The area common to two rectangles.
fn overlap(a: Rect, b: Rect) -> f32 {
    (a.2.min(b.2) - a.0.max(b.0)).max(0.) * (a.3.min(b.3) - a.1.max(b.1)).max(0.)
}

/// The place of a label: on its relation, the nearest to the middle that is clear
/// of `taken`; then against it; failing that, where it covers the least.
fn beside(route: &[Point], l: &Label, taken: &[Rect]) -> Rect {
    let parts = (0..=22).flat_map(|i| [0.5 - i as f32 * 0.02, 0.5 + i as f32 * 0.02]);
    let (w, h) = (l.width / 2., l.height / 2.);
    let sides = [(0., 0.), (-w - 3., 0.), (w + 3., 0.), (0., -h - 3.), (0., h + 3.)];
    let mut best = (f32::MAX, (0., 0., 0., 0.));
    for (dx, dy) in sides {
        for part in parts.clone() {
            let (x, y) = along(route, part);
            let b = (x + dx - w, y + dy - h, x + dx + w, y + dy + h);
            let covered = taken.iter().map(|o| overlap(b, *o)).sum::<f32>();
            if covered < best.0 {
                best = (covered, b);
            }
            if covered == 0. {
                return b;
            }
        }
    }
    best.1
}

fn draw(
    d: &Diagram,
    cards: &[Card],
    corners: &[Point],
    ways: &[Vec<Point>],
    labels: &[Label],
    t: &Text,
    look: &Look,
) -> String {
    let [background, ink, muted, panel, rule] = [look.background, look.ink, look.muted, look.panel, look.rule].map(hex);
    let boxes: Vec<Rect> = cards.iter().zip(corners).map(|(c, p)| (p.0, p.1, p.0 + c.width, p.1 + c.height)).collect();
    let mut taken = boxes.clone();
    let mut body = String::new();
    let mut texts = String::new();
    let (ends, routes) = route(d, &boxes, ways);
    for ((r, route), ends) in d.relations.iter().zip(&routes).zip(ends) {
        let path: Vec<String> = route.iter().map(|p| format!("{:.1} {:.1}", p.0, p.1)).collect();
        let dash = if r.dotted { " stroke-dasharray=\"4 4\"" } else { "" };
        let _ = write!(
            body,
            "<path d=\"M {}\" fill=\"none\" stroke=\"{muted}\" stroke-width=\"1.3\"{dash}/>",
            path.join(" L ")
        );
        for (c, (at, out)) in r.ends.iter().zip(ends) {
            body.push_str(&sign(*c, at, out, &muted, &background));
            let tip = (at.0 + out.0 * SIGN, at.1 + out.1 * SIGN);
            taken.push((at.0.min(tip.0) - 7., at.1.min(tip.1) - 7., at.0.max(tip.0) + 7., at.1.max(tip.1) + 7.));
        }
    }
    for (route, l) in routes.iter().zip(labels).filter(|(_, l)| !l.lines.is_empty()) {
        let b = beside(route, l, &taken);
        taken.push(b);
        let _ = write!(
            texts,
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"{background}\"/>",
            b.0, b.1, l.width, l.height
        );
        for (i, line) in l.lines.iter().enumerate() {
            let middle = b.1 + (i as f32 + 0.5) * t.line;
            texts.push_str(&put(t, (b.0 + b.2) / 2., middle, "middle", &ink, line));
        }
    }
    for ((e, c), b) in d.entities.iter().zip(cards).zip(&boxes) {
        let _ = write!(
            body,
            "<g class=\"entity\"><rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"5\" fill=\"{background}\"/>",
            b.0, b.1, c.width, c.height
        );
        // The head: round at the top, and at the bottom too if it is alone.
        let foot = if c.rows.is_empty() { 5. } else { 0. };
        let _ = write!(
            body,
            "<path d=\"M {0:.1} {4:.1} V {5:.1} Q {0:.1} {1:.1} {6:.1} {1:.1} H {7:.1} Q {2:.1} {1:.1} {2:.1} {5:.1} V {4:.1} Q {2:.1} {3:.1} {8:.1} {3:.1} H {9:.1} Q {0:.1} {3:.1} {0:.1} {4:.1} Z\" fill=\"{panel}\"/>",
            b.0,
            b.1,
            b.2,
            b.1 + c.head,
            b.1 + c.head - foot,
            b.1 + 5.,
            b.0 + 5.,
            b.2 - 5.,
            b.2 - foot,
            b.0 + foot
        );
        body.push_str(&put(t, (b.0 + b.2) / 2., b.1 + c.head / 2., "middle", &ink, &e.title));
        let mut line = |x1: f32, y1: f32, x2: f32, y2: f32, class: &str| {
            let _ = write!(
                body,
                "<path class=\"{class}\" d=\"M {x1:.1} {y1:.1} L {x2:.1} {y2:.1}\" stroke=\"{rule}\" stroke-width=\"1\"/>"
            );
        };
        let mut xs = [0.; 4];
        let mut x = b.0;
        for (i, w) in c.columns.iter().enumerate().filter(|(_, w)| **w > 0.) {
            if x > b.0 {
                line(x, b.1 + c.head, x, b.3, "column");
            }
            xs[i] = x + PAD;
            x += w + 2. * PAD;
        }
        let mut y = b.1 + c.head;
        for (i, (height, _)) in c.rows.iter().enumerate() {
            line(b.0, y, b.2, y, if i == 0 { "head" } else { "row" });
            y += height;
        }
        let mut y = b.1 + c.head;
        for (a, (height, lines)) in e.attributes.iter().zip(&c.rows) {
            let middle = y + ROW_PAD + t.line / 2.;
            body.push_str(&put(t, xs[0], middle, "start", &muted, &a.kind));
            body.push_str(&put(t, xs[1], middle, "start", &ink, &a.name));
            for (i, key) in a.keys.iter().enumerate() {
                body.push_str(&badge(t, xs[2] + i as f32 * (badge_width(t.size) + 4.), middle, key));
            }
            for (i, l) in lines.iter().enumerate() {
                body.push_str(&put(t, xs[3], middle + i as f32 * t.line, "start", &ink, l));
            }
            y += height;
        }
        let _ = write!(
            body,
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"5\" fill=\"none\" stroke=\"{muted}\" stroke-width=\"1.2\"/></g>",
            b.0, b.1, c.width, c.height
        );
    }
    // Over the entities: a label is read whatever happens.
    body.push_str(&texts);
    if !d.title.is_empty() {
        let (left, top, right) =
            taken.iter().fold((f32::MAX, f32::MAX, f32::MIN), |a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2)));
        let top = routes.iter().flatten().fold(top, |a, p| a.min(p.1));
        let (middle, width) = ((left + right) / 2., t.widths(&[&d.title])[0]);
        taken.push((middle - width / 2., top - 2. * t.line, middle + width / 2., top));
        body.push_str(&put(t, middle, top - 1.5 * t.line, "middle", &ink, &d.title));
    }
    // Everything drawn, and a margin.
    let points = routes.into_iter().flatten().map(|p| (p.0, p.1, p.0, p.1));
    let all = taken.into_iter().chain(points).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)));
    let (x, y, right, bottom) = all.unwrap_or_default();
    let (x, y, w, h) = (x - 8., y - 8., (right - x + 16.).ceil(), (bottom - y + 16.).ceil());
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.1}\" height=\"{h:.1}\" viewBox=\"{x:.1} {y:.1} {w:.1} {h:.1}\"><rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" fill=\"{background}\"/>{body}</svg>"
    )
}

/// `s` written around the height `middle`.
fn put(t: &Text, x: f32, middle: f32, anchor: &str, color: &str, s: &str) -> String {
    let y = middle + t.size * 0.35;
    format!(
        "<text x=\"{x:.1}\" y=\"{y:.1}\" text-anchor=\"{anchor}\" {} fill=\"{color}\">{}</text>",
        t.attributes(t.size),
        escape(s)
    )
}

/// The badge of a key, in the engine's colors.
fn badge(t: &Text, x: f32, middle: f32, key: &str) -> String {
    let fill = match key {
        "PK" => "#1d4ed8",
        "FK" => "#0f766e",
        _ => "#7c3aed",
    };
    let (w, h, small) = (badge_width(t.size), t.size * 1.1, t.size * 0.75);
    format!(
        "<rect x=\"{x:.1}\" y=\"{:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" rx=\"{:.1}\" fill=\"{fill}\"/><text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" {} fill=\"#ffffff\">{key}</text>",
        middle - h / 2.,
        h / 2.,
        x + w / 2.,
        middle + small * 0.35,
        t.attributes(small)
    )
}

#[cfg(test)]
mod tests;
