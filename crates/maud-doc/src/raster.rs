//! Une image SVG rastérisée : resvg, dans la version de gpui, bornée en
//! taille, à l'abri des paniques des moteurs tiers. Commune aux diagrammes et
//! aux formules.

use std::sync::{Arc, LazyLock};

use resvg::{tiny_skia, usvg};

/// Le plus grand côté d'une image (diagramme, formule), en pixels de l'écran : au-delà,
/// elle est réduite (C52). Les atlas de texture des GPU courants en tiennent 8192.
pub const MAX_SIDE: u32 = 8192;

/// Une image : `width` × `height` pixels RGBA, alpha non prémultiplié.
#[derive(Debug, Clone, PartialEq)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    /// L'échelle effective : celle de l'écran, ou moins si l'image a été réduite.
    pub scale: f32,
    pub rgba: Vec<u8>,
}

/// Le message d'une panique, pour le dire au lieu de mourir (C17).
fn panic_message(engine: &str, payload: Box<dyn std::any::Any + Send>) -> String {
    let what = payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_default();
    crate::tr!("{engine} a échoué : {what}", "{engine} failed: {what}")
}

/// `work`, sa panique changée en erreur : un moteur tiers indulgent peut
/// paniquer sur une entrée imprévue, Maud ne doit pas en mourir (C17). `engine` le nomme dans le message.
pub(crate) fn guarded<T>(engine: &str, work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|p| Err(panic_message(engine, p)))
}

/// Les polices du système, chargées une fois pour toutes les images.
static FONTS: LazyLock<Arc<usvg::fontdb::Database>> = LazyLock::new(|| {
    let mut db = usvg::fontdb::Database::new();
    db.load_system_fonts();
    Arc::new(db)
});

/// L'échelle effective : `scale`, réduite pour que l'image tienne dans
/// [`MAX_SIDE`] (C52).
pub(crate) fn fit(width: f32, height: f32, scale: f32) -> f32 {
    let side = width.max(height) * scale;
    if side > MAX_SIDE as f32 { scale * MAX_SIDE as f32 / side } else { scale }
}

/// `svg` rastérisé à l'échelle `scale`, borné à [`MAX_SIDE`] de côté (C52).
pub fn rasterize(svg: &str, scale: f32) -> Result<Raster, String> {
    let options = usvg::Options { fontdb: FONTS.clone(), ..Default::default() };
    let tree =
        usvg::Tree::from_str(svg, &options).map_err(|e| crate::tr!("SVG illisible : {e}", "unreadable SVG: {e}"))?;
    let size = tree.size();
    let scale = fit(size.width(), size.height(), scale);
    let (width, height) = ((size.width() * scale).ceil() as u32, (size.height() * scale).ceil() as u32);
    let mut pixmap =
        tiny_skia::Pixmap::new(width.max(1), height.max(1)).ok_or(crate::lang::tr("image vide", "empty image"))?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    let rgba = pixmap.pixels().iter().flat_map(|p| {
        let c = p.demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    });
    Ok(Raster { width: pixmap.width(), height: pixmap.height(), scale, rgba: rgba.collect() })
}
