//! The scrolling restored after a reload (C15): the nearest heading above
//! the top of the view stays at the same offset.
//!
//! Positions are those of the content: `y` counts from the top of the
//! document, `top` is the height of the document hidden above the view.

/// A drawn heading: its anchor, its position in the content.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heading<'a> {
    pub anchor: &'a str,
    pub y: f32,
}

/// Where the view was: the scrolling, and the heading that governed it.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    top: f32,
    heading: Option<(String, usize, f32)>,
    /// The block at the top of the view, and the share of its height above the
    /// view: takes priority over the heading when it is found again (C113).
    pub block: Option<(maud_doc::find::Print, f32)>,
}

/// The mark of the view: the last heading whose top is above `top`
/// (anchor, rank, offset), if there is one.
pub fn mark(headings: &[Heading], top: f32) -> Mark {
    let heading = headings
        .iter()
        .enumerate()
        .rfind(|(_, h)| h.y <= top + 0.5)
        .map(|(rank, h)| (h.anchor.to_owned(), rank, top - h.y));
    Mark { top, heading, block: None }
}

impl Mark {
    /// The heading is missing, or it is more than `limit` above the view:
    /// outside the margin gpui measures, its position would be estimated (C113).
    pub fn far(&self, limit: f32) -> bool {
        self.heading.as_ref().is_none_or(|(_, _, delta)| *delta > limit)
    }
}

/// The scrolling that puts the mark back in its place in the new document:
/// the heading with the same anchor, failing that the same rank; otherwise
/// the previous scrolling.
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

    // C15 — the heading above the top of the view keeps its offset, even when moved.
    #[test]
    fn c15_heading_above_keeps_its_offset() {
        let before = [h("a", 0.), h("b", 500.), h("c", 900.)];
        let m = mark(&before, 620.);
        let after = [h("a", 0.), h("b", 700.), h("c", 1100.)];
        assert_eq!(restore(&m, &after), 820.);
    }

    // C15 — a heading brought to the top ends within half a pixel: it governs
    // the view, not the one before.
    #[test]
    fn c15_heading_at_top_within_half_a_pixel() {
        let m = mark(&[h("a", 0.), h("b", 500.3)], 500.);
        assert_eq!(restore(&m, &[h("a", 0.), h("b", 800.3)]), 800.);
    }

    // C15 — renamed heading: found by its rank.
    #[test]
    fn c15_renamed_heading_found_by_rank() {
        let m = mark(&[h("a", 0.), h("b", 500.)], 520.);
        assert_eq!(restore(&m, &[h("a", 0.), h("b-2", 300.)]), 320.);
    }

    // C15 — without a heading above, the scrolling keeps its value; same when the heading is gone.
    #[test]
    fn c15_without_heading_above_keeps_scroll() {
        let m = mark(&[h("a", 400.)], 120.);
        assert_eq!(restore(&m, &[h("a", 900.)]), 120.);
        let m = mark(&[h("a", 0.), h("b", 500.)], 600.);
        assert_eq!(restore(&m, &[h("a", 0.)]), 600.);
    }

    // C15 — never above the start of the document.
    #[test]
    fn c15_never_above_the_start() {
        let m = mark(&[h("a", 100.)], 100.);
        assert_eq!(restore(&m, &[h("a", -50.)]), 0.);
    }

    // C15 — the anchor wins: a heading inserted above does not shift the view by one section.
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
        assert_eq!(anchors, ["a", "b", "c", "d", "e"], "e: heading in a footnote");
    }
}
