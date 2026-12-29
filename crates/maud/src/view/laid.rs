//! A leaf's text as laid out, with its alignment. gpui 0.2.2 aligns a text when
//! painting it, but its `index_for_position` and `position_for_index` count from
//! the left edge: here, both follow what is painted (C189). It also ends the
//! backgrounds of an aligned text as if it were on the left, and resumes them,
//! like underlines, at the left edge after a wrap: Maud paints them (C193).

use gpui::{
    Bounds, Hsla, Pixels, Point, StrikethroughStyle, TextLayout, TextRun, UnderlineStyle, Window, WrappedLineLayout,
    fill, point, px, size,
};
use maud_doc::Align;
use std::ops::Range;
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
        if !is_aligned(self.align) {
            return px(0.);
        }
        let (bounds, height) = (self.bounds(), self.line_height());
        let (mut top, mut start) = (bounds.top(), 0);
        while let Some(line) = self.line_layout_for_index(start) {
            let bottom = top + line.size(height).height;
            // As gpui: a line owns its bottom edge.
            if y <= bottom {
                let row = ((y - top) / height) as usize;
                return self.row_shift(&row_span(&line, row).1);
            }
            (top, start) = (bottom, start + line.len() + 1);
        }
        px(0.)
    }

    /// `shift` for a row that spans `x` on its line before wrapping.
    fn row_shift(&self, x: &Range<Pixels>) -> Pixels {
        let part = match self.align {
            Align::None | Align::Left => 0.,
            Align::Center => 0.5,
            Align::Right => 1.,
        };
        (self.bounds().size.width - (x.end - x.start)) * part
    }

    /// Where the bytes of `range` are painted, row by row, each with the
    /// metrics of its line.
    fn pieces(&self, range: &Range<usize>) -> Vec<(Bounds<Pixels>, Arc<WrappedLineLayout>)> {
        let (bounds, height) = (self.bounds(), self.line_height());
        let (mut top, mut start, mut out) = (bounds.top(), 0, Vec::new());
        while let Some(line) = self.line_layout_for_index(start) {
            for row in 0..=line.wrap_boundaries().len() {
                let (bytes, x) = row_span(&line, row);
                let (from, to) = (range.start.max(start + bytes.start), range.end.min(start + bytes.end));
                if from < to {
                    let at = |i: usize| line.unwrapped_layout.x_for_index(i - start);
                    // Past the last glyph of the row, its end: `x_for_index` is that
                    // of the next row's first glyph, the same place.
                    let origin = point(bounds.left() + self.row_shift(&x) + at(from) - x.start, top);
                    out.push((Bounds { origin, size: size(at(to) - at(from), height) }, line.clone()));
                }
                top += height;
            }
            start += line.len() + 1;
        }
        out
    }

    /// Paints `marks` on their bytes, as gpui does on the left; returns where.
    /// In one layer over the whole text: gpui draws the backgrounds of a layer
    /// under its lines, and the text, painted next, above the layer.
    pub(super) fn paint_marks(&self, marks: &[Mark], window: &mut Window) -> Vec<(Kind, Bounds<Pixels>)> {
        window.paint_layer(self.bounds(), |window| {
            let pieces = marks.iter().flat_map(|m| self.pieces(&m.range).into_iter().map(|p| (m.kind.clone(), p)));
            pieces
                .map(|(kind, (piece, line))| {
                    let baseline = (piece.size.height - line.ascent() - line.descent()) / 2. + line.ascent();
                    let at = |y, thickness| Bounds {
                        origin: point(piece.left(), piece.top() + y),
                        size: size(piece.size.width, thickness),
                    };
                    let place = match &kind {
                        Kind::Background(color) => {
                            window.paint_quad(fill(piece, *color));
                            piece
                        }
                        Kind::Underline(style) => {
                            let place = at(baseline + line.descent() * 0.618, style.thickness);
                            window.paint_underline(place.origin, place.size.width, style);
                            place
                        }
                        Kind::Strikethrough(style) => {
                            let place = at((line.ascent() * 0.5 + baseline) * 0.5, style.thickness);
                            window.paint_strikethrough(place.origin, place.size.width, style);
                            place
                        }
                    };
                    (kind, place)
                })
                .collect()
        })
    }
}

/// Whether gpui shifts such a text from the left edge.
pub(super) fn is_aligned(align: Align) -> bool {
    matches!(align, Align::Center | Align::Right)
}

/// What surrounds some bytes of an aligned text, for Maud to paint (C193).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Mark {
    pub(super) range: Range<usize>,
    pub(super) kind: Kind,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Kind {
    Background(Hsla),
    Underline(UnderlineStyle),
    Strikethrough(StrikethroughStyle),
}

/// Takes the marks out of `runs`, which gpui then paints bare. Neighbours of
/// the same kind and colour are one mark: no seam between two runs.
pub(super) fn take_marks(runs: &mut [TextRun]) -> Vec<Mark> {
    let mut marks: Vec<Mark> = Vec::new();
    let mut start = 0;
    for run in runs {
        let range = start..start + run.len;
        start = range.end;
        // Without a colour of their own, the lines take that of the text.
        let color = Some(run.color);
        let kinds = [
            run.background_color.take().map(Kind::Background),
            run.underline.take().map(|u| Kind::Underline(UnderlineStyle { color: u.color.or(color), ..u })),
            run.strikethrough.take().map(|s| Kind::Strikethrough(StrikethroughStyle { color: s.color.or(color), ..s })),
        ];
        for kind in kinds.into_iter().flatten() {
            match marks.iter_mut().find(|m| m.range.end == range.start && m.kind == kind) {
                Some(mark) => mark.range.end = range.end,
                None => marks.push(Mark { range: range.clone(), kind }),
            }
        }
    }
    marks
}

/// Row `row` of a line that gpui wrapped: its bytes, and what it spans on the
/// line before wrapping.
fn row_span(line: &WrappedLineLayout, row: usize) -> (Range<usize>, Range<Pixels>) {
    let whole = &line.unwrapped_layout;
    // Where the row after boundary `i` starts.
    let start = |i: usize| {
        let glyph = line.wrap_boundaries().get(i).map(|b| &whole.runs[b.run_ix].glyphs[b.glyph_ix])?;
        Some((glyph.index, glyph.position.x))
    };
    let from = row.checked_sub(1).and_then(start).unwrap_or_default();
    let to = start(row).unwrap_or((whole.len, whole.width));
    (from.0..to.0, from.1..to.1)
}
