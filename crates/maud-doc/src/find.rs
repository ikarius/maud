//! Navigation within a document: its table of contents (C21) and
//! in-page search (C22).

use std::ops::Range;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::{Block, Document, LeafId};

/// An entry of the table of contents.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry<'a> {
    pub level: u8,
    pub leaf: LeafId,
    pub anchor: &'a str,
    pub text: &'a str,
}

/// A match found: a byte range of its leaf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub leaf: LeafId,
    pub range: Range<usize>,
}

impl Document {
    /// All blocks, containers included, in document order: each
    /// container before what it contains.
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

    /// For each top-level block, the range of its leaves: they
    /// follow one another in reading order, and a block without a leaf (rule,
    /// image) has an empty range (C97).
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

    /// The changed zone from `self` to `new`: the range of `new`'s top-level
    /// blocks between their common parts at the start and at the end.
    /// Nothing if nothing changed, or if the changes are scattered: a
    /// block inside the range stayed identical in its place (C110).
    /// Whether block `a` of `self` and block `b` of `new` are equal: by their
    /// whole shape, attributes included (checked box, heading level…), and by
    /// the text and styles of their leaves (bold, link…); not by their
    /// highlighting, which depends on a time budget (C44).
    fn same_as<'a>(&'a self, new: &'a Document) -> impl Fn(usize, usize) -> bool + 'a {
        let (old_leaves, new_leaves) = (self.block_leaves(), new.block_leaves());
        move |a, b| {
            let (ra, rb) = (old_leaves[a].clone(), new_leaves[b].clone());
            same_block(&self.blocks[a], ra.start, &new.blocks[b], rb.start)
                && ra.len() == rb.len()
                && self.leaves[ra].iter().zip(&new.leaves[rb]).all(|(x, y)| {
                    x.text.content == y.text.content && x.sep == y.sep && styles(&x.text) == styles(&y.text)
                })
        }
    }

    /// The common parts at the start and at the end: the end of the first,
    /// and where the second begins in `self` and in `new`. Nothing if nothing
    /// changed.
    fn common_ends(&self, new: &Document, same: &impl Fn(usize, usize) -> bool) -> Option<(usize, usize, usize)> {
        let (n, m) = (self.blocks.len(), new.blocks.len());
        let head = (0..n.min(m)).take_while(|&i| same(i, i)).count();
        if head == n && head == m {
            return None;
        }
        let tail = (0..(n - head).min(m - head)).take_while(|&i| same(n - 1 - i, m - 1 - i)).count();
        Some((head, n - tail, m - tail))
    }

    /// The changed zone from `self` to `new`: the range of `new`'s top-level
    /// blocks between their common parts at the start and at the end.
    /// Nothing if nothing changed, or if the changes are scattered: a
    /// block inside the range stayed identical in its place (C110).
    pub fn changed_zone(&self, new: &Document) -> Option<std::ops::Range<usize>> {
        let same = self.same_as(new);
        let (head, old_end, new_end) = self.common_ends(new, &same)?;
        // Same number of blocks on both sides: an intact block in the middle
        // separates two zones.
        if old_end - head == new_end - head && (head + 1..new_end.saturating_sub(1)).any(|i| same(i, i)) {
            return None;
        }
        Some(head..new_end)
    }

    /// The changed blocks of `new`, between the common parts: for the same
    /// number of blocks on both sides, those not identical in their place;
    /// otherwise the whole zone. Nothing changed, none (C129).
    pub fn changed_blocks(&self, new: &Document) -> Vec<usize> {
        let same = self.same_as(new);
        let Some((head, old_end, new_end)) = self.common_ends(new, &same) else { return Vec::new() };
        if old_end - head == new_end - head {
            (head..new_end).filter(|&i| !same(i, i)).collect()
        } else {
            (head..new_end).collect()
        }
    }

    /// The leaf targeted by an internal `#fragment` link: a heading by its
    /// anchor, decoded, matched in lowercase as a fallback; a footnote by its
    /// `fn-name` reference (C66).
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

    /// The headings in document order, quotes, alerts, lists and
    /// footnotes included (C21).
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

    /// The matches of `query`, non-overlapping, case-insensitive
    /// and accent-insensitive, in leaf order (C22). The source of a
    /// diagram, of a block or inline formula, shown as an image, is not
    /// searched.
    pub fn search(&self, query: &str) -> Vec<Found> {
        let needle: Vec<char> = query.chars().flat_map(fold).collect();
        if needle.is_empty() {
            return Vec::new();
        }
        // The leaves shown as images (diagrams, block formulas).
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
            // Each folded character, with the range of the original character.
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
                    // Past every character touched: a "ß" folded into
                    // "ss" does not give two matches.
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

/// A character without accents or case: "É" gives "e", "Œ" "oe".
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

/// The styles of a text, highlighting set aside: contiguous ranges of
/// the same style merge (C110).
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

/// The fingerprint of a top-level block: its shape and the text of its
/// leaves, to find it again in another version of the document (C113).
#[derive(Debug, Clone, PartialEq)]
pub struct Print {
    block: Block,
    base: LeafId,
    texts: Vec<(String, &'static str)>,
    index: usize,
    from_end: usize,
}

impl Document {
    /// The fingerprint of block `ix`.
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

    /// The block of `self` that bears the fingerprint: at the same rank, otherwise at the same
    /// rank from the end, otherwise the closest to its rank (C113).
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

/// Two blocks of the same shape, their leaves counted from `da` and `db`
/// (C110).
fn same_block(a: &Block, da: LeafId, b: &Block, db: LeafId) -> bool {
    let leaf = |x: &LeafId, y: &LeafId| x.wrapping_sub(da) == y.wrapping_sub(db);
    let blocks =
        |x: &[Block], y: &[Block]| x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same_block(x, da, y, db));
    match (a, b) {
        // The anchor is not visible, and follows the rank of same-named headings.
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

/// The first leaf of a block, containers included.
fn first_leaf(b: &Block) -> Option<LeafId> {
    match b {
        Block::Heading { leaf, .. }
        | Block::Paragraph(leaf)
        | Block::Code { leaf, .. }
        | Block::Mermaid { leaf }
        | Block::Math { leaf } => Some(*leaf),
        // An alert's title precedes its body (C97).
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
