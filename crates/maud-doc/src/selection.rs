//! La sélection : deux positions dans le document, l'ancre et la tête.
//!
//! L'ancre est là où le geste a commencé, la tête là où il en est ; elles ne
//! sont pas ordonnées. Tout ce qui se calcule sur une sélection vit ici, sans
//! fenêtre.

use std::ops::Range;

use crate::{Document, Span, Text};

/// Un point du document : une feuille, et un octet dans son texte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Pos {
    pub leaf: usize,
    pub offset: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Selection {
    pub anchor: Pos,
    pub head: Pos,
}

impl Selection {
    pub fn caret(at: Pos) -> Self {
        Selection { anchor: at, head: at }
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    fn ordered(&self) -> (Pos, Pos) {
        if self.anchor <= self.head { (self.anchor, self.head) } else { (self.head, self.anchor) }
    }

    /// La part sélectionnée d'une feuille de `len` octets, s'il en a une.
    pub fn range_in(&self, leaf: usize, len: usize) -> Option<Range<usize>> {
        let (start, end) = self.ordered();
        if leaf < start.leaf || leaf > end.leaf {
            return None;
        }
        let from = if leaf == start.leaf { start.offset } else { 0 };
        let to = if leaf == end.leaf { end.offset } else { len };
        (from < to).then_some(from..to)
    }
}

impl Document {
    /// Le texte sélectionné ; chaque feuille est précédée de son séparateur.
    /// Une feuille intérieure compte même vide (une cellule vide garde sa
    /// colonne) ; aux deux bouts, une part vide ne compte pas.
    pub fn selected_text(&self, selection: &Selection) -> String {
        let (start, end) = selection.ordered();
        let mut out = String::new();
        let mut first = true;
        for (i, leaf) in self.leaves.iter().enumerate().take(end.leaf + 1).skip(start.leaf) {
            let content = &leaf.text.content;
            let range = selection.range_in(i, content.len());
            let interior = start.leaf < i && i < end.leaf;
            if range.is_none() && !interior {
                continue;
            }
            if !first {
                out.push_str(leaf.sep);
            }
            first = false;
            out.push_str(range.map_or("", |r| &content[r]));
        }
        out
    }

    pub fn select_all(&self) -> Selection {
        let end = self
            .leaves
            .len()
            .checked_sub(1)
            .map_or(Pos::default(), |last| Pos { leaf: last, offset: self.leaves[last].text.content.len() });
        Selection { anchor: Pos::default(), head: end }
    }

    /// Le mot du caractère sous `at` (celui qui suit la position) : lettres
    /// accentuées comprises, chiffres et `_`. Sous un autre caractère, ce seul
    /// caractère.
    pub fn word_at(&self, at: Pos) -> Selection {
        let content = &self.leaves[at.leaf].text.content;
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        let (before, after) = content.split_at(at.offset);
        let pos = |offset| Pos { leaf: at.leaf, offset };
        let Some(under) = after.chars().next() else {
            return Selection::caret(at);
        };
        if !is_word(under) {
            return Selection { anchor: at, head: pos(at.offset + under.len_utf8()) };
        }
        let start = at.offset - before.chars().rev().take_while(|&c| is_word(c)).map(char::len_utf8).sum::<usize>();
        let end = at.offset + after.chars().take_while(|&c| is_word(c)).map(char::len_utf8).sum::<usize>();
        Selection { anchor: pos(start), head: pos(end) }
    }

    /// Toute la feuille sous `at` (un paragraphe, un titre, une cellule).
    pub fn leaf_at(&self, at: Pos) -> Selection {
        let len = self.leaves[at.leaf].text.content.len();
        let pos = |offset| Pos { leaf: at.leaf, offset };
        Selection { anchor: pos(0), head: pos(len) }
    }
}

/// Les plages d'un texte, découpées aux bornes de `selected` ; chacune dit si
/// elle est sélectionnée.
pub fn highlight(text: &Text, selected: Option<Range<usize>>) -> Vec<(Span, bool)> {
    let Some(sel) = selected else {
        return text.spans.iter().map(|s| (s.clone(), false)).collect();
    };
    let mut out = Vec::new();
    for span in &text.spans {
        let r = &span.range;
        let cuts = [r.start, sel.start.clamp(r.start, r.end), sel.end.clamp(r.start, r.end), r.end];
        for w in cuts.windows(2) {
            if w[0] < w[1] {
                let piece = Span { range: w[0]..w[1], style: span.style.clone() };
                out.push((piece, sel.start <= w[0] && w[1] <= sel.end));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    fn pos(leaf: usize, offset: usize) -> Pos {
        Pos { leaf, offset }
    }

    fn sel(anchor: Pos, head: Pos) -> Selection {
        Selection { anchor, head }
    }

    const DOC: &str = "# Titre\n\nUn *deux* trois.\n\nFin `ici`.";

    // C27 — extrait exact, dans les deux sens, blocs joints par une ligne vide.
    #[test]
    fn c27_selected_text_spans_blocks_in_both_directions() {
        let doc = parse(DOC);
        // De « tre » (bloc 0) à « Fin » (bloc 2).
        let forward = sel(pos(0, 2), pos(2, 3));
        assert_eq!(doc.selected_text(&forward), "tre\n\nUn deux trois.\n\nFin");
        let backward = sel(pos(2, 3), pos(0, 2));
        assert_eq!(doc.selected_text(&backward), "tre\n\nUn deux trois.\n\nFin");
    }

    #[test]
    fn c27_selection_within_one_block_is_exact() {
        let doc = parse(DOC);
        assert_eq!(doc.selected_text(&sel(pos(1, 3), pos(1, 7))), "deux");
        assert_eq!(doc.selected_text(&doc.select_all()), "Titre\n\nUn deux trois.\n\nFin ici.");
    }

    #[test]
    fn c27_bounds_at_block_edges_add_no_blank_line() {
        let doc = parse(DOC);
        // De la fin du titre au début du 3e bloc, et du titre au tout début du 2e.
        assert_eq!(doc.selected_text(&sel(pos(0, 5), pos(1, 2))), "Un");
        assert_eq!(doc.selected_text(&sel(pos(0, 2), pos(1, 0))), "tre");
    }

    #[test]
    fn c27_empty_document_selects_nothing() {
        let doc = parse("");
        assert_eq!(doc.select_all(), Selection::default());
        assert_eq!(doc.selected_text(&doc.select_all()), "");
    }

    // C28 — sélection vide, texte vide.
    #[test]
    fn c28_empty_selection_has_empty_text() {
        let doc = parse(DOC);
        let caret = Selection::caret(pos(1, 4));
        assert!(caret.is_empty());
        assert_eq!(doc.selected_text(&caret), "");
    }

    // C29 — double-clic : le mot ; triple-clic : le bloc.
    #[test]
    fn c29_word_at_keeps_accents_digits_underscore() {
        let doc = parse("l'été_1, oui");
        let in_ete = "l'é".len();
        assert_eq!(doc.selected_text(&doc.word_at(pos(0, in_ete))), "été_1");
        assert_eq!(doc.selected_text(&doc.word_at(pos(0, 0))), "l");
        assert_eq!(doc.selected_text(&doc.word_at(pos(0, "l'été_1".len()))), ",");
        assert!(doc.word_at(pos(0, "l'été_1, oui".len())).is_empty());
    }

    #[test]
    fn c29_multibyte_punctuation_is_one_whole_character() {
        let doc = parse("a « b — c");
        let guillemet = doc.word_at(pos(0, 2));
        assert_eq!(guillemet.head.offset, 2 + '«'.len_utf8());
        assert_eq!(doc.selected_text(&guillemet), "«");
        assert_eq!(doc.selected_text(&doc.word_at(pos(0, "a « b ".len()))), "—");
    }

    #[test]
    fn c29_leaf_at_selects_the_whole_leaf() {
        let doc = parse(DOC);
        assert_eq!(doc.selected_text(&doc.leaf_at(pos(1, 5))), "Un deux trois.");
    }

    // C30 — découpe aux bornes, couverture intacte, octets sélectionnés exacts.
    #[test]
    fn c30_highlight_cuts_spans_at_selection_bounds() {
        let doc = parse("Un *deux* trois.");
        let text = doc.text(0);
        // « n de » : de l'octet 1 à l'octet 5, à cheval sur deux plages.
        let pieces = highlight(text, Some(1..5));
        let mut at = 0;
        let mut selected = String::new();
        for (span, on) in &pieces {
            assert_eq!(span.range.start, at, "trou ou chevauchement à l'octet {at}");
            at = span.range.end;
            if *on {
                selected.push_str(&text.content[span.range.clone()]);
            }
        }
        assert_eq!(at, text.content.len());
        assert_eq!(selected, "n de");
        assert!(highlight(text, None).iter().all(|(_, on)| !on));
        assert!(highlight(text, Some(2..2)).iter().all(|(_, on)| !on));
        assert!(pieces.iter().any(|(s, on)| *on && s.style.emphasis && &text.content[s.range.clone()] == "de"));
    }

    // C36 — feuilles et séparateurs : liste, tableau, blocs, code exact.
    #[test]
    fn c36_copy_joins_leaves_by_their_separators() {
        let doc = parse("- a\n- b\n  - c\n\n| x | y |\n|---|---|\n| 1 |  |\n| 3 | 4 |\n\n```\n\tif x {\n```\n\nfin");
        assert_eq!(doc.selected_text(&doc.select_all()), "a\nb\nc\n\nx\ty\n1\t\n3\t4\n\n\tif x {\n\nfin");
        // Une cellule vide garde sa colonne même au milieu d'une sélection partielle.
        let one = doc.leaves.iter().position(|l| l.text.content == "1").unwrap();
        let three = one + 2;
        assert_eq!(doc.selected_text(&sel(pos(one, 0), pos(three, 1))), "1\t\n3");
    }

    #[test]
    fn c36_empty_list_item_does_not_leak_its_separator() {
        let doc = parse("- a\n-\n\nsuite");
        assert_eq!(doc.selected_text(&doc.select_all()), "a\n\nsuite");
        // Ni dans l'item parent, après une sous-liste qui finit par un item vide.
        let doc = parse("- a\n\n  - b\n  -\n\n  suite");
        assert_eq!(doc.selected_text(&doc.select_all()), "a\nb\n\nsuite");
    }
}
