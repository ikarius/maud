//! Le modèle de document de Maud.
//!
//! Le Markdown devient un arbre de blocs typés, indépendant de toute
//! interface : la vue n'en est qu'une projection, et tout ce qui se décide sur
//! le contenu se teste ici, sans fenêtre.
//!
//! Le texte vit dans les **feuilles** du document, une suite plate dans l'ordre
//! de lecture ; les blocs les désignent par leur numéro. La sélection, la copie
//! et plus tard la recherche lisent les feuilles, sans parcourir l'arbre.

use std::ops::Range;
use std::path::{Path, PathBuf};

use comrak::nodes::{AlertType, AstNode, ListType, NodeValue, TableAlignment};
use comrak::{Anchorizer, Arena, Options, parse_document};

pub mod diagram;
pub mod find;
pub mod lang;
pub mod math;
pub mod raster;
pub mod selection;
pub mod syntax;
#[cfg(test)]
mod tests;

/// L'indice d'une feuille dans `Document::leaves`.
pub type LeafId = usize;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Document {
    pub blocks: Vec<Block>,
    pub leaves: Vec<Leaf>,
    /// Le nombre de feuilles du front matter, les premières (C79).
    pub front_matter: usize,
}

/// Un texte du document, et ce qui le sépare du précédent quand on copie :
/// `\n\n` entre blocs, `\n` entre items de liste ou lignes de tableau, `\t`
/// entre cellules.
#[derive(Debug, Clone, PartialEq)]
pub struct Leaf {
    pub text: Text,
    pub sep: &'static str,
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
    /// Un diagramme ; la feuille est sa source (C51).
    Mermaid {
        leaf: LeafId,
    },
    /// Une formule en bloc ; la feuille est sa source, délimiteurs `$$` compris (C56).
    Math {
        leaf: LeafId,
    },
    Quote(Vec<Block>),
    /// `title` : le titre écrit par l'auteur, s'il y en a un.
    Alert {
        kind: AlertKind,
        title: Option<LeafId>,
        body: Vec<Block>,
    },
    /// `start` : `None` pour une liste à puces, le premier numéro sinon.
    List {
        start: Option<u64>,
        items: Vec<Item>,
    },
    Table {
        align: Vec<Align>,
        rows: Vec<Row>,
    },
    Rule,
    /// Une image seule dans son paragraphe ; `src` tel qu'écrit (voir
    /// `resolve`). D'un bloc HTML (C73) : `dark`, la source en thème sombre ;
    /// `width` et `height` en px ; `center`, centrée.
    Image {
        src: String,
        alt: String,
        dark: Option<String>,
        width: Option<f32>,
        height: Option<f32>,
        center: bool,
    },
    /// Une note de bas de page, numérotée dans l'ordre de première citation ;
    /// `name` est son nom dans la source, que vise l'appel `#fn-nom`.
    Footnote {
        number: u32,
        name: String,
        body: Vec<Block>,
    },
    /// Le front matter (C79) : un tableau clé / valeur, ou son YAML en bloc
    /// de code quand il ne tient pas dans un tableau.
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
    /// `Some(coché)` pour un item de tâche.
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

/// Du texte à plat, découpé en plages contiguës qui le couvrent entièrement.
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
    /// La catégorie syntaxique, dans un bloc de code coloré (C8).
    pub token: Option<syntax::Token>,
    /// Une formule inline : la plage est sa source, délimiteurs `$` compris (C56).
    pub math: bool,
}

/// La source LaTeX d'une formule, sans ses délimiteurs `$` ou `$$` (C56).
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
            // Deux formules accolées restent deux formules (C56).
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

pub fn parse(markdown: &str) -> Document {
    let arena = Arena::new();
    let root = parse_document(&arena, markdown, &options());
    let mut b = Builder { budget: syntax::BUDGET, ..Builder::default() };
    let blocks = b.blocks(root);
    Document { blocks, leaves: b.leaves, front_matter: b.front_matter }
}

fn options() -> Options<'static> {
    let mut o = Options::default();
    let e = &mut o.extension;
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
    /// Le séparateur de la prochaine feuille, quand un conteneur l'impose.
    next_sep: Option<&'static str>,
    list_depth: usize,
    footnotes: u32,
    /// Le temps d'analyse qui reste à la coloration du document (C44).
    budget: std::time::Duration,
}

impl Builder {
    fn leaf(&mut self, text: Text) -> LeafId {
        let sep = self.next_sep.take().unwrap_or("\n\n");
        let sep = if self.leaves.is_empty() { "" } else { sep };
        self.leaves.push(Leaf { text, sep });
        self.leaves.len() - 1
    }

    fn blocks<'a>(&mut self, node: &'a AstNode<'a>) -> Vec<Block> {
        let mut out = Vec::new();
        for child in node.children() {
            self.block(child, &mut out);
        }
        out
    }

    fn block<'a>(&mut self, node: &'a AstNode<'a>, out: &mut Vec<Block>) {
        let value = node.data.borrow().value.clone();
        match value {
            NodeValue::Heading(h) => {
                let text = inline_text(node);
                // Comme sur GitHub, l'ancre ignore les balises HTML.
                let anchor = self.anchors.anchorize(&plain_text(node));
                let leaf = self.leaf(text);
                out.push(Block::Heading { level: h.level, leaf, anchor });
            }
            NodeValue::Paragraph => match lone_image(node) {
                Some((src, alt)) => {
                    out.push(Block::Image { src, alt, dark: None, width: None, height: None, center: false })
                }
                // `$$x$$` seul dans son paragraphe : une formule en bloc.
                None if let Some(tex) = lone_display_math(node) => {
                    let leaf = self.leaf(math_block(&tex));
                    out.push(Block::Math { leaf });
                }
                None => {
                    let leaf = self.leaf(inline_text(node));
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
                let html = h.literal.trim_end_matches('\n');
                if let Some(image) = html_image(html) {
                    out.push(image);
                } else if !is_comment(html) {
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
                    // Type ajouté par une version future de comrak : une note.
                    _ => AlertKind::Note,
                };
                let title = a.title.as_deref().map(|t| {
                    let mut text = Text::default();
                    text.push(t, &Style::default());
                    self.leaf(text)
                });
                out.push(Block::Alert { kind, title, body: self.blocks(node) });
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
            // Conteneur inconnu : son contenu reste dans le document.
            _ => out.extend(self.blocks(node)),
        }
    }

    fn list<'a>(&mut self, node: &'a AstNode<'a>, l: &comrak::nodes::NodeList) -> Block {
        let start = (l.list_type == ListType::Ordered).then_some(l.start as u64);
        self.list_depth += 1;
        let mut items = Vec::new();
        for (i, item) in node.children().enumerate() {
            let task = match &item.data.borrow().value {
                NodeValue::TaskItem(t) => Some(t.symbol.is_some()),
                _ => None,
            };
            // Deux items se copient sur deux lignes ; une sous-liste aussi.
            if i > 0 || self.list_depth > 1 {
                self.next_sep = Some("\n");
            }
            items.push(Item { task, body: self.blocks(item) });
        }
        self.list_depth -= 1;
        // Un item vide n'a pas consommé son séparateur : il ne passe pas au bloc
        // suivant, même dans l'item parent.
        self.next_sep = None;
        Block::List { start, items }
    }

    /// Le front matter, délimiteurs `---` compris : un tableau si chaque
    /// valeur est un scalaire ou une liste de scalaires, sinon son YAML (C79).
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

/// Le texte brut d'un nœud, sans balises HTML : celui dont on tire l'ancre.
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

/// L'image d'un paragraphe qui ne contient qu'elle : (source, texte alternatif).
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

/// Où trouver une image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageSrc {
    Local(PathBuf),
    /// Pas chargée : son texte alternatif s'affiche à la place.
    Remote(String),
}

/// Résout la source d'une image écrite dans un document du dossier `dir` :
/// relative → depuis `dir`, absolue → telle quelle, `%20` et consorts décodés ;
/// `http(s)://` → distante.
pub fn resolve(src: &str, dir: &Path) -> ImageSrc {
    let lower = src.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return ImageSrc::Remote(src.to_owned());
    }
    let path = PathBuf::from(percent_decode(src.strip_prefix("file://").unwrap_or(src)));
    ImageSrc::Local(if path.is_absolute() { path } else { dir.join(path) })
}

/// Au-delà, une image locale n'est pas lue : gpui lit le fichier entier.
pub const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

impl ImageSrc {
    /// Le chemin à charger, si l'image peut l'être sans danger : un fichier
    /// ordinaire, local, d'au plus `MAX_IMAGE_BYTES`. `/dev/zero`, un dossier,
    /// une FIFO ou un fichier énorme ne se lisent pas.
    pub fn loadable(&self) -> Option<&Path> {
        let ImageSrc::Local(path) = self else {
            return None;
        };
        let meta = std::fs::metadata(path).ok()?;
        (meta.is_file() && meta.len() <= MAX_IMAGE_BYTES).then_some(path.as_path())
    }
}

/// Les URL `http://` et `https://` d'un texte, sans la ponctuation qui les
/// suit (C69).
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

pub(crate) fn percent_decode(s: &str) -> String {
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

/// Un commentaire seul, rien autour : `<!-- a --> texte <!-- b -->` n'en est pas un.
/// Un bloc HTML qui n'est qu'une image (C73) : une `<img>`, éventuellement
/// dans un `<picture>` (dont une `<source>` pour le thème sombre) et un `<p>`
/// ou un `<div>` (`align="center"`). Autre chose, et le bloc reste littéral.
fn html_image(html: &str) -> Option<Block> {
    let mut rest = html.trim();
    let (mut img, mut dark, mut center) = (None, None, false);
    while !rest.is_empty() {
        let tag = rest.strip_prefix('<')?;
        let end = tag.find('>')?;
        let (body, after) = (&tag[..end], &tag[end + 1..]);
        // Entre deux balises, rien que des blancs.
        rest = after.trim_start();
        let body = body.trim_end_matches('/').trim();
        let name = body.split_whitespace().next()?.to_ascii_lowercase();
        let attr = |key: &str| attribute(body, key);
        match name.as_str() {
            "/picture" | "/p" | "/div" | "picture" => {}
            "p" | "div" => center |= attr("align").is_some_and(|a| a.eq_ignore_ascii_case("center")),
            "source" => {
                let media = attr("media").unwrap_or_default().replace(' ', "");
                if media.contains("prefers-color-scheme:dark") {
                    dark = attr("srcset").and_then(|s| s.split([' ', ',']).next().map(str::to_owned));
                }
            }
            "img" if img.is_none() => {
                img = Some((
                    attr("src")?,
                    attr("alt").unwrap_or_default(),
                    px_value(attr("width")),
                    px_value(attr("height")),
                ))
            }
            _ => return None,
        }
    }
    let (src, alt, width, height) = img?;
    Some(Block::Image { src, alt, dark, width, height, center })
}

/// La valeur d'un attribut, entre guillemets doubles ou simples.
fn attribute(tag: &str, key: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(key) {
        let at = from + i;
        let before = lower[..at].chars().last();
        let after = lower[at + key.len()..].trim_start();
        if before.is_some_and(char::is_whitespace) && after.starts_with('=') {
            let value = after[1..].trim_start();
            let quote = value.chars().next().filter(|c| *c == '"' || *c == '\'')?;
            let start = tag.len() - value.len() + 1;
            let len = value[1..].find(quote)?;
            return Some(tag[start..start + len].to_string());
        }
        from = at + key.len();
    }
    None
}

/// `64` ou `64px` ; un pourcentage n'est pas une taille en px.
fn px_value(value: Option<String>) -> Option<f32> {
    let v = value?;
    v.trim().trim_end_matches("px").parse().ok().filter(|v: &f32| v.is_finite() && *v > 0.)
}

fn is_comment(html: &str) -> bool {
    let body = html.trim().strip_prefix("<!--").and_then(|r| r.strip_suffix("-->"));
    body.is_some_and(|b| !b.contains("-->"))
}

/// Ce que Maud fait d'une balise HTML inline.
#[derive(Debug, PartialEq)]
enum Tag {
    /// `<br>` : un saut de ligne.
    Break,
    /// `<kbd>` / `</kbd>` : du texte en style code entre les deux.
    Kbd { open: bool },
    /// Balise retirée, son texte gardé (`<sub>`, `<sup>`), ou commentaire.
    Drop,
    /// Tout le reste : affiché tel quel.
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
    // Le nom finit à une espace, un `/` ou la fin : `<br-x>` n'est pas `<br>`.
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

/// La feuille d'une formule en bloc : sa source entre deux lignes `$$`.
fn math_block(tex: &str) -> Text {
    let mut t = Text::default();
    t.push(&format!("$$\n{}\n$$", tex.trim()), &Style { code: true, ..Style::default() });
    t
}

/// La source d'une formule `$$…$$` seule dans son paragraphe.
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

/// Les lignes clé / valeur d'un front matter, si chaque valeur est un
/// scalaire ou une liste de scalaires (jointe par « , ») ; sinon `None` (C79).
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
    // Rien que des commentaires : aucune ligne.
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

/// Un texte sans style.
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
    text
}

fn collect_inlines<'a>(node: &'a AstNode<'a>, outer: &Style, out: &mut Text) {
    // `<kbd>` et `</kbd>` sont deux nœuds frères : l'état vit le temps de la fratrie.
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
                    // Une URL dans du code inline se suit d'un clic (C69).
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
            NodeValue::Link(l) => inner.link = Some(l.url.clone()),
            _ => {}
        }
        collect_inlines(child, &inner, out);
    }
}
