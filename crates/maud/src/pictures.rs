//! The computed images of the window (diagrams, formulas): rendered off the
//! UI thread, kept by content, look and scale (C51, C58).

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use gpui::RenderImage;
use maud_doc::raster::Raster;
use maud_doc::{diagram, math};

use crate::look::{Look, READING_SLICES};

/// What there is to render, with what describes it entirely.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Job {
    /// A Mermaid diagram, by its source.
    Diagram(String),
    /// A LaTeX formula, by its source without delimiters; block or inline,
    /// in the ink and at the text size of its block (C57, C58).
    Math { tex: String, display: bool, look: math::Look },
}

/// The looks of the images, drawn from that of the reader.
#[derive(Debug, Clone)]
pub struct Looks {
    pub diagram: diagram::Look,
}

impl Looks {
    pub fn new(l: &Look) -> Self {
        Looks { diagram: look(l) }
    }
}

/// A rendered image, and its baseline in logical pixels from the top:
/// that of an inline formula, the bottom of the image otherwise.
pub struct Rendered {
    pub raster: Raster,
    pub baseline: f32,
}

impl Job {
    /// The key of this image: what it renders, the look that concerns it,
    /// the screen scale.
    pub fn key(&self, looks: &Looks, scale: f32) -> u64 {
        match self {
            Job::Diagram(source) => key(source, &looks.diagram, scale),
            Job::Math { tex, display, look } => key(&(tex, display), look, scale),
        }
    }

    /// The image, off the UI thread.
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

/// An image of the cache.
pub enum Entry {
    /// Being rendered: the view shows its source.
    Pending,
    /// The image, its displayed size and its baseline, in logical pixels.
    Ready { image: Arc<RenderImage>, width: f32, height: f32, baseline: f32 },
    /// The engine's error: the view shows the source and this message (C17).
    Failed(String),
}

#[derive(Default)]
pub struct Pictures {
    entries: HashMap<u64, Entry>,
    /// The number of renders started, so that the tests see the cache (C51).
    #[cfg(test)]
    pub renders: usize,
}

/// The colours and font of the diagram, drawn from the look (C18).
pub fn look(l: &Look) -> diagram::Look {
    let p = l.palette;
    let series = [p.alerts[0], p.alerts[1], p.alerts[2], p.alerts[3], p.alerts[4], p.ty, p.tag, p.constant];
    diagram::Look {
        font: l.body.to_string(),
        background: p.background,
        ink: p.ink,
        muted: p.muted,
        node: p.code_background,
        panel: p.header_background,
        rule: p.rule,
        series,
        slices: if l.reading { READING_SLICES[usize::from(p.dark)] } else { series },
    }
}

/// The key of an image: what it renders, its look, the screen scale.
pub fn key(source: &(impl Hash + ?Sized), look: &impl Hash, scale: f32) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (source, look, scale.to_bits()).hash(&mut h);
    h.finish()
}

/// The image gpui displays (BGRA, non-premultiplied alpha) and its size in
/// logical pixels: that of the SVG, whatever the scale (C52).
pub fn to_image(r: Raster) -> (Arc<RenderImage>, f32, f32) {
    let (width, height) = (r.width as f32 / r.scale, r.height as f32 / r.scale);
    let mut bgra = r.rgba;
    bgra.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
    let buffer = image::RgbaImage::from_raw(r.width, r.height, bgra).expect("image size");
    (Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])), width, height)
}

impl Pictures {
    pub fn get(&self, key: u64) -> Option<&Entry> {
        self.entries.get(&key)
    }

    /// Keeps only the images of `used`; returns the images of the others, to
    /// be removed from the atlas. Also returns the keys of `used` still unknown,
    /// now pending.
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

    /// A finished render; ignored if its image is no longer waiting: gone from
    /// the document in the meantime, or already rendered by an older render that
    /// came back before it (an image already painted, if replaced, would leak in the atlas).
    pub fn finish(&mut self, key: u64, result: Result<Rendered, String>) {
        if let Some(slot @ Entry::Pending) = self.entries.get_mut(&key) {
            *slot = match result.map(|r| (to_image(r.raster), r.baseline)) {
                Ok(((image, width, height), baseline)) => Entry::Ready { image, width, height, baseline },
                Err(e) => Entry::Failed(e),
            };
        }
    }

    /// The keys of the cache, for the tests.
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

    // C18 — the diagram look carries, as values, the reader's background, ink and font.
    #[test]
    fn c18_diagram_look_takes_the_reader_values() {
        let l = look(&reader_look(&DARK));
        assert_eq!((l.background, l.ink, l.font.as_str()), (DARK.background, DARK.ink, "Inter"));
        assert_eq!(l.background, 0x0d1117);
        assert_eq!((l.node, l.panel, l.rule), (DARK.code_background, DARK.header_background, DARK.rule));
        assert_eq!(look(&reader_look(&LIGHT)).background, LIGHT.background);
        assert_eq!(l.slices, l.series, "parts du mode ordinaire");
        // C170 — those of the reading mode, in each theme.
        for (palette, slices) in [(&LIGHT, READING_SLICES[0]), (&DARK, READING_SLICES[1])] {
            let (reading, _) = reader_look(palette).reading(&crate::config::Config::default());
            assert_eq!(look(&reading).slices, slices);
        }
    }

    // C51 — the key changes with the source, the look and the scale.
    #[test]
    fn c51_key_covers_source_look_and_scale() {
        let l = look(&reader_look(&LIGHT));
        let k = key("graph TD", &l, 1.);
        assert_eq!(k, key("graph TD", &l, 1.), "control: same input, same key");
        assert_ne!(k, key("graph LR", &l, 1.));
        assert_ne!(k, key("graph TD", &l, 2.), "scale missing from the key");
        let mut serif = l.clone();
        serif.font = "Noto Serif".into();
        assert_ne!(k, key("graph TD", &serif, 1.), "font missing from the key");
    }

    // C52 — the image is BGRA, at the logical size of the SVG.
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

    // C51 — a changed or removed diagram returns its image, to be removed from the atlas;
    // a late render does not overwrite a ready image.
    #[test]
    fn c51_sync_returns_images_to_drop_and_ignores_late_renders() {
        let mut d = Pictures::default();
        let used = |keys: &[u64]| keys.iter().map(|k| (*k, Job::Diagram(String::new()))).collect::<HashMap<_, _>>();
        let (dropped, new) = d.sync(&used(&[1]));
        assert!(dropped.is_empty() && new.len() == 1);
        d.finish(1, Ok(rendered(raster())));
        let Some(Entry::Ready { image, .. }) = d.get(1) else { panic!("render not set") };
        let first = image.clone();
        d.finish(1, Ok(rendered(Raster { width: 2, rgba: vec![0; 8], ..raster() })));
        assert!(
            matches!(d.get(1), Some(Entry::Ready { image, .. }) if Arc::ptr_eq(image, &first)),
            "late render written over a ready image"
        );
        let (dropped, _) = d.sync(&used(&[2]));
        assert_eq!(dropped.len(), 1, "removed image not returned for the atlas");
        assert!(Arc::ptr_eq(&dropped[0], &first));
        d.finish(1, Ok(rendered(raster())));
        assert!(d.get(1).is_none(), "render of a removed diagram set anyway");
    }
}
