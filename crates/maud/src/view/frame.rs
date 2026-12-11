//! Le cadre de la fenêtre quand elle dessine ses propres décorations (GNOME) :
//! une bande invisible en haut pour la déplacer, des bords et des coins pour
//! la redimensionner (C63) ; sa taille d'ouverture (C64).

use gpui::{
    AnyElement, Context, Corners, CursorStyle, Decorations, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, Pixels, ResizeEdge, Size, Styled, Window, WindowDecorations, div, px, size,
};

use super::Reader;

/// L'épaisseur des bords à saisir pour redimensionner, et de la bande du haut
/// qui déplace la fenêtre, quand elle dessine ses propres décorations (C63).
pub(super) const EDGE: f32 = 6.;
pub(super) const STRIP: f32 = 10.;

/// Ce que la fenêtre demande au système de fenêtrage (C63).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Frame {
    Move,
    Zoom,
    Resize(ResizeEdge),
}

/// La taille d'ouverture : 900 px de large au plus, 90 % de la hauteur de
/// l'écran (C64).
pub(super) fn opening_size(screen: Size<Pixels>) -> Size<Pixels> {
    size(px(900.).min(screen.width), screen.height * 0.9)
}

/// L'écran sur lequel s'ouvrir : le principal, sinon le plus petit des écrans
/// connus (il ne fait jamais déborder), sinon une taille de repli (C64).
pub(super) fn screen_size(primary: Option<Size<Pixels>>, screens: &[Size<Pixels>]) -> Size<Pixels> {
    primary
        .or_else(|| screens.iter().copied().min_by(|a, b| f32::from(a.height).total_cmp(&f32::from(b.height))))
        .unwrap_or(size(px(900.), px(1000.) / 0.9))
}

/// L'arrondi des coins d'une fenêtre flottante, comme libadwaita (C70).
pub(super) const RADIUS: f32 = 12.;

/// Les rayons des coins : arrondis quand la fenêtre dessine ses décorations,
/// carrés là où un côté est collé à l'écran, ou sous décorations du serveur.
pub(super) fn corners(decorations: Decorations) -> Corners<Pixels> {
    let Decorations::Client { tiling } = decorations else { return Corners::default() };
    let round = |a: bool, b: bool| if a || b { px(0.) } else { px(RADIUS) };
    Corners {
        top_left: round(tiling.top, tiling.left),
        top_right: round(tiling.top, tiling.right),
        bottom_left: round(tiling.bottom, tiling.left),
        bottom_right: round(tiling.bottom, tiling.right),
    }
}

/// Les côtés qui portent un liseré : ceux d'une fenêtre flottante qui ne
/// sont pas collés à l'écran, pour qu'on voie où elle s'arrête (C88).
pub(super) fn borders(decorations: Decorations) -> gpui::Edges<bool> {
    let Decorations::Client { tiling } = decorations else { return gpui::Edges::default() };
    gpui::Edges { top: !tiling.top, right: !tiling.right, bottom: !tiling.bottom, left: !tiling.left }
}

/// Les décorations à demander : GNOME n'en dessine pas, la fenêtre s'en
/// charge ; ailleurs, le serveur les dessine (C63).
pub(super) fn window_decorations(desktop: Option<&str>) -> WindowDecorations {
    let gnome = desktop.is_some_and(|d| d.split(':').any(|d| d.eq_ignore_ascii_case("gnome")));
    if gnome { WindowDecorations::Client } else { WindowDecorations::Server }
}

impl Reader {
    pub(super) fn decorations(&self, window: &Window) -> Decorations {
        #[cfg(test)]
        if let Some(d) = self.decorations {
            return d;
        }
        window.window_decorations()
    }

    /// Une demande au système de fenêtrage ; en test, elle est retenue (la
    /// fenêtre de test n'en sait rien faire).
    pub(super) fn frame(&mut self, frame: Frame, window: &mut Window) {
        #[cfg(test)]
        {
            let _ = window;
            self.frames.push(frame);
        }
        #[cfg(not(test))]
        match frame {
            Frame::Move => window.start_window_move(),
            Frame::Zoom => window.zoom_window(),
            Frame::Resize(edge) => window.start_window_resize(edge),
        }
    }

    /// Les poignées invisibles d'une fenêtre qui dessine ses décorations : la
    /// bande du haut, les bords et les coins non collés à l'écran (C63).
    pub(super) fn frame_handles(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Decorations::Client { tiling } = self.decorations(window) else { return Vec::new() };
        let mut out = Vec::new();
        out.push(
            div()
                .id("frame-move")
                .debug_selector(|| "frame-move".into())
                .occlude()
                .absolute()
                .top(px(if tiling.top { 0. } else { EDGE }))
                .left_0()
                .w_full()
                .h(px(STRIP))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|r, e: &MouseDownEvent, window, cx| {
                        r.frame(if e.click_count >= 2 { Frame::Zoom } else { Frame::Move }, window);
                        cx.stop_propagation();
                    }),
                )
                .into_any_element(),
        );
        let corner = px(2. * EDGE);
        let edges = [
            (ResizeEdge::Top, "frame-top", !tiling.top, CursorStyle::ResizeUpDown),
            (ResizeEdge::Bottom, "frame-bottom", !tiling.bottom, CursorStyle::ResizeUpDown),
            (ResizeEdge::Left, "frame-left", !tiling.left, CursorStyle::ResizeLeftRight),
            (ResizeEdge::Right, "frame-right", !tiling.right, CursorStyle::ResizeLeftRight),
            (ResizeEdge::TopLeft, "frame-top-left", !tiling.top && !tiling.left, CursorStyle::ResizeUpLeftDownRight),
            (ResizeEdge::TopRight, "frame-top-right", !tiling.top && !tiling.right, CursorStyle::ResizeUpRightDownLeft),
            (
                ResizeEdge::BottomLeft,
                "frame-bottom-left",
                !tiling.bottom && !tiling.left,
                CursorStyle::ResizeUpRightDownLeft,
            ),
            (
                ResizeEdge::BottomRight,
                "frame-bottom-right",
                !tiling.bottom && !tiling.right,
                CursorStyle::ResizeUpLeftDownRight,
            ),
        ];
        for (edge, name, free, cursor) in edges {
            if !free {
                continue;
            }
            let d = div().id(name).debug_selector(move || name.into()).occlude().absolute().cursor(cursor);
            let d = match edge {
                ResizeEdge::Top => d.top_0().left(corner).right(corner).h(px(EDGE)),
                ResizeEdge::Bottom => d.bottom_0().left(corner).right(corner).h(px(EDGE)),
                ResizeEdge::Left => d.left_0().top(corner).bottom(corner).w(px(EDGE)),
                ResizeEdge::Right => d.right_0().top(corner).bottom(corner).w(px(EDGE)),
                ResizeEdge::TopLeft => d.top_0().left_0().size(corner),
                ResizeEdge::TopRight => d.top_0().right_0().size(corner),
                ResizeEdge::BottomLeft => d.bottom_0().left_0().size(corner),
                ResizeEdge::BottomRight => d.bottom_0().right_0().size(corner),
            };
            out.push(
                d.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |r, _: &MouseDownEvent, window, cx| {
                        r.frame(Frame::Resize(edge), window);
                        cx.stop_propagation();
                    }),
                )
                .into_any_element(),
            );
        }
        out
    }
}
