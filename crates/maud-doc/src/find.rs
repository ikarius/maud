//! La navigation dans un document : sa table des matières (C21) et la
//! recherche dans la page (C22).

use std::ops::Range;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::{Block, Document, LeafId};

/// Une entrée de la table des matières.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry<'a> {
    pub level: u8,
    pub leaf: LeafId,
    pub anchor: &'a str,
    pub text: &'a str,
}

/// Une occurrence trouvée : une plage d'octets de sa feuille.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub leaf: LeafId,
    pub range: Range<usize>,
}

impl Document {
    /// Tous les blocs, conteneurs compris, dans l'ordre du document : chaque
    /// conteneur avant ce qu'il contient.
    pub fn flat(&self) -> Vec<&Block> {
        fn walk<'a>(blocks: &'a [Block], out: &mut Vec<&'a Block>) {
            for b in blocks {
                out.push(b);
                match b {
                    Block::Quote(body) | Block::Alert { body, .. } | Block::Footnote { body, .. } => walk(body, out),
                    Block::List { items, .. } => items.iter().for_each(|i| walk(&i.body, out)),
                    Block::FrontMatter(inner) => walk(std::slice::from_ref(inner), out),
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.blocks, &mut out);
        out
    }

    /// Pour chaque bloc de premier niveau, la plage de ses feuilles : elles
    /// se suivent dans l'ordre de lecture, et un bloc sans feuille (filet,
    /// image) a une plage vide (C97).
    pub fn block_leaves(&self) -> Vec<std::ops::Range<LeafId>> {
        let mut out = vec![0..0; self.blocks.len()];
        let mut end = self.leaves.len();
        for (i, b) in self.blocks.iter().enumerate().rev() {
            let start = first_leaf(b).unwrap_or(end);
            out[i] = start..end;
            end = start;
        }
        out
    }

    /// La zone modifiée de `self` à `new` : la plage des blocs de premier
    /// niveau de `new` entre leurs parties communes du début et de la fin.
    /// Rien si rien n'a changé, ou si les modifications sont dispersées : un
    /// bloc de l'intérieur de la plage est resté identique à sa place (C110).
    pub fn changed_zone(&self, new: &Document) -> Option<std::ops::Range<usize>> {
        let (old_leaves, new_leaves) = (self.block_leaves(), new.block_leaves());
        // Deux blocs se valent par leur forme entière, attributs compris (case
        // cochée, niveau de titre…), et par le texte et les styles de leurs
        // feuilles (gras, lien…) ; pas par leur coloration, qui dépend d'un
        // budget de temps (C44).
        let same = |a: usize, b: usize| {
            let (ra, rb) = (old_leaves[a].clone(), new_leaves[b].clone());
            same_block(&self.blocks[a], ra.start, &new.blocks[b], rb.start)
                && ra.len() == rb.len()
                && self.leaves[ra].iter().zip(&new.leaves[rb]).all(|(x, y)| {
                    x.text.content == y.text.content && x.sep == y.sep && styles(&x.text) == styles(&y.text)
                })
        };
        let (n, m) = (self.blocks.len(), new.blocks.len());
        let head = (0..n.min(m)).take_while(|&i| same(i, i)).count();
        if head == n && head == m {
            return None;
        }
        let tail = (0..(n - head).min(m - head)).take_while(|&i| same(n - 1 - i, m - 1 - i)).count();
        let (old_end, new_end) = (n - tail, m - tail);
        // Même nombre de blocs de part et d'autre : un bloc intact au milieu
        // sépare deux zones.
        if old_end - head == new_end - head && (head + 1..new_end.saturating_sub(1)).any(|i| same(i, i)) {
            return None;
        }
        Some(head..new_end)
    }

    /// La feuille que vise un lien interne `#fragment` : un titre par son
    /// ancre, décodée, retrouvée en minuscules à défaut ; une note par son
    /// appel `fn-nom` (C66).
    pub fn target(&self, fragment: &str) -> Option<LeafId> {
        let wanted = crate::percent_decode(fragment);
        let flat = self.flat();
        if let Some(name) = wanted.strip_prefix("fn-") {
            let note = flat.iter().find_map(|b| match b {
                Block::Footnote { name: n, body, .. } if n == name => Some(body),
                _ => None,
            });
            if let Some(body) = note {
                return body.iter().find_map(first_leaf);
            }
        }
        let toc = self.toc();
        toc.iter()
            .find(|e| e.anchor == wanted)
            .or_else(|| toc.iter().find(|e| e.anchor.to_lowercase() == wanted.to_lowercase()))
            .map(|e| e.leaf)
    }

    /// Les titres dans l'ordre du document, citations, alertes, listes et
    /// notes comprises (C21).
    pub fn toc(&self) -> Vec<Entry<'_>> {
        self.flat()
            .into_iter()
            .filter_map(|b| match b {
                Block::Heading { level, leaf, anchor } => {
                    Some(Entry { level: *level, leaf: *leaf, anchor, text: &self.text(*leaf).content })
                }
                _ => None,
            })
            .collect()
    }

    /// Les occurrences de `query`, sans chevauchement, insensibles à la casse
    /// et aux accents, dans l'ordre des feuilles (C22). La source d'un
    /// diagramme, d'une formule en bloc ou inline, affichés en image, n'est pas
    /// cherchée.
    pub fn search(&self, query: &str) -> Vec<Found> {
        let needle: Vec<char> = query.chars().flat_map(fold).collect();
        if needle.is_empty() {
            return Vec::new();
        }
        // Les feuilles affichées en image (diagrammes, formules en bloc).
        let mut pictures = vec![false; self.leaves.len()];
        for b in self.flat() {
            if let Block::Mermaid { leaf } | Block::Math { leaf } = b {
                pictures[*leaf] = true;
            }
        }
        let mut out = Vec::new();
        for (leaf, l) in self.leaves.iter().enumerate() {
            if pictures[leaf] {
                continue;
            }
            let text = &l.text;
            // Chaque caractère plié, avec la plage du caractère d'origine.
            let hay: Vec<(char, Range<usize>)> =
                text.content.char_indices().flat_map(|(i, c)| fold(c).map(move |f| (f, i..i + c.len_utf8()))).collect();
            let mut i = 0;
            while i + needle.len() <= hay.len() {
                if hay[i..i + needle.len()].iter().map(|(c, _)| *c).eq(needle.iter().copied()) {
                    let range = hay[i].1.start..hay[i + needle.len() - 1].1.end;
                    let in_formula = text
                        .spans
                        .iter()
                        .any(|s| s.style.math && s.range.start < range.end && range.start < s.range.end);
                    // Au-delà de tout caractère touché : un « ß » plié en
                    // « ss » ne donne pas deux occurrences.
                    while i < hay.len() && hay[i].1.start < range.end {
                        i += 1;
                    }
                    if !in_formula {
                        out.push(Found { leaf, range });
                    }
                } else {
                    i += 1;
                }
            }
        }
        out
    }
}

/// Un caractère sans accents ni casse : « É » donne « e », « Œ » « oe ».
fn fold(c: char) -> impl Iterator<Item = char> {
    let wide: &[char] = match c {
        'œ' | 'Œ' => &['o', 'e'],
        'æ' | 'Æ' => &['a', 'e'],
        'ß' | 'ẞ' => &['s', 's'],
        _ => &[],
    };
    let base: Vec<char> = if wide.is_empty() {
        std::iter::once(c).nfd().filter(|c| !is_combining_mark(*c)).flat_map(char::to_lowercase).collect()
    } else {
        wide.to_vec()
    };
    base.into_iter()
}

/// Les styles d'un texte, coloration mise de côté : des plages contiguës de
/// même style se fondent (C110).
fn styles(text: &crate::Text) -> Vec<(std::ops::Range<usize>, crate::Style)> {
    let mut out: Vec<(std::ops::Range<usize>, crate::Style)> = Vec::new();
    for span in &text.spans {
        let style = crate::Style { token: None, ..span.style.clone() };
        match out.last_mut() {
            Some((range, last)) if *last == style && range.end == span.range.start => range.end = span.range.end,
            _ => out.push((span.range.clone(), style)),
        }
    }
    out
}

/// L'empreinte d'un bloc de premier niveau : sa forme et le texte de ses
/// feuilles, pour le retrouver dans une autre version du document (C113).
#[derive(Debug, Clone, PartialEq)]
pub struct Print {
    block: Block,
    base: LeafId,
    texts: Vec<(String, &'static str)>,
    index: usize,
    from_end: usize,
}

impl Document {
    /// L'empreinte du bloc `ix`.
    pub fn print(&self, ix: usize) -> Option<Print> {
        let leaves = self.block_leaves().get(ix)?.clone();
        Some(Print {
            block: self.blocks[ix].clone(),
            base: leaves.start,
            texts: self.leaves[leaves].iter().map(|l| (l.text.content.clone(), l.sep)).collect(),
            index: ix,
            from_end: self.blocks.len() - 1 - ix,
        })
    }

    /// Le bloc de `self` qui porte l'empreinte : au même rang, sinon au même
    /// rang depuis la fin, sinon le plus proche de son rang (C113).
    pub fn locate(&self, print: &Print) -> Option<usize> {
        let leaves = self.block_leaves();
        let n = self.blocks.len();
        let fits = |ix: usize| {
            let r = leaves[ix].clone();
            same_block(&print.block, print.base, &self.blocks[ix], r.start)
                && r.len() == print.texts.len()
                && self.leaves[r].iter().zip(&print.texts).all(|(l, (t, s))| &l.text.content == t && l.sep == *s)
        };
        let same_rank = (print.index < n).then_some(print.index);
        let from_end = n.checked_sub(print.from_end + 1);
        same_rank
            .into_iter()
            .chain(from_end)
            .find(|&ix| fits(ix))
            .or_else(|| (0..n).filter(|&ix| fits(ix)).min_by_key(|&ix| ix.abs_diff(print.index)))
    }
}

/// Deux blocs de même forme, leurs feuilles comptées depuis `da` et `db`
/// (C110).
fn same_block(a: &Block, da: LeafId, b: &Block, db: LeafId) -> bool {
    let leaf = |x: &LeafId, y: &LeafId| x.wrapping_sub(da) == y.wrapping_sub(db);
    let blocks =
        |x: &[Block], y: &[Block]| x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same_block(x, da, y, db));
    match (a, b) {
        // L'ancre ne se voit pas, et suit le rang des titres homonymes.
        (Block::Heading { level: l1, leaf: f1, .. }, Block::Heading { level: l2, leaf: f2, .. }) => {
            l1 == l2 && leaf(f1, f2)
        }
        (Block::Paragraph(x), Block::Paragraph(y))
        | (Block::Mermaid { leaf: x }, Block::Mermaid { leaf: y })
        | (Block::Math { leaf: x }, Block::Math { leaf: y }) => leaf(x, y),
        (Block::Code { lang: l1, leaf: x }, Block::Code { lang: l2, leaf: y }) => l1 == l2 && leaf(x, y),
        (Block::Quote(x), Block::Quote(y)) => blocks(x, y),
        (Block::Alert { kind: k1, title: t1, body: b1 }, Block::Alert { kind: k2, title: t2, body: b2 }) => {
            k1 == k2
                && match (t1, t2) {
                    (Some(x), Some(y)) => leaf(x, y),
                    (None, None) => true,
                    _ => false,
                }
                && blocks(b1, b2)
        }
        (Block::List { start: s1, items: i1 }, Block::List { start: s2, items: i2 }) => {
            s1 == s2
                && i1.len() == i2.len()
                && i1.iter().zip(i2).all(|(x, y)| x.task == y.task && blocks(&x.body, &y.body))
        }
        (Block::Table { align: a1, rows: r1 }, Block::Table { align: a2, rows: r2 }) => {
            a1 == a2
                && r1.len() == r2.len()
                && r1.iter().zip(r2).all(|(x, y)| {
                    x.header == y.header
                        && x.cells.len() == y.cells.len()
                        && x.cells.iter().zip(&y.cells).all(|(c, d)| leaf(c, d))
                })
        }
        (Block::Footnote { number: n1, name: m1, body: b1 }, Block::Footnote { number: n2, name: m2, body: b2 }) => {
            n1 == n2 && m1 == m2 && blocks(b1, b2)
        }
        (Block::FrontMatter(x), Block::FrontMatter(y)) => same_block(x, da, y, db),
        (Block::Rule, Block::Rule) => true,
        (x @ Block::Image { .. }, y @ Block::Image { .. }) => x == y,
        _ => false,
    }
}

/// La première feuille d'un bloc, conteneurs compris.
fn first_leaf(b: &Block) -> Option<LeafId> {
    match b {
        Block::Heading { leaf, .. }
        | Block::Paragraph(leaf)
        | Block::Code { leaf, .. }
        | Block::Mermaid { leaf }
        | Block::Math { leaf } => Some(*leaf),
        // Le titre d'une alerte précède son corps (C97).
        Block::Alert { title: Some(title), .. } => Some(*title),
        Block::Quote(body) | Block::Alert { body, .. } | Block::Footnote { body, .. } => {
            body.iter().find_map(first_leaf)
        }
        Block::List { items, .. } => items.iter().flat_map(|i| &i.body).find_map(first_leaf),
        Block::Table { rows, .. } => rows.iter().flat_map(|r| &r.cells).next().copied(),
        Block::FrontMatter(inner) => first_leaf(inner),
        Block::Rule | Block::Image { .. } => None,
    }
}
