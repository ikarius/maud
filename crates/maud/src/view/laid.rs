//! A leaf's text as laid out, with its alignment. gpui 0.2.2 aligns a text when
//! painting it, but its `index_for_position` and `position_for_index` count from
//! the left edge: here, both follow what is painted (C189).

use gpui::{Bounds, Pixels, Point, TextLayout, WrappedLineLayout, px};
use maud_doc::Align;
use std::sync::Arc;

#[derive(Clone)]
pub(super) struct Laid {
    layout: TextLayout,
    align: Align,
}

impl Laid {
    pub(super) fn new(layout: TextLayout, align: Align) -> Self {
        Self { layout, align }
    }

    pub(super) fn bounds(&self) -> Bounds<Pixels> {
        self.layout.bounds()
    }

    pub(super) fn line_height(&self) -> Pixels {
        self.layout.line_height()
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.layout.len()
    }

    #[cfg(test)]
    pub(super) fn text(&self) -> String {
        self.layout.text()
    }

    pub(super) fn line_layout_for_index(&self, index: usize) -> Option<Arc<WrappedLineLayout>> {
        self.layout.line_layout_for_index(index)
    }

    /// The byte under `position`; `Err`, the nearest one, beside the text.
    pub(super) fn index_for_position(&self, position: Point<Pixels>) -> Result<usize, usize> {
        let x = position.x - self.shift(position.y);
        self.layout.index_for_position(Point { x, ..position })
    }

    /// The top left corner of byte `index`.
    pub(super) fn position_for_index(&self, index: usize) -> Option<Point<Pixels>> {
        let p = self.layout.position_for_index(index)?;
        // The middle of the row: its top is also the bottom of the previous one.
        Some(Point { x: p.x + self.shift(p.y + self.line_height() / 2.), ..p })
    }

    /// How far from the left edge gpui paints the row at height `y`: its
    /// `aligned_origin_x`, which is private.
    fn shift(&self, y: Pixels) -> Pixels {
        let part = match self.align {
            Align::None | Align::Left => return px(0.),
            Align::Center => 0.5,
            Align::Right => 1.,
        };
        let (bounds, height) = (self.bounds(), self.line_height());
        let (mut top, mut start) = (bounds.top(), 0);
        while let Some(line) = self.line_layout_for_index(start) {
            let bottom = top + line.size(height).height;
            // As gpui: a line owns its bottom edge.
            if y <= bottom {
                let row = ((y - top) / height) as usize;
                return (bounds.size.width - row_width(&line, row)) * part;
            }
            (top, start) = (bottom, start + line.len() + 1);
        }
        px(0.)
    }
}

/// The width of row `row` of a line that gpui wrapped.
fn row_width(line: &WrappedLineLayout, row: usize) -> Pixels {
    let whole = &line.unwrapped_layout;
    // Where the row after boundary `i` starts, on the line before wrapping.
    let start = |i: usize| line.wrap_boundaries().get(i).map(|b| whole.runs[b.run_ix].glyphs[b.glyph_ix].position.x);
    let from = row.checked_sub(1).and_then(start).unwrap_or_default();
    start(row).unwrap_or(whole.width) - from
}
