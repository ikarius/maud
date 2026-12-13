//! The window frame when it draws its own decorations (GNOME): an invisible
//! strip at the top to move it, edges and corners to resize it (C63); its
//! opening size (C64).

use gpui::{
    AnyElement, Context, Corners, CursorStyle, Decorations, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, Pixels, ResizeEdge, Size, Styled, Window, WindowDecorations, div, px, size,
};

use super::Reader;

/// The thickness of the edges to grab for resizing, and of the top strip
/// that moves the window, when it draws its own decorations (C63).
pub(super) const EDGE: f32 = 6.;
pub(super) const STRIP: f32 = 10.;

/// What the window asks of the windowing system (C63).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Frame {
    Move,
    Zoom,
    Resize(ResizeEdge),
}

/// The opening size: 900 px wide at most, 90% of the screen
/// height (C64).
pub(super) fn opening_size(screen: Size<Pixels>) -> Size<Pixels> {
    size(px(900.).min(screen.width), screen.height * 0.9)
}

/// The screen to open on: the primary one, otherwise the smallest of the
/// known screens (it never makes the window overflow), otherwise a fallback
/// size (C64).
pub(super) fn screen_size(primary: Option<Size<Pixels>>, screens: &[Size<Pixels>]) -> Size<Pixels> {
    primary
        .or_else(|| screens.iter().copied().min_by(|a, b| f32::from(a.height).total_cmp(&f32::from(b.height))))
        .unwrap_or(size(px(900.), px(1000.) / 0.9))
}

/// The corner rounding of a floating window, like libadwaita (C70).
pub(super) const RADIUS: f32 = 12.;

/// The corner radii: rounded when the window draws its decorations, square
/// where a side is stuck to the screen, or under server decorations.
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

/// The sides that carry a border line: those of a floating window that are
/// not stuck to the screen, so that one sees where it ends (C88).
pub(super) fn borders(decorations: Decorations) -> gpui::Edges<bool> {
    let Decorations::Client { tiling } = decorations else { return gpui::Edges::default() };
    gpui::Edges { top: !tiling.top, right: !tiling.right, bottom: !tiling.bottom, left: !tiling.left }
}

/// The decorations to request: GNOME draws none, the window takes care of
/// them; elsewhere, the server draws them (C63).
pub(super) fn window_decorations(desktop: Option<&str>) -> WindowDecorations {
    let gnome = desktop.is_some_and(|d| d.split(':').any(|d| d.eq_ignore_ascii_case("gnome")));
    if gnome { WindowDecorations::Client } else { WindowDecorations::Server }
}

/// The Wayland app id: the Flatpak's when it runs as one (`FLATPAK_ID`), so
/// that its launcher gives the window its icon; `maud` otherwise (C132).
pub(super) fn app_id(flatpak_id: Option<&str>) -> String {
    flatpak_id.filter(|id| !id.is_empty()).unwrap_or("maud").into()
}

impl Reader {
    pub(super) fn decorations(&self, window: &Window) -> Decorations {
        #[cfg(test)]
        if let Some(d) = self.decorations {
            return d;
        }
        window.window_decorations()
    }

    /// A request to the windowing system; in tests, it is recorded (the
    /// test window cannot do anything with it).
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

    /// The invisible handles of a window that draws its decorations: the top
    /// strip, the edges and the corners not stuck to the screen (C63).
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
