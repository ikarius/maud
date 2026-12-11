//! Le défilement retrouvé après un rechargement (C15) : le titre le plus proche
//! au-dessus du haut de la vue reste au même décalage.
//!
//! Les positions sont celles du contenu : `y` compte depuis le haut du
//! document, `top` est la hauteur du document cachée au-dessus de la vue.

/// Un titre dessiné : son ancre, sa position dans le contenu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heading<'a> {
    pub anchor: &'a str,
    pub y: f32,
}

/// Où en était la vue : le défilement, et le titre qui le gouvernait.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    top: f32,
    heading: Option<(String, usize, f32)>,
    /// Le bloc en haut de la vue, et la part de sa hauteur au-dessus de la
    /// vue : prioritaire sur le titre quand il se retrouve (C113).
    pub block: Option<(maud_doc::find::Print, f32)>,
}

/// La marque de la vue : le dernier titre dont le haut est au-dessus de `top`
/// (ancre, rang, décalage), s'il y en a un.
pub fn mark(headings: &[Heading], top: f32) -> Mark {
    let heading = headings
        .iter()
        .enumerate()
        .rfind(|(_, h)| h.y <= top + 0.5)
        .map(|(rank, h)| (h.anchor.to_owned(), rank, top - h.y));
    Mark { top, heading, block: None }
}

impl Mark {
    /// Le titre manque, ou il est à plus de `limit` au-dessus de la vue :
    /// hors de la marge que gpui mesure, sa position serait estimée (C113).
    pub fn far(&self, limit: f32) -> bool {
        self.heading.as_ref().is_none_or(|(_, _, delta)| *delta > limit)
    }
}

/// Le défilement qui remet la marque à sa place dans le nouveau document :
/// le titre de même ancre, à défaut de même rang ; sinon le défilement d'avant.
pub fn restore(mark: &Mark, headings: &[Heading]) -> f32 {
    let top = match &mark.heading {
        Some((anchor, rank, delta)) => headings
            .iter()
            .find(|h| h.anchor == anchor)
            .or_else(|| headings.get(*rank))
            .map_or(mark.top, |h| h.y + delta),
        None => mark.top,
    };
    top.max(0.)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(anchor: &str, y: f32) -> Heading<'_> {
        Heading { anchor, y }
    }

    // C15 — le titre au-dessus du haut de la vue garde son décalage, même déplacé.
    #[test]
    fn c15_heading_above_keeps_its_offset() {
        let before = [h("a", 0.), h("b", 500.), h("c", 900.)];
        let m = mark(&before, 620.);
        let after = [h("a", 0.), h("b", 700.), h("c", 1100.)];
        assert_eq!(restore(&m, &after), 820.);
    }

    // C15 — un titre amené en haut finit à un demi-pixel près : il gouverne
    // la vue, pas celui d'avant.
    #[test]
    fn c15_heading_at_top_within_half_a_pixel() {
        let m = mark(&[h("a", 0.), h("b", 500.3)], 500.);
        assert_eq!(restore(&m, &[h("a", 0.), h("b", 800.3)]), 800.);
    }

    // C15 — titre renommé : retrouvé par son rang.
    #[test]
    fn c15_renamed_heading_found_by_rank() {
        let m = mark(&[h("a", 0.), h("b", 500.)], 520.);
        assert_eq!(restore(&m, &[h("a", 0.), h("b-2", 300.)]), 320.);
    }

    // C15 — sans titre au-dessus, le défilement garde sa valeur ; titre disparu, aussi.
    #[test]
    fn c15_without_heading_above_keeps_scroll() {
        let m = mark(&[h("a", 400.)], 120.);
        assert_eq!(restore(&m, &[h("a", 900.)]), 120.);
        let m = mark(&[h("a", 0.), h("b", 500.)], 600.);
        assert_eq!(restore(&m, &[h("a", 0.)]), 600.);
    }

    // C15 — jamais au-dessus du début du document.
    #[test]
    fn c15_never_above_the_start() {
        let m = mark(&[h("a", 100.)], 100.);
        assert_eq!(restore(&m, &[h("a", -50.)]), 0.);
    }

    // C15 — l'ancre prime : un titre inséré au-dessus ne déplace pas la vue d'une section.
    #[test]
    fn c15_anchor_wins_over_rank() {
        let m = mark(&[h("a", 0.), h("b", 500.)], 520.);
        assert_eq!(restore(&m, &[h("a", 0.), h("neuf", 200.), h("b", 700.)]), 720.);
    }

    #[test]
    fn c15_headings_are_found_in_nested_blocks() {
        let doc =
            maud_doc::parse("# A\n\n> ## B\n\n- ### C\n\n> [!NOTE]\n> ## D\n\nVoir[^n].\n\n[^n]: Note.\n\n    ## E\n");
        let anchors: Vec<_> = doc.toc().into_iter().map(|e| e.anchor).collect();
        assert_eq!(anchors, ["a", "b", "c", "d", "e"], "e : titre dans une note de bas de page");
    }
}
