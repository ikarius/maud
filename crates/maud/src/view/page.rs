//! The virtualized page: one `gpui::list` element per top-level
//! block. Only the blocks in view are built and painted, plus a margin
//! measured ahead (C99). Positions are counted in document pixels, on a
//! table of heights: measured for blocks already drawn, estimated for the
//! others (C100).

use std::collections::{HashMap, HashSet};

use gpui::{
    Animation, AnimationExt, AnyElement, Bounds, Context, InteractiveElement, IntoElement, ListAlignment, ListOffset,
    ListState, ParentElement, Pixels, Point, Rgba, SharedString, Size, Styled, Window, canvas, div, point, px, rgb,
    size,
};
use maud_doc::{Block, Document, LeafId};

use super::{GAP, Paint, Reader, SIDE, to_display};
use crate::look::Look;

/// How far the highlight of a changed block reaches around it, and its
/// opacity at the start (C129).
const FLASH_MARGIN: f32 = 4.;
const FLASH_ALPHA: f32 = 0.45;

/// The tint of a changed block at `delta` of its fading, from 0 to 1: the
/// colour of the search matches, which keeps most of its strength until the
/// end (C129).
pub(super) fn flash_tint(palette: &crate::look::Palette, delta: f32) -> Rgba {
    Rgba { a: FLASH_ALPHA * (1. - delta.powi(3)), ..rgb(palette.found) }
}

/// The margin built and measured below the view, without being painted (C99).
pub(super) const OVERDRAW: f32 = 800.;
/// The top and bottom margins of the page.
pub(super) const PAGE_TOP: f32 = 48.;

/// The page scrolling: gpui's position (a block and an offset within that
/// block), translated into document pixels by the table of heights.
pub(super) struct Page {
    pub(super) list: ListState,
    /// The height of each block, and their running sum: `tops[i]` is the top
    /// of block `i`, `tops[n]` the total height (C105).
    heights: Vec<f32>,
    tops: Vec<f32>,
    /// The blocks whose height comes from gpui, not from an estimate (C106).
    measured: Vec<bool>,
    /// What the table was estimated for.
    pub(super) made_for: Option<MadeFor>,
}

/// What the heights of a page depend on (C103, C174): when one of these
/// changes, they are all estimated again.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct MadeFor {
    doc: usize,
    /// At the current zoom, its palette aside.
    look: Look,
    width: f32,
    front_matter: bool,
    status: bool,
}

impl Page {
    pub(super) fn new() -> Self {
        Page {
            list: ListState::new(0, ListAlignment::Top, px(OVERDRAW)),
            heights: Vec::new(),
            tops: vec![0.],
            measured: Vec::new(),
            made_for: None,
        }
    }

    /// A new table, and its running sum.
    pub(super) fn set_heights(&mut self, heights: Vec<f32>) {
        self.measured = vec![false; heights.len()];
        self.heights = heights;
        self.sum();
    }

    /// The measured height of a block; the running sum is redone by `sum`.
    fn measure(&mut self, ix: usize, height: f32) -> bool {
        if let Some(m) = self.measured.get_mut(ix) {
            *m = true;
        }
        match self.heights.get_mut(ix) {
            Some(h) if *h != height => {
                *h = height;
                true
            }
            _ => false,
        }
    }

    fn sum(&mut self) {
        self.tops.clear();
        self.tops.push(0.);
        let mut at = 0.;
        for h in &self.heights {
            at += h;
            self.tops.push(at);
        }
    }

    /// The height of block `ix`, and whether gpui measured it.
    fn height(&self, ix: usize) -> (f32, bool) {
        (self.heights.get(ix).copied().unwrap_or(0.), self.measured.get(ix).copied().unwrap_or(false))
    }

    /// The height of block `ix`, measured or estimated (C113).
    pub(super) fn block_height(&self, ix: usize) -> f32 {
        self.height(ix).0
    }

    /// The height of the blocks before `ix`.
    pub(super) fn before(&self, ix: usize) -> f32 {
        self.tops[ix.min(self.heights.len())]
    }

    fn total(&self) -> f32 {
        self.tops[self.heights.len()]
    }

    /// Like `ScrollHandle::offset`: the top of the view, negated.
    pub(super) fn offset(&self) -> Point<Pixels> {
        let top = self.list.logical_scroll_top();
        point(px(0.), px(-(self.before(top.item_ix) + f32::from(top.offset_in_item))))
    }

    pub(super) fn bounds(&self) -> Bounds<Pixels> {
        self.list.viewport_bounds()
    }

    pub(super) fn max_offset(&self) -> Size<Pixels> {
        size(px(0.), px((self.total() - f32::from(self.bounds().size.height)).max(0.)))
    }

    /// Like `ScrollHandle::set_offset`: the top of the view at `-p.y`.
    pub(super) fn set_offset(&self, p: Point<Pixels>) {
        let y = (-f32::from(p.y)).max(0.);
        // The first block whose bottom passes `y`: empty blocks are skipped.
        let ix = self.tops[1..].partition_point(|&bottom| bottom <= y);
        let offset = if ix == self.heights.len() { 0. } else { y - self.tops[ix] };
        self.list.scroll_to(ListOffset { item_ix: ix, offset_in_item: px(offset) });
    }

    /// The bottom of the document, whatever the estimate: gpui moves back
    /// up until the view is filled (C100).
    pub(super) fn to_end(&self) {
        self.list.scroll_to(ListOffset { item_ix: self.heights.len(), offset_in_item: px(0.) });
    }
}

/// The estimated height of a block never drawn, gap included (C100): lines
/// of text at the column width, lines of code, the size of an image.
pub(super) fn estimate(b: &Block, doc: &Document, look: &Look, width: f32) -> f32 {
    let body = look.body_size;
    let line = body * look.line_height;
    let text = |leaf: LeafId, size: f32, height: f32| {
        let chars = doc.text(leaf).content.chars().count() as f32;
        (chars * size * 0.5 / width.max(80.)).ceil().max(1.) * size * height
    };
    let code = |leaf: LeafId| doc.text(leaf).content.lines().count().max(1) as f32 * look.code_size * 1.5 + 32.;
    let blocks = |body: &[Block]| body.iter().map(|b| estimate(b, doc, look, width) + GAP).sum::<f32>();
    match b {
        Block::Heading { level, leaf, .. } => {
            let size = body * [2.0, 1.5, 1.25, 1.0, 0.875, 0.85][usize::from(*level).clamp(1, 6) - 1];
            size * 0.5 + text(*leaf, size, 1.25)
        }
        Block::Paragraph(leaf) => text(*leaf, body, look.line_height),
        Block::Code { leaf, .. } | Block::Mermaid { leaf } => code(*leaf),
        Block::Math { .. } => 3. * line,
        Block::Quote(inner) | Block::Footnote { body: inner, .. } => blocks(inner),
        Block::Alert { body: inner, .. } => line + blocks(inner),
        Block::List { items, .. } => items.iter().map(|i| blocks(&i.body)).sum(),
        Block::Table { rows, .. } => rows.len() as f32 * (line + 13.),
        Block::Rule => 20.,
        Block::Image { height, .. } => height.unwrap_or(240.),
        Block::FrontMatter(inner) => estimate(inner, doc, look, width),
    }
}

/// Where to go: a leaf, at a position in its displayed text, placed at a
/// fraction of the view height; adjusted after each frame as long as it
/// is not there (C101).
#[derive(Clone, Copy, Debug)]
pub(super) struct Goal {
    pub(super) leaf: LeafId,
    pub(super) index: Option<usize>,
    pub(super) fraction: f32,
    pub(super) tries: u8,
}

/// What a window frame built, for the end of the frame.
#[derive(Default)]
pub(super) struct Built {
    /// The blocks built (visible and margin) and those actually painted.
    pub(super) rendered: Vec<usize>,
    pub(super) painted: std::rc::Rc<std::cell::RefCell<HashSet<usize>>>,
    /// The blocks built by the last frame: the next one clears only their
    /// layouts (C105); the tests count them (C99).
    pub(super) last: Vec<usize>,
}

impl Reader {
    /// Before a frame: the table of heights follows the document and the zoom;
    /// the layouts of the previous frame are dropped (C99).
    pub(super) fn begin_page(&mut self, width: f32) {
        // Every setting of the look counts (C174), but not its colours.
        let look = Look { palette: &crate::look::LIGHT, ..self.look.clone() };
        let key = MadeFor { doc: self.doc_gen, look, width, front_matter: self.front_matter, status: self.status };
        let remake = self.scroll.made_for.as_ref() != Some(&key);
        // Same document, different layout: the view holds to the heading
        // it was showing, taken while the previous layouts are still valid
        // (C103).
        if remake && self.scroll.made_for.as_ref().is_some_and(|k| k.doc == self.doc_gen) && self.restore.is_none() {
            self.restore = Some(self.mark());
            self.applied = None;
        }
        // The layouts of the previous frame are dropped: only those of the
        // blocks it built exist; everything starts over if the document
        // changes (C105).
        if self.derived_for != self.doc_gen {
            self.derive();
        } else if remake {
            let n = self.doc.leaves.len();
            self.layouts = vec![None; n];
            self.splices = vec![Vec::new(); n];
            #[cfg(test)]
            {
                self.drawn = vec![None; n];
            }
        } else {
            for ix in std::mem::take(&mut self.built.last) {
                for leaf in self.block_leaves.get(ix).cloned().unwrap_or_default() {
                    self.layouts[leaf] = None;
                    self.splices[leaf].clear();
                    #[cfg(test)]
                    {
                        self.drawn[leaf] = None;
                    }
                }
            }
        }
        #[cfg(test)]
        self.fades.clear();
        self.built.rendered.clear();
        self.built.painted.borrow_mut().clear();
        if remake {
            let n = self.doc.blocks.len();
            let mut heights: Vec<f32> = self
                .doc
                .blocks
                .iter()
                .map(|b| {
                    let hidden = !self.front_matter && matches!(b, Block::FrontMatter(_));
                    if hidden { 0. } else { estimate(b, &self.doc, &self.look, width) + GAP }
                })
                .collect();
            if let Some(first) = heights.first_mut() {
                *first += PAGE_TOP;
            }
            if let Some(last) = heights.last_mut() {
                *last += self.page_bottom() - GAP;
            }
            self.scroll.set_heights(heights);
            self.scroll.list.reset(n);
            self.scroll.made_for = Some(key);
            // A change out of view: the view goes there, at one third, rather
            // than to the heading it was showing (C110). A block without a leaf
            // (image) is aimed at through the leaf before it.
            if let Some(block) = self.follow.take() {
                let leaves = self.block_leaves[block].clone();
                let leaf = if leaves.is_empty() { leaves.start.saturating_sub(1) } else { leaves.start };
                if leaf < self.doc.leaves.len() {
                    self.restore = None;
                    self.aim(leaf, None, 1. / 3.);
                }
            }
            // The list starts over at the top: the wanted position is set before
            // it is drawn, on the new table (C103).
            // By the top block if it is found again, otherwise by the heading (C113).
            self.locate_mark();
            if let Some((ix, part)) = self.restore_block {
                self.applied = None;
                self.apply_block(ix, part);
            } else if let Some(mark) = &self.restore {
                let top = crate::scroll::restore(mark, &self.drawn_headings())
                    .min(f32::from(self.scroll.max_offset().height));
                self.scroll.set_offset(point(px(0.), px(-top)));
                self.applied = Some((usize::MAX, top));
            }
        }
        #[cfg(test)]
        self.tops.push(self.scroll.list.logical_scroll_top().item_ix);
    }

    /// The bottom margin of the page: the status bar never covers the
    /// last line (C83).
    pub(super) fn page_bottom(&self) -> f32 {
        if self.status { PAGE_TOP.max(super::status::status_height(self.base.status_size) + GAP) } else { PAGE_TOP }
    }

    /// A top-level block, built on gpui's request; a layer without a size
    /// tells whether it is painted (C99).
    pub(super) fn render_block(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(sheet) = self.sheet.clone() else { return div().into_any_element() };
        if ix >= self.doc.blocks.len() {
            return div().into_any_element();
        }
        self.built.rendered.push(ix);
        let hidden = !self.front_matter && matches!(self.doc.blocks[ix], Block::FrontMatter(_));
        let content = if hidden {
            None
        } else {
            let mut paint = Paint {
                doc: &self.doc,
                available: sheet.available,
                dir: &self.dir,
                zoom: self.zoom as f32 / 10.,
                natural: &self.natural,
                front_matter: self.front_matter,
                reader: cx.entity().downgrade(),
                copied: self.copied,
                copied_image: self.copied_image,
                designated: self.designated.as_ref().map(|(key, _)| *key),
                top: ix,
                images_met: 0,
                selection: &self.selection,
                look: &sheet.look,
                layouts: &mut self.layouts,
                splices: &mut self.splices,
                found: &self.found_map,
                glyphs: HashMap::new(),
                size: sheet.look.body_size,
                line: sheet.look.line_height,
                #[cfg(test)]
                painted: self.painted.clone(),
                #[cfg(test)]
                marked: self.marked.clone(),
                #[cfg(test)]
                drawn: &mut self.drawn,
                wrap_at: None,
                align: maud_doc::Align::None,
                #[cfg(test)]
                fades: &mut self.fades,
                table_scrolls: &self.table_scrolls,
                ids: &self.ids,
                pictures: &self.pictures,
                looks: crate::pictures::Looks::new(&sheet.look),
                scale: sheet.scale,
                used: &mut self.used,
                text_system: window.text_system().clone(),
            };
            Some(paint.block(&self.doc.blocks[ix], sheet.look.palette.ink))
        };
        let last = ix + 1 == self.doc.blocks.len();
        let painted = self.built.painted.clone();
        // The block of a jump in progress: painted below its place, it asks gpui
        // to redo the list further down within the same frame, before painting
        // (C106). gpui can only go down this way: the anchoring in `aim` puts
        // the target below its place.
        let aim = self.goal.as_ref().filter(|g| self.leaf_block.get(g.leaf) == Some(&ix)).and_then(|g| {
            let layout = self.layouts.get(g.leaf)?.clone()?;
            let index = g.index.map(|i| to_display(&self.splices[g.leaf], i));
            Some((layout, index, g.fraction, sheet.view))
        });
        let (top, bottom) = (
            if ix == 0 { PAGE_TOP } else { 0. },
            if last {
                self.page_bottom()
            } else if hidden {
                0.
            } else {
                GAP
            },
        );
        // A block changed by the last reload: a tint behind it, fading out (C129).
        let flash = (!hidden && self.flash.contains(&ix)).then(|| {
            let palette = sheet.look.palette;
            div()
                .debug_selector(move || format!("flash-{ix}"))
                .absolute()
                .left(px(SIDE - FLASH_MARGIN))
                .right(px(SIDE - FLASH_MARGIN))
                .top(px(top - FLASH_MARGIN))
                .bottom(px(bottom - FLASH_MARGIN))
                .rounded(px(FLASH_MARGIN))
                .with_animation(
                    SharedString::from(format!("flash-{}-{ix}", self.doc_gen)),
                    Animation::new(super::FLASH_FOR).with_easing(gpui::ease_out_quint()),
                    move |d, delta| d.bg(flash_tint(&palette, delta)),
                )
        });
        div()
            .relative()
            .w_full()
            .child(
                div()
                    .relative()
                    .max_w(px(sheet.column))
                    .mx_auto()
                    .px(px(SIDE))
                    .pt(px(top))
                    .pb(px(bottom))
                    .children(content)
                    // Over the block: a code block's own background would hide it.
                    .children(flash),
            )
            .child(
                canvas(
                    move |_, window, _| {
                        painted.borrow_mut().insert(ix);
                        if let Some((layout, index, fraction, view)) = &aim {
                            let y =
                                index.and_then(|i| layout.position_for_index(i)).map_or(layout.bounds().top(), |p| p.y);
                            let place = view.top() + view.size.height * *fraction;
                            if y > place + px(0.5) {
                                let bottom = y + view.size.height * (1. - *fraction);
                                window
                                    .request_autoscroll(Bounds::from_corners(view.origin, point(view.right(), bottom)));
                            }
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_0(),
            )
            .into_any_element()
    }

    /// After a frame: the measured blocks give their height; those built
    /// for the margin without being painted lose their layouts, whose
    /// bounds do not exist (C99); the pictures served stay in the cache
    /// (C98); a jump in progress is adjusted (C101).
    pub(super) fn end_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Kept until the next frame: `rects` relies on them (C99).
        let painted = self.built.painted.borrow().clone();
        let rendered = std::mem::take(&mut self.built.rendered);
        let mut changed = false;
        for ix in rendered.iter().copied() {
            if let Some(b) = self.scroll.list.bounds_for_item(ix) {
                changed |= self.scroll.measure(ix, f32::from(b.size.height));
            }
            if !painted.contains(&ix) {
                for leaf in self.block_leaves.get(ix).cloned().unwrap_or_default() {
                    self.layouts[leaf] = None;
                    self.splices[leaf].clear();
                }
            }
        }
        // The running sum is redone only if a height changed (C105).
        if changed {
            self.scroll.sum();
        }
        self.built.last = rendered;
        let used = std::mem::take(&mut self.used);
        self.kept.extend(used);
        let kept = std::mem::take(&mut self.kept);
        self.sync_pictures(&kept, window, cx);
        self.kept = kept;
        self.settle_goal(cx);
        // A big step, one margin at a time (C102).
        if self.pending_scroll != 0. {
            self.step_scroll(self.pending_scroll);
            cx.notify();
        }
    }

    /// The position of a leaf in the document, in pixels: exact if it is
    /// drawn (at character `index` of the displayed text), the top of its
    /// block otherwise (C101).
    pub(super) fn leaf_y(&self, leaf: LeafId, index: Option<usize>) -> f32 {
        let top = -f32::from(self.scroll.offset().y);
        let view = self.scroll.bounds().top();
        if let Some(Some(layout)) = self.layouts.get(leaf) {
            let y = index.and_then(|i| layout.position_for_index(i)).map_or(layout.bounds().top(), |p| p.y);
            return top + f32::from(y - view);
        }
        let block = self.leaf_block.get(leaf).copied().unwrap_or(0);
        // The top of its block, plus what is known of what precedes the text
        // of its first leaf: the page margin, that of a heading.
        let mut y = self.scroll.before(block) + if block == 0 { PAGE_TOP } else { 0. };
        if let Some(Block::Heading { level, leaf: first, .. }) = self.doc.blocks.get(block)
            && *first == leaf
        {
            y += self.look.body_size * [2.0, 1.5, 1.25, 1.0, 0.875, 0.85][usize::from(*level).clamp(1, 6) - 1] * 0.5;
        }
        y
    }

    /// Goes to a leaf, drawn or not (C101). Drawn, by an exact step;
    /// otherwise, the view anchors so that it falls below its place, and its
    /// block asks gpui to move it up within the same frame (C106).
    pub(super) fn aim(&mut self, leaf: LeafId, index: Option<usize>, fraction: f32) {
        let goal = Goal { leaf, index, fraction, tries: 6 };
        self.scroll_to(self.goal_top(&goal));
        self.goal = Some(goal);
        if let Some(delta) = self.goal_delta() {
            self.scroll.list.scroll_by(px(delta));
            return;
        }
        // Its block below its place, never above: above it, the blocks
        // count for their lowest possible height. The whole block is built
        // with the target, and gpui moves it up to the pixel (C106).
        let need = fraction * f32::from(self.scroll.bounds().size.height);
        let (mut ix, mut above) = (self.leaf_block.get(leaf).copied().unwrap_or(0), 0.);
        while above < need && ix > 0 {
            ix -= 1;
            above += self.floor(ix);
        }
        self.scroll.list.scroll_to(ListOffset { item_ix: ix, offset_in_item: px((above - need).max(0.)) });
    }

    /// The lowest height block `ix` can have: measured, its own; an image
    /// without a size, a diagram or a formula, one line (missing, in
    /// error); the rest, a share of the estimate
    /// (C106).
    fn floor(&self, ix: usize) -> f32 {
        let (height, measured) = self.scroll.height(ix);
        if measured {
            return height;
        }
        match self.doc.blocks.get(ix) {
            Some(Block::Image { height: None, .. } | Block::Mermaid { .. } | Block::Math { .. }) => {
                (self.look.body_size * self.look.line_height + GAP).min(height)
            }
            Some(
                Block::Paragraph(_) | Block::Heading { .. } | Block::Code { .. } | Block::Rule | Block::Image { .. },
            ) => height * 0.8,
            _ => height * 0.5,
        }
    }

    /// What separates the target leaf, drawn, from its place in the view.
    fn goal_delta(&self) -> Option<f32> {
        let g = self.goal.as_ref()?;
        let layout = self.layouts.get(g.leaf)?.as_ref()?;
        let index = g.index.map(|i| to_display(&self.splices[g.leaf], i));
        let y = index.and_then(|i| layout.position_for_index(i)).map_or(layout.bounds().top(), |p| p.y);
        let view = self.scroll.bounds();
        Some(f32::from(y - view.top()) - g.fraction * f32::from(view.size.height))
    }

    fn goal_top(&self, g: &Goal) -> f32 {
        let index = g.index.map(|i| to_display(&self.splices[g.leaf], i));
        self.leaf_y(g.leaf, index) - g.fraction * f32::from(self.scroll.bounds().size.height)
    }

    /// A jump in progress: once the leaf is drawn, the view adjusts to it;
    /// otherwise, it tries again on an estimate that has become better.
    fn settle_goal(&mut self, cx: &mut Context<Self>) {
        let Some(mut goal) = self.goal.take() else { return };
        let max = f32::from(self.scroll.max_offset().height);
        let want = self.goal_top(&goal).clamp(0., max);
        let now = -f32::from(self.scroll.offset().y);
        let drawn = matches!(self.layouts.get(goal.leaf), Some(Some(_)));
        #[cfg(test)]
        self.jump_trace.push(drawn.then(|| now));
        if (drawn && (want - now).abs() <= 0.5) || goal.tries == 0 {
            return;
        }
        goal.tries -= 1;
        self.goal = Some(goal);
        // Drawn, by an exact step, counted by gpui; otherwise, a new
        // anchoring on a table that has become better.
        if drawn {
            self.scroll.list.scroll_by(px(want - now));
        } else {
            let g = self.goal.take().expect("goal");
            self.aim(g.leaf, g.index, g.fraction);
            if let Some(goal) = &mut self.goal {
                goal.tries = g.tries;
            }
        }
        cx.notify();
    }
}

/// The stable ids of the blocks that keep a state (C50), drawn from their
/// content in document order, computed once per document.
pub(super) fn stable_ids(doc: &Document) -> HashMap<(&'static str, LeafId), usize> {
    let mut seen = HashMap::new();
    let mut ids = HashMap::new();
    for b in doc.flat() {
        match b {
            Block::Code { leaf, .. } => {
                ids.insert(("code", *leaf), super::stable_id(&mut seen, [doc.text(*leaf).content.as_str()]));
            }
            Block::Mermaid { leaf } | Block::Math { leaf } => {
                let kind = if matches!(b, Block::Mermaid { .. }) { "diagram" } else { "math" };
                ids.insert((kind, *leaf), super::stable_id(&mut seen, [kind, doc.text(*leaf).content.as_str()]));
                ids.insert(("code", *leaf), super::stable_id(&mut seen, [doc.text(*leaf).content.as_str()]));
            }
            Block::Table { rows, .. } => {
                if let Some(first) = rows.iter().flat_map(|r| &r.cells).next() {
                    let cells = rows.iter().flat_map(|r| &r.cells).map(|&c| doc.text(c).content.as_str());
                    ids.insert(("table", *first), super::stable_id(&mut seen, cells));
                }
            }
            _ => {}
        }
    }
    ids
}

/// What a window frame shares between the blocks it builds.
#[derive(Clone)]
pub(super) struct Sheet {
    pub(super) look: Look,
    /// The width a table can take before scrolling (C90).
    pub(super) available: f32,
    pub(super) scale: f32,
    /// The column width, margins included.
    pub(super) column: f32,
    /// The view of the list, read before gpui holds it borrowed (C106).
    pub(super) view: Bounds<Pixels>,
}
