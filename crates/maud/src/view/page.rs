//! La page virtualisée : un élément de `gpui::list` par bloc de
//! premier niveau. Seuls les blocs en vue sont bâtis et peints, plus une
//! marge mesurée d'avance (C99). Les positions se comptent en pixels du
//! document, sur une table des hauteurs : mesurées pour les blocs déjà
//! dessinés, estimées pour les autres (C100).

use std::collections::{HashMap, HashSet};

use gpui::{
    AnyElement, Bounds, Context, IntoElement, ListAlignment, ListOffset, ListState, ParentElement, Pixels, Point, Size,
    Styled, Window, canvas, div, point, prelude::FluentBuilder, px, size,
};
use maud_doc::{Block, Document, LeafId};

use super::{GAP, Paint, Reader, SIDE, to_display};
use crate::look::Look;

/// La marge bâtie et mesurée sous la vue, sans être peinte (C99).
pub(super) const OVERDRAW: f32 = 800.;
/// Les marges haute et basse de la page.
pub(super) const PAGE_TOP: f32 = 48.;

/// Le défilement de la page : la position de gpui (un bloc et un décalage
/// dans ce bloc), traduite en pixels du document par la table des hauteurs.
pub(super) struct Page {
    pub(super) list: ListState,
    /// La hauteur de chaque bloc, et leur cumul : `tops[i]` est le haut du
    /// bloc `i`, `tops[n]` la hauteur totale (C105).
    heights: Vec<f32>,
    tops: Vec<f32>,
    /// Les blocs dont la hauteur vient de gpui, non d'une estimation (C106).
    measured: Vec<bool>,
    /// Ce pour quoi la table a été estimée : document, zoom, taille du
    /// texte, largeur de colonne, front matter et barre de statut (C103).
    pub(super) made_for: Option<(usize, i32, u32, u32, bool, bool)>,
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

    /// Une nouvelle table, et son cumul.
    pub(super) fn set_heights(&mut self, heights: Vec<f32>) {
        self.measured = vec![false; heights.len()];
        self.heights = heights;
        self.sum();
    }

    /// La hauteur mesurée d'un bloc ; le cumul se refait par `sum`.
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

    /// La hauteur du bloc `ix`, et si gpui l'a mesurée.
    fn height(&self, ix: usize) -> (f32, bool) {
        (self.heights.get(ix).copied().unwrap_or(0.), self.measured.get(ix).copied().unwrap_or(false))
    }

    /// La hauteur du bloc `ix`, mesurée ou estimée (C113).
    pub(super) fn block_height(&self, ix: usize) -> f32 {
        self.height(ix).0
    }

    /// La hauteur des blocs avant `ix`.
    pub(super) fn before(&self, ix: usize) -> f32 {
        self.tops[ix.min(self.heights.len())]
    }

    fn total(&self) -> f32 {
        self.tops[self.heights.len()]
    }

    /// Comme `ScrollHandle::offset` : le haut de la vue, en négatif.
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

    /// Comme `ScrollHandle::set_offset` : le haut de la vue à `-p.y`.
    pub(super) fn set_offset(&self, p: Point<Pixels>) {
        let y = (-f32::from(p.y)).max(0.);
        // Le premier bloc dont le bas passe `y` : les blocs vides sont sautés.
        let ix = self.tops[1..].partition_point(|&bottom| bottom <= y);
        let offset = if ix == self.heights.len() { 0. } else { y - self.tops[ix] };
        self.list.scroll_to(ListOffset { item_ix: ix, offset_in_item: px(offset) });
    }

    /// Le bas du document, quelle que soit l'estimation : gpui remonte
    /// jusqu'à remplir la vue (C100).
    pub(super) fn to_end(&self) {
        self.list.scroll_to(ListOffset { item_ix: self.heights.len(), offset_in_item: px(0.) });
    }
}

/// La hauteur estimée d'un bloc jamais dessiné, écart compris (C100) : des
/// lignes de texte à la largeur de la colonne, des lignes de code, la
/// taille d'une image.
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

/// Où aller : une feuille, à une position de son texte affiché, placée à
/// une fraction de la hauteur de la vue ; réglée après chaque image tant
/// qu'elle n'y est pas (C101).
#[derive(Clone, Copy, Debug)]
pub(super) struct Goal {
    pub(super) leaf: LeafId,
    pub(super) index: Option<usize>,
    pub(super) fraction: f32,
    pub(super) tries: u8,
}

/// Ce qu'une image de la fenêtre a bâti, pour la fin de l'image.
#[derive(Default)]
pub(super) struct Built {
    /// Les blocs bâtis (visibles et marge) et ceux réellement peints.
    pub(super) rendered: Vec<usize>,
    pub(super) painted: std::rc::Rc<std::cell::RefCell<HashSet<usize>>>,
    /// Les blocs bâtis par la dernière image : la suivante ne vide que
    /// leurs mises en page (C105) ; les tests les comptent (C99).
    pub(super) last: Vec<usize>,
}

impl Reader {
    /// Avant une image : la table des hauteurs suit le document et le zoom ;
    /// les mises en page de l'image d'avant tombent (C99).
    pub(super) fn begin_page(&mut self, width: f32) {
        let key =
            (self.doc_gen, self.zoom, self.look.body_size.to_bits(), width.to_bits(), self.front_matter, self.status);
        let remake = self.scroll.made_for != Some(key);
        // Même document, autre mise en page : la vue se tient au titre
        // qu'elle montrait, pris tant que les mises en page d'avant valent
        // (C103).
        if remake && self.scroll.made_for.is_some_and(|k| k.0 == self.doc_gen) && self.restore.is_none() {
            self.restore = Some(self.mark());
            self.applied = None;
        }
        // Les mises en page de l'image d'avant tombent : seules celles des
        // blocs qu'elle a bâtis existent ; tout repart si le document change
        // (C105).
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
            // Une modification hors de vue : la vue y va, au tiers, plutôt
            // qu'au titre qu'elle montrait (C110). Un bloc sans feuille
            // (image) se vise par la feuille qui le précède.
            if let Some(block) = self.follow.take() {
                let leaves = self.block_leaves[block].clone();
                let leaf = if leaves.is_empty() { leaves.start.saturating_sub(1) } else { leaves.start };
                if leaf < self.doc.leaves.len() {
                    self.restore = None;
                    self.aim(leaf, None, 1. / 3.);
                }
            }
            // La liste repart en haut : la position voulue se pose avant
            // qu'elle se dessine, sur la table neuve (C103).
            // Par le bloc du haut s'il se retrouve, sinon par le titre (C113).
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

    /// La marge basse de la page : la barre de statut ne couvre jamais la
    /// dernière ligne (C83).
    pub(super) fn page_bottom(&self) -> f32 {
        if self.status { PAGE_TOP.max(super::status::status_height(self.base.status_size) + GAP) } else { PAGE_TOP }
    }

    /// Un bloc de premier niveau, bâti à la demande de gpui ; un calque sans
    /// taille dit s'il est peint (C99).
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
                drawn: &mut self.drawn,
                wrap_at: None,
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
        // Le bloc d'un saut en cours : peint sous sa place, il demande à gpui
        // de refaire la liste plus bas dans l'image même, avant la peinture
        // (C106). gpui ne sait que descendre ainsi : l'ancrage d'`aim` met
        // la cible sous sa place.
        let aim = self.goal.as_ref().filter(|g| self.leaf_block.get(g.leaf) == Some(&ix)).and_then(|g| {
            let layout = self.layouts.get(g.leaf)?.clone()?;
            let index = g.index.map(|i| to_display(&self.splices[g.leaf], i));
            Some((layout, index, g.fraction, sheet.view))
        });
        div()
            .relative()
            .w_full()
            .child(
                div()
                    .max_w(px(sheet.column))
                    .mx_auto()
                    .px(px(SIDE))
                    .when(ix == 0, |d| d.pt(px(PAGE_TOP)))
                    .pb(px(if last {
                        self.page_bottom()
                    } else if hidden {
                        0.
                    } else {
                        GAP
                    }))
                    .children(content),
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

    /// Après une image : les blocs mesurés donnent leur hauteur ; ceux bâtis
    /// pour la marge sans être peints perdent leurs mises en page, dont les
    /// bornes n'existent pas (C99) ; les images servies restent au cache
    /// (C98) ; un saut en cours se règle (C101).
    pub(super) fn end_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Gardés jusqu'à la prochaine image : `rects` s'y fie (C99).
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
        // Le cumul ne se refait que si une hauteur a changé (C105).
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
        // Un grand pas, une marge à la fois (C102).
        if self.pending_scroll != 0. {
            self.step_scroll(self.pending_scroll);
            cx.notify();
        }
    }

    /// La position d'une feuille dans le document, en pixels : exacte si elle
    /// est dessinée (au caractère `index` du texte affiché), le haut de son
    /// bloc sinon (C101).
    pub(super) fn leaf_y(&self, leaf: LeafId, index: Option<usize>) -> f32 {
        let top = -f32::from(self.scroll.offset().y);
        let view = self.scroll.bounds().top();
        if let Some(Some(layout)) = self.layouts.get(leaf) {
            let y = index.and_then(|i| layout.position_for_index(i)).map_or(layout.bounds().top(), |p| p.y);
            return top + f32::from(y - view);
        }
        let block = self.leaf_block.get(leaf).copied().unwrap_or(0);
        // Le haut de son bloc, plus ce qu'on sait de ce qui précède le texte
        // de sa première feuille : la marge de la page, celle d'un titre.
        let mut y = self.scroll.before(block) + if block == 0 { PAGE_TOP } else { 0. };
        if let Some(Block::Heading { level, leaf: first, .. }) = self.doc.blocks.get(block)
            && *first == leaf
        {
            y += self.look.body_size * [2.0, 1.5, 1.25, 1.0, 0.875, 0.85][usize::from(*level).clamp(1, 6) - 1] * 0.5;
        }
        y
    }

    /// Va à une feuille, dessinée ou non (C101). Dessinée, d'un pas exact ;
    /// sinon, la vue s'ancre pour qu'elle tombe sous sa place, et son bloc
    /// demande à gpui de la remonter dans l'image même (C106).
    pub(super) fn aim(&mut self, leaf: LeafId, index: Option<usize>, fraction: f32) {
        let goal = Goal { leaf, index, fraction, tries: 6 };
        self.scroll_to(self.goal_top(&goal));
        self.goal = Some(goal);
        if let Some(delta) = self.goal_delta() {
            self.scroll.list.scroll_by(px(delta));
            return;
        }
        // Son bloc sous sa place, jamais au-dessus : au-dessus de lui, les
        // blocs comptent pour leur hauteur la plus basse possible. Le bloc
        // entier est bâti avec la cible, et gpui la remonte au pixel (C106).
        let need = fraction * f32::from(self.scroll.bounds().size.height);
        let (mut ix, mut above) = (self.leaf_block.get(leaf).copied().unwrap_or(0), 0.);
        while above < need && ix > 0 {
            ix -= 1;
            above += self.floor(ix);
        }
        self.scroll.list.scroll_to(ListOffset { item_ix: ix, offset_in_item: px((above - need).max(0.)) });
    }

    /// La hauteur la plus basse que peut avoir le bloc `ix` : mesurée, la
    /// sienne ; une image sans taille, un diagramme ou une formule, une
    /// ligne (absente, en erreur) ; le reste, une part de l'estimation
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

    /// Ce qui sépare la feuille visée, dessinée, de sa place dans la vue.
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

    /// Un saut en cours : la feuille dessinée, la vue se règle sur elle ;
    /// sinon, elle réessaie sur une estimation devenue meilleure.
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
        // Dessinée, d'un pas exact, compté par gpui ; sinon, un nouvel
        // ancrage sur une table devenue meilleure.
        if drawn {
            self.scroll.list.scroll_by(px(want - now));
        } else {
            let g = self.goal.take().expect("but");
            self.aim(g.leaf, g.index, g.fraction);
            if let Some(goal) = &mut self.goal {
                goal.tries = g.tries;
            }
        }
        cx.notify();
    }
}

/// Les id stables des blocs qui gardent un état (C50), tirés de leur
/// contenu dans l'ordre du document, calculés une fois par document.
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

/// Ce qu'une image de la fenêtre partage entre les blocs qu'elle bâtit.
#[derive(Clone)]
pub(super) struct Sheet {
    pub(super) look: Look,
    /// La largeur que peut prendre un tableau avant de défiler (C90).
    pub(super) available: f32,
    pub(super) scale: f32,
    /// La largeur de la colonne, marges comprises.
    pub(super) column: f32,
    /// La vue de la liste, lue avant que gpui la tienne empruntée (C106).
    pub(super) view: Bounds<Pixels>,
}
