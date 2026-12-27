//! The sheet of gestures, shown by Ctrl+H (C86).

use gpui::{Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Styled, div, px, rgb};

use maud_doc::lang::tr;

use super::{Reader, TOC_WIDTH, status};

/// The gestures: the keyboard shortcuts they cover (each one must be there,
/// C86), their displayed name, what they do; in French then in English.
pub(super) const HELP: &[(&[&str], (&str, &str), (&str, &str))] = &[
    (
        &["ctrl-o"],
        ("Ctrl+O", "Ctrl+O"),
        (
            "ouvrir un fichier Markdown (aussi : le déposer sur la fenêtre)",
            "open a Markdown file (or drop it on the window)",
        ),
    ),
    (&["ctrl-t"], ("Ctrl+T", "Ctrl+T"), ("table des matières", "table of contents")),
    (
        &["ctrl-f"],
        ("Ctrl+F", "Ctrl+F"),
        (
            "rechercher ; Entrée, Maj+Entrée : suivante, précédente ; Échap : fermer",
            "search; Enter, Shift+Enter: next, previous; Esc: close",
        ),
    ),
    (&["ctrl-b"], ("Ctrl+B", "Ctrl+B"), ("barre de statut", "status bar")),
    (&["ctrl-m"], ("Ctrl+M", "Ctrl+M"), ("front matter", "front matter")),
    (&["ctrl-i"], ("Ctrl+I", "Ctrl+I"), ("inverser le thème, clair ou sombre", "toggle light/dark theme")),
    (
        &["ctrl-l"],
        ("Ctrl+L", "Ctrl+L"),
        (
            "mode lecture : police très lisible, plus grand, contrasté",
            "reading mode: highly legible font, larger, high contrast",
        ),
    ),
    (
        &["ctrl-=", "ctrl-+", "ctrl-shift-=", "ctrl--"],
        ("Ctrl+=, Ctrl+-, Ctrl+molette", "Ctrl+=, Ctrl+-, Ctrl+wheel"),
        ("agrandir, réduire", "zoom in, zoom out"),
    ),
    (&["ctrl-0"], ("Ctrl+0", "Ctrl+0"), ("taille de la configuration", "reset zoom (configured size)")),
    (&["home", "end"], ("Début, Fin", "Home, End"), ("haut, bas du document", "top, bottom of the document")),
    (
        &["up", "down"],
        ("↑, ↓", "↑, ↓"),
        (
            "deux lignes ; table ouverte : titre précédent, suivant",
            "scroll two lines; with the contents open: previous, next heading",
        ),
    ),
    (
        &["pageup", "pagedown"],
        ("Page↑, Page↓, Maj+Espace, Espace", "PgUp, PgDn, Shift+Space, Space"),
        ("un écran plus haut, plus bas", "one screen up, down"),
    ),
    (
        &["shift-left", "shift-right"],
        ("Maj + ←, → ou Maj+molette", "Shift + ←, → or Shift+wheel"),
        (
            "faire défiler un tableau large (sous le pointeur, sinon le premier en vue)",
            "scroll a wide table (under the pointer, else the first in view)",
        ),
    ),
    (
        &["alt-left", "alt-right", "ctrl-left", "ctrl-right"],
        ("Alt ou Ctrl + ←, →", "Alt or Ctrl + ←, →"),
        (
            "document précédent, suivant (aussi les boutons de la souris) ; « 2/3 » : sa place",
            "previous, next document (also the mouse buttons); \"2/3\": its place",
        ),
    ),
    (
        &["ctrl-c"],
        ("Ctrl+C", "Ctrl+C"),
        ("copier la sélection, ou l'image désignée d'un clic", "copy the selection, or the image a click designated"),
    ),
    (&["ctrl-a"], ("Ctrl+A", "Ctrl+A"), ("tout sélectionner", "select all")),
    (
        &["ctrl-h"],
        ("Ctrl+H", "Ctrl+H"),
        ("cette fiche ; Échap ou un clic : la fermer", "this help; Esc or a click: close it"),
    ),
    (&["ctrl-q", "ctrl-w"], ("Ctrl+Q, Ctrl+W", "Ctrl+Q, Ctrl+W"), ("fermer la fenêtre", "close the window")),
    (
        &[],
        ("clic sur un lien", "click a link"),
        (
            "l'ouvrir ; un autre .md s'ouvre ici ; s'y arrêter : voir où il mène",
            "open it; another .md opens here; rest on it: see where it leads",
        ),
    ),
    (&[], ("déposer un fichier .md", "drop a .md file"), ("l'ouvrir ici", "open it here")),
    (
        &[],
        ("« Copier » sur un bloc de code, une image", "\"Copy\" on a code block, an image"),
        ("copier sa source, l'image (au survol, en haut à droite)", "copy its source, the image (on hover, top right)"),
    ),
];

/// The sheet's version label (C128): "Maud" and the version of Cargo.toml.
pub(super) fn version_label() -> String {
    format!("Maud {}", env!("CARGO_PKG_VERSION"))
}

impl Reader {
    /// The sheet, in the centre of the page; a click anywhere closes it.
    pub(super) fn help_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.base.palette;
        let size = self.base.toc_size;
        let left = if self.toc { TOC_WIDTH } else { 0. };
        let bottom = if self.status { status::status_height(self.base.status_size) } else { 0. };
        div()
            .id("help")
            .occlude()
            .absolute()
            .top_0()
            .right_0()
            .left(px(left))
            .bottom(px(bottom))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|r, _, _, cx| {
                    r.help = false;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .debug_selector(|| "help-card".into())
                    .p(px(20.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(rgb(p.rule))
                    .bg(rgb(p.code_background))
                    .text_size(px(size))
                    .line_height(gpui::relative(1.5))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .gap(px(24.))
                            .child(div().flex().flex_col().text_color(rgb(p.ink)).children(
                                HELP.iter().map(|(_, (fr, en), _)| div().whitespace_nowrap().child(tr(fr, en))),
                            ))
                            .child(div().flex().flex_col().text_color(rgb(p.muted)).children(
                                HELP.iter().map(|(_, _, (fr, en))| div().whitespace_nowrap().child(tr(fr, en))),
                            )),
                    )
                    // The version, discreet, in the bottom right corner (C128).
                    .child(
                        div().mt(px(12.)).flex().justify_end().child(
                            div()
                                .debug_selector(|| "help-version".into())
                                .text_size(px(size * 0.85))
                                .text_color(rgb(p.muted))
                                .child(version_label()),
                        ),
                    ),
            )
    }
}
