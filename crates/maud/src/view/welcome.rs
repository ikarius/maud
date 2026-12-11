//! Lancé sans fichier : l'accueil ; Ctrl+O demande un fichier (C108).

use std::path::PathBuf;

use gpui::{Context, InteractiveElement, IntoElement, ParentElement, Styled, Window, div, img, px, rgb};

use super::{OpenFile, Reader};

/// Le logo, aux couleurs de la charte (`assets/logo`) : sa teinte sombre
/// sur fond clair, la claire sur fond sombre.
const WORDMARK: &str = include_str!("../../../../assets/logo/maud-wordmark.svg");
const DARK_INK: &str = "#4b2e6f";
const LIGHT_INK: &str = "#b497d6";
/// Sa hauteur à l'écran ; le SVG fait 470 × 190.
const LOGO_HEIGHT: f32 = 96.;

impl Reader {
    pub(super) fn open_file(&mut self, _: &OpenFile, window: &mut Window, cx: &mut Context<Self>) {
        self.choose_file(window, cx);
    }

    /// Demande un fichier au sélecteur du système (portail XDG sous GNOME).
    pub(super) fn choose_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(test)]
        {
            // La plateforme de test n'a pas de sélecteur : la demande se
            // compte, la réponse passe par `chosen`.
            let _ = window;
            self.prompted += 1;
            cx.notify();
        }
        #[cfg(not(test))]
        {
            let answer = cx.prompt_for_paths(gpui::PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: None,
            });
            cx.spawn_in(window, async move |this, cx| {
                let answer = answer.await.unwrap_or(Ok(None)).map_err(|e| e.to_string());
                this.update_in(cx, |r, window, cx| r.chosen(answer, window, cx)).ok();
            })
            .detach();
        }
    }

    /// La réponse du sélecteur : un fichier s'ouvre comme un fichier déposé
    /// (C75) ; une annulation ne change rien ; une erreur se dit.
    pub(super) fn chosen(
        &mut self,
        answer: Result<Option<Vec<PathBuf>>, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match answer {
            Ok(Some(paths)) if !paths.is_empty() => self.drop_files(paths, window, cx),
            Ok(_) => {}
            Err(e) => {
                self.say(
                    cx,
                    maud_doc::tr!("sélecteur de fichiers indisponible : {e}", "file chooser unavailable: {e}"),
                );
            }
        }
    }

    /// Le logo au centre, et ce qu'on peut faire.
    pub(super) fn welcome_page(&mut self, window: &mut Window) -> impl IntoElement {
        let p = self.look.palette;
        let scale = window.scale_factor();
        let stale = self.logo.as_ref().is_none_or(|(bg, s, _)| *bg != p.background || *s != scale);
        if stale {
            let dark = luminance(p.background) < 0.5;
            let svg = WORDMARK.replace(DARK_INK, if dark { LIGHT_INK } else { DARK_INK });
            self.logo = maud_doc::raster::rasterize(&svg, LOGO_HEIGHT / 190. * scale)
                .ok()
                .map(|r| (p.background, scale, crate::pictures::to_image(r).0));
        }
        let width = LOGO_HEIGHT * 470. / 190.;
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(24.))
            .children(self.logo.as_ref().map(|(_, _, image)| {
                img(image.clone()).w(px(width)).h(px(LOGO_HEIGHT)).debug_selector(|| "welcome-logo".into())
            }))
            .child(div().text_color(rgb(p.muted)).child(maud_doc::lang::tr(
                "Ctrl+O : ouvrir un fichier Markdown, ou le déposer ici",
                "Ctrl+O: open a Markdown file, or drop it here",
            )))
    }
}

/// La clarté d'une couleur `0xRRGGBB`, de 0 à 1.
fn luminance(color: u32) -> f32 {
    let [r, g, b] = [16, 8, 0].map(|s| ((color >> s) & 0xff) as f32 / 255.);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}
