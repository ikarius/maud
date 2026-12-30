//! A rasterized SVG image: resvg, in gpui's version, bounded in
//! size, safe from third-party engine panics. Shared by diagrams and
//! formulas.

use std::sync::{Arc, LazyLock};

use resvg::{tiny_skia, usvg};

/// The largest side of an image (diagram, formula), in screen pixels: beyond it,
/// the image is scaled down (C52). Texture atlases of common GPUs hold 8192.
pub const MAX_SIDE: u32 = 8192;

/// An image: `width` × `height` RGBA pixels, non-premultiplied alpha.
#[derive(Debug, Clone, PartialEq)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    /// The effective scale: the screen's, or less if the image was scaled down.
    pub scale: f32,
    pub rgba: Vec<u8>,
}

/// The message of a panic, to report it instead of dying (C17).
fn panic_message(engine: &str, payload: Box<dyn std::any::Any + Send>) -> String {
    let what = payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_default();
    crate::tr!("{engine} a échoué : {what}", "{engine} failed: {what}")
}

/// `work`, its panic turned into an error: a lenient third-party engine can
/// panic on unexpected input, Maud must not die from it (C17). `engine` names it in the message.
pub(crate) fn guarded<T>(engine: &str, work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|p| Err(panic_message(engine, p)))
}

/// The system fonts and those of the reading mode (C173), loaded once for all
/// images.
static FONTS: LazyLock<Arc<usvg::fontdb::Database>> = LazyLock::new(|| {
    let mut db = usvg::fontdb::Database::new();
    db.load_system_fonts();
    crate::fonts::FILES.iter().for_each(|f| db.load_font_data(f.to_vec()));
    Arc::new(db)
});

/// The effective scale: `scale`, reduced so that the image fits within
/// [`MAX_SIDE`] (C52).
pub(crate) fn fit(width: f32, height: f32, scale: f32) -> f32 {
    let side = width.max(height) * scale;
    if side > MAX_SIDE as f32 { scale * MAX_SIDE as f32 / side } else { scale }
}

/// The widths of the texts `t0`, `t1`… of `svg`, zero for an empty one.
pub(crate) fn text_widths(svg: &str, count: usize) -> Vec<f32> {
    let options = usvg::Options { fontdb: FONTS.clone(), ..Default::default() };
    let tree = usvg::Tree::from_str(svg, &options).ok();
    let mut widths = vec![0.; count];
    for n in tree.iter().flat_map(|t| t.root().children()) {
        if let Some(w) = n.id().strip_prefix('t').and_then(|i| i.parse().ok()).and_then(|i: usize| widths.get_mut(i)) {
            *w = n.abs_bounding_box().width();
        }
    }
    widths
}

/// `svg` rasterized at scale `scale`, bounded to [`MAX_SIDE`] per side (C52).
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
