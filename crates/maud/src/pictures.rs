//! Les images calculées de la fenêtre (diagrammes, formules) : rendues hors
//! du fil de l'interface, gardées par contenu, aspect et échelle (C51, C58).

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use gpui::RenderImage;
use maud_doc::raster::Raster;
use maud_doc::{diagram, math};

use crate::look::Look;

/// Ce qu'il y a à rendre, avec ce qui le décrit entièrement.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Job {
    /// Un diagramme Mermaid, par sa source.
    Diagram(String),
    /// Une formule LaTeX, par sa source sans délimiteurs ; en bloc ou inline,
    /// à l'encre et à la taille du texte de son bloc (C57, C58).
    Math { tex: String, display: bool, look: math::Look },
}

/// Les aspects des images, tirés de celui du lecteur.
#[derive(Debug, Clone)]
pub struct Looks {
    pub diagram: diagram::Look,
}

impl Looks {
    pub fn new(l: &Look) -> Self {
        Looks { diagram: look(l) }
    }
}

/// Une image rendue, et sa ligne de base en pixels logiques depuis le haut :
/// celle d'une formule inline, le bas de l'image sinon.
pub struct Rendered {
    pub raster: Raster,
    pub baseline: f32,
}

impl Job {
    /// La clé de cette image : ce qu'elle rend, l'aspect qui la concerne,
    /// l'échelle de l'écran.
    pub fn key(&self, looks: &Looks, scale: f32) -> u64 {
        match self {
            Job::Diagram(source) => key(source, &looks.diagram, scale),
            Job::Math { tex, display, look } => key(&(tex, display), look, scale),
        }
    }

    /// L'image, hors du fil de l'interface.
    pub fn render(&self, looks: &Looks, scale: f32) -> Result<Rendered, String> {
        match self {
            Job::Diagram(source) => diagram::render(source, &looks.diagram, scale)
                .map(|raster| Rendered { baseline: raster.height as f32 / raster.scale, raster }),
            Job::Math { tex, display, look } => {
                math::render(tex, *display, look, scale).map(|f| Rendered { raster: f.raster, baseline: f.baseline })
            }
        }
    }
}

/// Une image du cache.
pub enum Entry {
    /// En cours de rendu : la vue montre sa source.
    Pending,
    /// L'image, sa taille affichée et sa ligne de base, en pixels logiques.
    Ready { image: Arc<RenderImage>, width: f32, height: f32, baseline: f32 },
    /// L'erreur du moteur : la vue montre la source et ce message (C17).
    Failed(String),
}

#[derive(Default)]
pub struct Pictures {
    entries: HashMap<u64, Entry>,
    /// Le nombre de rendus lancés, pour que les tests voient le cache (C51).
    #[cfg(test)]
    pub renders: usize,
}

/// Les couleurs et la police du diagramme, tirées de l'aspect (C18).
pub fn look(l: &Look) -> diagram::Look {
    let p = l.palette;
    diagram::Look {
        font: l.body.to_string(),
        background: p.background,
        ink: p.ink,
        muted: p.muted,
        node: p.code_background,
        panel: p.header_background,
        rule: p.rule,
        series: [p.alerts[0], p.alerts[1], p.alerts[2], p.alerts[3], p.alerts[4], p.ty, p.tag, p.constant],
    }
}

/// La clé d'une image : ce qu'elle rend, son aspect, l'échelle de l'écran.
pub fn key(source: &(impl Hash + ?Sized), look: &impl Hash, scale: f32) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (source, look, scale.to_bits()).hash(&mut h);
    h.finish()
}

/// L'image que gpui affiche (BGRA, alpha non prémultiplié) et sa taille en
/// pixels logiques : celle du SVG, quelle que soit l'échelle (C52).
pub fn to_image(r: Raster) -> (Arc<RenderImage>, f32, f32) {
    let (width, height) = (r.width as f32 / r.scale, r.height as f32 / r.scale);
    let mut bgra = r.rgba;
    bgra.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
    let buffer = image::RgbaImage::from_raw(r.width, r.height, bgra).expect("taille de l'image");
    (Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])), width, height)
}

impl Pictures {
    pub fn get(&self, key: u64) -> Option<&Entry> {
        self.entries.get(&key)
    }

    /// Garde les seules images de `used` ; rend les images des autres, à
    /// retirer de l'atlas. Rend aussi les clés de `used` encore inconnues,
    /// désormais en cours.
    pub fn sync(&mut self, used: &HashMap<u64, Job>) -> (Vec<Arc<RenderImage>>, Vec<(u64, Job)>) {
        let gone: Vec<u64> = self.entries.keys().filter(|k| !used.contains_key(k)).copied().collect();
        let dropped = gone
            .into_iter()
            .filter_map(|k| match self.entries.remove(&k) {
                Some(Entry::Ready { image, .. }) => Some(image),
                _ => None,
            })
            .collect();
        let new: Vec<(u64, Job)> =
            used.iter().filter(|(k, _)| !self.entries.contains_key(k)).map(|(k, s)| (*k, s.clone())).collect();
        for (k, _) in &new {
            self.entries.insert(*k, Entry::Pending);
            #[cfg(test)]
            {
                self.renders += 1;
            }
        }
        (dropped, new)
    }

    /// Un rendu fini ; ignoré si son image n'attend plus : sorti du
    /// document entre-temps, ou déjà rendu par un rendu plus ancien revenu
    /// avant lui (une image déjà peinte, remplacée, fuirait dans l'atlas).
    pub fn finish(&mut self, key: u64, result: Result<Rendered, String>) {
        if let Some(slot @ Entry::Pending) = self.entries.get_mut(&key) {
            *slot = match result.map(|r| (to_image(r.raster), r.baseline)) {
                Ok(((image, width, height), baseline)) => Entry::Ready { image, width, height, baseline },
                Err(e) => Entry::Failed(e),
            };
        }
    }

    /// Les clés du cache, pour les tests.
    #[cfg(test)]
    pub fn keys(&self) -> std::collections::HashSet<u64> {
        self.entries.keys().copied().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::{DARK, LIGHT};

    fn reader_look(palette: &'static crate::look::Palette) -> Look {
        let (mut look, _) = Look::new(
            &crate::config::Config::default(),
            &mut crate::look::FontPicker::new(["Inter".to_string(), "JetBrains Mono".to_string()], |_| None),
            gpui::WindowAppearance::Light,
        );
        look.palette = palette;
        look
    }

    // C18 — l'aspect du diagramme porte en valeur le fond, l'encre et la police du lecteur.
    #[test]
    fn c18_diagram_look_takes_the_reader_values() {
        let l = look(&reader_look(&DARK));
        assert_eq!((l.background, l.ink, l.font.as_str()), (DARK.background, DARK.ink, "Inter"));
        assert_eq!(l.background, 0x0d1117);
        assert_eq!((l.node, l.panel, l.rule), (DARK.code_background, DARK.header_background, DARK.rule));
        assert_eq!(look(&reader_look(&LIGHT)).background, LIGHT.background);
    }

    // C51 — la clé change avec la source, l'aspect et l'échelle.
    #[test]
    fn c51_key_covers_source_look_and_scale() {
        let l = look(&reader_look(&LIGHT));
        let k = key("graph TD", &l, 1.);
        assert_eq!(k, key("graph TD", &l, 1.), "témoin : même entrée, même clé");
        assert_ne!(k, key("graph LR", &l, 1.));
        assert_ne!(k, key("graph TD", &l, 2.), "échelle absente de la clé");
        let mut serif = l.clone();
        serif.font = "Noto Serif".into();
        assert_ne!(k, key("graph TD", &serif, 1.), "police absente de la clé");
    }

    // C52 — l'image est en BGRA, à la taille logique du SVG.
    #[test]
    fn c52_image_is_bgra_at_logical_size() {
        let r = Raster { width: 200, height: 100, scale: 2., rgba: [0x11, 0x22, 0x33, 0xff].repeat(200 * 100) };
        let (image, width, height) = to_image(r);
        assert_eq!((width, height), (100., 50.));
        assert_eq!(&image.as_bytes(0).unwrap()[..4], [0x33, 0x22, 0x11, 0xff]);
    }

    fn rendered(raster: Raster) -> Rendered {
        Rendered { baseline: raster.height as f32, raster }
    }

    fn raster() -> Raster {
        Raster { width: 1, height: 1, scale: 1., rgba: vec![0; 4] }
    }

    // C51 — un diagramme modifié ou retiré rend son image, à retirer de l'atlas ;
    // un rendu tardif n'écrase pas une image prête.
    #[test]
    fn c51_sync_returns_images_to_drop_and_ignores_late_renders() {
        let mut d = Pictures::default();
        let used = |keys: &[u64]| keys.iter().map(|k| (*k, Job::Diagram(String::new()))).collect::<HashMap<_, _>>();
        let (dropped, new) = d.sync(&used(&[1]));
        assert!(dropped.is_empty() && new.len() == 1);
        d.finish(1, Ok(rendered(raster())));
        let Some(Entry::Ready { image, .. }) = d.get(1) else { panic!("rendu non posé") };
        let first = image.clone();
        d.finish(1, Ok(rendered(Raster { width: 2, rgba: vec![0; 8], ..raster() })));
        assert!(
            matches!(d.get(1), Some(Entry::Ready { image, .. }) if Arc::ptr_eq(image, &first)),
            "rendu tardif écrit sur une image prête"
        );
        let (dropped, _) = d.sync(&used(&[2]));
        assert_eq!(dropped.len(), 1, "image retirée non rendue pour l'atlas");
        assert!(Arc::ptr_eq(&dropped[0], &first));
        d.finish(1, Ok(rendered(raster())));
        assert!(d.get(1).is_none(), "rendu d'un diagramme retiré posé quand même");
    }
}
