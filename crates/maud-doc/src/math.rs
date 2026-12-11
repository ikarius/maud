//! LaTeX formulas: source → Typst (mitex) → SVG (typst-svg) → image.
//!
//! mitex translates LaTeX into Typst code, which its definitions (the
//! `@preview/mitex` package, copied under `assets/mitex`) make compilable. Typst
//! typesets with its embedded fonts (New Computer Modern Math), with no
//! network or external package. Nothing here depends on a window: the view calls
//! [`render`] off the interface thread and caches the result.

use std::sync::LazyLock;

use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime};
use typst::layout::{Abs, Frame, FrameItem, Point};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::visualize::Paint;
use typst::{Library, LibraryExt, World};
use typst_layout::PagedDocument;

use crate::raster::{Raster, guarded, rasterize};

/// The look of a formula: the text ink (`0xRRGGBB`) and the body
/// size, in logical pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub ink: u32,
    pub size: f32,
}

impl Eq for Look {}

impl std::hash::Hash for Look {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        (self.ink, self.size.to_bits()).hash(h);
    }
}

/// A ready formula: its image, and its baseline in logical pixels
/// from the top (C19), to align it on the text's baseline.
#[derive(Debug, Clone, PartialEq)]
pub struct Formula {
    pub raster: Raster,
    pub baseline: f32,
}

/// The mitex definitions, by virtual path.
const MITEX: [(&str, &str); 3] = [
    ("/mitex/specs/mod.typ", include_str!("../assets/mitex/specs/mod.typ")),
    ("/mitex/specs/prelude.typ", include_str!("../assets/mitex/specs/prelude.typ")),
    ("/mitex/specs/latex/standard.typ", include_str!("../assets/mitex/specs/latex/standard.typ")),
];

const MAIN: &str = "/main.typ";
/// Typst writes the SVG in points, which resvg reads at 96 dpi: 1 pt = 4/3 px.
const PX_PER_PT: f32 = 4. / 3.;
/// The baseline marker: a transparent character, in a zero-width
/// box, that Typst sets on the baseline like any text (a
/// character without a glyph would leave nothing in the frame).
const MARK: &str = r#"#box(width: 0pt, text(fill: rgb(0, 0, 0, 0), "x"))"#;
const FORMULA: &str = "/formula.typ";

/// The library, the fonts: loaded once for all formulas.
struct Shared {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
}

static SHARED: LazyLock<Shared> = LazyLock::new(|| {
    let fonts: Vec<Font> = typst_assets::fonts().flat_map(|data| Font::iter(Bytes::new(data))).collect();
    Shared { library: LazyHash::new(Library::default()), book: LazyHash::new(FontBook::from_fonts(&fonts)), fonts }
});

fn id(path: &str) -> FileId {
    RootedPath::new(VirtualRoot::Project, VirtualPath::new(path).expect("virtual path")).intern()
}

/// A single-document Typst world: the formula, and the mitex definitions.
struct Single {
    main: Source,
    formula: String,
}

impl World for Single {
    fn library(&self) -> &LazyHash<Library> {
        &SHARED.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &SHARED.book
    }

    fn main(&self) -> FileId {
        self.main.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            return Ok(self.main.clone());
        }
        let path = id.vpath().get_with_slash();
        MITEX
            .iter()
            .find(|(p, _)| *p == path)
            .map(|(_, text)| Source::new(id, text.to_string()))
            .ok_or_else(|| FileError::NotFound(id.vpath().get_without_slash().into()))
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if id.vpath().get_with_slash() == FORMULA {
            return Ok(Bytes::from_string(self.formula.clone()));
        }
        self.source(id).map(|s| Bytes::from_string(s.text().to_string()))
    }

    fn font(&self, index: usize) -> Option<Font> {
        SHARED.fonts.get(index).cloned()
    }

    fn today(&self, _: Option<typst::foundations::Duration>) -> Option<Datetime> {
        None
    }
}

/// The Typst document of an already translated formula: page at its size, with no
/// margin or background, bounded to the glyphs. The translation is read as a file,
/// never inserted into the code: nothing to escape.
fn document(display: bool, look: &Look) -> String {
    format!(
        r##"#import "/mitex/specs/mod.typ": mitex-scope
#set page(width: auto, height: auto, margin: 0pt, fill: none)
#set text(size: {size}pt, fill: rgb("#{ink:06x}"), top-edge: "bounds", bottom-edge: "bounds")
#math.equation(block: {display}, eval("$" + read("{FORMULA}") + "$", scope: mitex-scope)){mark}
"##,
        size = look.size / PX_PER_PT,
        // After a block, it would wrap to a new line: a block has no baseline.
        mark = if display { "" } else { MARK },
        ink = look.ink,
    )
}

/// The formula's baseline, from the top of the page: the position of the
/// marker placed after it, on the same line.
fn baseline(frame: &Frame, at: Point) -> Option<Abs> {
    frame.items().find_map(|(pos, item)| match item {
        FrameItem::Text(t) if matches!(&t.fill, Paint::Solid(c) if c.alpha() == Some(0.)) => Some(at.y + pos.y),
        FrameItem::Group(g) => baseline(&g.frame, at + *pos + Point::new(g.transform.tx, g.transform.ty)),
        _ => None,
    })
}

/// The SVG of the LaTeX formula `tex`, and its baseline; the mitex
/// or Typst error otherwise (C20).
pub fn svg(tex: &str, display: bool, look: &Look) -> Result<(String, f32), String> {
    if tex.trim().is_empty() {
        return Err(crate::lang::tr("formule vide", "empty formula").into());
    }
    let formula =
        mitex::convert_math(tex, None).map_err(|e| crate::tr!("LaTeX illisible : {e}", "unreadable LaTeX: {e}"))?;
    let world = Single { main: Source::new(id(MAIN), document(display, look)), formula };
    let compiled = typst::compile::<PagedDocument>(&world).output;
    // Compilations do not resemble each other: their memory need not last.
    comemo::evict(10);
    let doc = compiled.map_err(|errors| {
        let messages: Vec<String> = errors.iter().map(|e| e.message.to_string()).collect();
        crate::tr!("formule invalide : {}", "invalid formula: {}", messages.join(crate::lang::tr(" ; ", "; ")))
    })?;
    let page = doc.pages().first().ok_or(crate::lang::tr("formule vide", "empty formula"))?;
    let base = if display {
        page.frame.height()
    } else {
        baseline(&page.frame, Point::zero())
            .ok_or(crate::lang::tr("formule sans ligne de base", "formula without a baseline"))?
    };
    Ok((typst_svg::svg(page, &Default::default()), base.to_pt() as f32 * PX_PER_PT))
}

/// The formula `tex`, ready to display at scale `scale` (C19, C20).
pub fn render(tex: &str, display: bool, look: &Look, scale: f32) -> Result<Formula, String> {
    guarded("Typst", || {
        let (svg, baseline) = svg(tex, display, look)?;
        let raster = rasterize(&svg, scale)?;
        // A formula without a single drawn pixel is not a formula (C20).
        if raster.rgba.chunks_exact(4).all(|p| p[3] == 0) {
            return Err(crate::lang::tr("formule vide", "empty formula").into());
        }
        Ok(Formula { raster, baseline })
    })
}

#[cfg(test)]
mod tests;
