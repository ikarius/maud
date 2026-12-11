//! Se déplacer au clavier (C92) et savoir où l'on est (C93) : la section
//! courante sert à la barre de statut, à la table des matières et aux
//! flèches.

use gpui::{Context, Div, InteractiveElement, Styled, Window, div, px, rgb};

use super::{Down, PageDown, PageUp, Reader, TableLeft, TableRight, Up, frame::RADIUS, status};

/// Le temps où la barre de position reste après le dernier mouvement (C94).
pub(super) const POSITION_FOR: std::time::Duration = std::time::Duration::from_secs(1);

impl Reader {
    /// Les titres : leur rang dans la table, leur feuille, leur haut dans le
    /// document, dessinés ou non (C101).
    fn heading_tops(&self) -> Vec<(usize, maud_doc::LeafId, f32)> {
        self.doc.toc().into_iter().enumerate().map(|(i, e)| (i, e.leaf, self.leaf_y(e.leaf, None))).collect()
    }

    /// La section courante, par son rang dans la table : le dernier titre dont
    /// le haut a passé le haut de la vue ; avant le premier, celui-ci s'il
    /// est en vue (C83, C93). À lire après le dessin.
    pub(super) fn current_heading(&self) -> Option<usize> {
        let top = -f32::from(self.scroll.offset().y);
        let bottom = top + f32::from(self.scroll.bounds().size.height);
        let tops = self.heading_tops();
        tops.iter()
            .rfind(|(_, _, y)| *y <= top + 1.)
            .or_else(|| tops.first().filter(|(_, _, y)| *y < bottom))
            .map(|(i, _, _)| *i)
    }

    /// Défile de `dy` (vers le bas si positif), borné au document. Le pas
    /// se compte sur les hauteurs que gpui a mesurées, pas sur la table : au
    /// bord d'un bloc seulement estimé, elle se tromperait (C102).
    pub(super) fn scroll_by(&mut self, dy: f32, cx: &mut Context<Self>) {
        self.restore = None;
        self.goal = None;
        self.step_scroll(dy);
        cx.notify();
    }

    /// Un pas au plus de la marge, que gpui a mesurée ; le reste attend
    /// l'image suivante, qui aura mesuré la suite (C102).
    pub(super) fn step_scroll(&mut self, dy: f32) {
        let reach = super::page::OVERDRAW * 0.9;
        let now = dy.clamp(-reach, reach);
        self.scroll.list.scroll_by(px(now));
        self.pending_scroll = dy - now;
    }

    /// Deux lignes de texte, au zoom courant.
    fn line_step(&self) -> f32 {
        2. * self.look.body_size * self.look.line_height
    }

    /// Une hauteur de vue, moins une ligne pour garder le fil.
    fn page_step(&self) -> f32 {
        (f32::from(self.scroll.bounds().size.height) - self.look.body_size * self.look.line_height)
            .max(self.line_step())
    }

    /// Table ouverte : le titre suivant (ou précédent) amené en haut ; sinon
    /// deux lignes (C92).
    fn step_lines(&mut self, down: bool, cx: &mut Context<Self>) {
        if !self.toc {
            let step = self.line_step();
            self.scroll_by(if down { step } else { -step }, cx);
            return;
        }
        let view = -f32::from(self.scroll.offset().y);
        let tops = self.heading_tops();
        let target = if down {
            tops.iter().find(|(_, _, y)| *y > view + 1.)
        } else {
            tops.iter().rfind(|(_, _, y)| *y < view - 1.)
        };
        if let Some(&(_, leaf, _)) = target {
            self.go_to(leaf, cx);
        }
    }

    pub(super) fn down(&mut self, _: &Down, _: &mut Window, cx: &mut Context<Self>) {
        self.step_lines(true, cx);
    }

    pub(super) fn up(&mut self, _: &Up, _: &mut Window, cx: &mut Context<Self>) {
        self.step_lines(false, cx);
    }

    pub(super) fn page(&mut self, down: bool, cx: &mut Context<Self>) {
        let step = self.page_step();
        self.scroll_by(if down { step } else { -step }, cx);
    }

    pub(super) fn page_down(&mut self, _: &PageDown, _: &mut Window, cx: &mut Context<Self>) {
        self.page(true, cx);
    }

    pub(super) fn page_up(&mut self, _: &PageUp, _: &mut Window, cx: &mut Context<Self>) {
        self.page(false, cx);
    }

    /// Une image : si la page a bougé depuis la précédente, la barre de
    /// position se montre et le délai repart (C94).
    pub(super) fn note_movement(&mut self, cx: &mut Context<Self>) {
        let offset = self.scroll.offset().y;
        let moved = self.last_offset.is_some_and(|last| last != offset);
        self.last_offset = Some(offset);
        if !moved {
            return;
        }
        self.position = true;
        self.position_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(POSITION_FOR).await;
            this.update(cx, |r, cx| {
                r.position = false;
                cx.notify();
            })
            .ok();
        }));
    }

    /// Le trait : sa hauteur dit la part du document en vue, sa position où
    /// l'on est ; rien si le document tient dans la vue (C94).
    pub(super) fn position_bar(&self) -> Option<Div> {
        let max = f32::from(self.scroll.max_offset().height);
        if !self.position || max <= 0.5 {
            return None;
        }
        let bottom = if self.status { status::status_height(self.base.status_size) } else { 0. };
        let view = f32::from(self.scroll.bounds().size.height) - bottom;
        // Le rail, rentré du rayon des coins : le trait ne passe pas sous
        // l'arrondi de la fenêtre.
        let track = (view - 2. * RADIUS).max(24.);
        let height = (track * view / (view + max)).max(24.).min(track);
        let ratio = (f32::from(-self.scroll.offset().y) / max).clamp(0., 1.);
        Some(
            div()
                .debug_selector(|| "position-bar".into())
                .absolute()
                .right(px(4.))
                .top(px(RADIUS + ratio * (track - height)))
                .w(px(3.))
                .h(px(height))
                .rounded(px(1.5))
                .bg(rgb(self.base.palette.muted))
                .opacity(0.6),
        )
    }
}

impl Reader {
    pub(super) fn table_left(&mut self, _: &TableLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.shift_table(-1., window, cx);
    }

    pub(super) fn table_right(&mut self, _: &TableRight, window: &mut Window, cx: &mut Context<Self>) {
        self.shift_table(1., window, cx);
    }

    /// Un tiers de sa largeur visible, borné à ses bouts : le tableau large
    /// sous le pointeur, sinon le premier en vue (C107).
    fn shift_table(&mut self, sign: f32, window: &mut Window, cx: &mut Context<Self>) {
        let view = self.scroll.bounds();
        let painted = self.built.painted.borrow();
        let mut wide: Vec<gpui::ScrollHandle> = {
            let scrolls = self.table_scrolls.borrow();
            self.ids
                .iter()
                .filter(|((kind, leaf), _)| {
                    *kind == "table" && self.leaf_block.get(*leaf).is_some_and(|b| painted.contains(b))
                })
                .filter_map(|(_, id)| scrolls.get(id).cloned())
                .filter(|h| h.max_offset().width > gpui::px(0.5))
                .filter(|h| h.bounds().bottom() > view.top() && h.bounds().top() < view.bottom())
                .collect()
        };
        drop(painted);
        wide.sort_by(|a, b| f32::from(a.bounds().top()).total_cmp(&f32::from(b.bounds().top())));
        let pointer = window.mouse_position();
        let Some(handle) = wide.iter().find(|h| h.bounds().contains(&pointer)).or(wide.first()) else { return };
        let max = f32::from(handle.max_offset().width);
        let step = f32::from(handle.bounds().size.width) / 3.;
        let x = (-f32::from(handle.offset().x) + sign * step).clamp(0., max);
        handle.set_offset(gpui::point(gpui::px(-x), handle.offset().y));
        cx.notify();
    }
}
