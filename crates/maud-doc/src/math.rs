//! Les formules LaTeX : source → Typst (mitex) → SVG (typst-svg) → image.
//!
//! mitex traduit le LaTeX en code Typst, que ses définitions (le paquet
//! `@preview/mitex`, copié sous `assets/mitex`) rendent compilable. Typst
//! compose avec ses polices embarquées (New Computer Modern Math), sans
//! réseau ni paquet externe. Rien ici ne dépend d'une fenêtre : la vue appelle
//! [`render`] hors du fil de l'interface et met le résultat en cache.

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

/// L'aspect d'une formule : l'encre du texte (`0xRRGGBB`) et la taille du
/// corps, en pixels logiques.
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

/// Une formule prête : son image, et sa ligne de base en pixels logiques
/// depuis le haut (C19), pour la poser sur celle du texte.
#[derive(Debug, Clone, PartialEq)]
pub struct Formula {
    pub raster: Raster,
    pub baseline: f32,
}

/// Les définitions de mitex, par chemin virtuel.
const MITEX: [(&str, &str); 3] = [
    ("/mitex/specs/mod.typ", include_str!("../assets/mitex/specs/mod.typ")),
    ("/mitex/specs/prelude.typ", include_str!("../assets/mitex/specs/prelude.typ")),
    ("/mitex/specs/latex/standard.typ", include_str!("../assets/mitex/specs/latex/standard.typ")),
];

const MAIN: &str = "/main.typ";
/// Typst écrit le SVG en points, que resvg lit à 96 ppp : 1 pt = 4/3 px.
const PX_PER_PT: f32 = 4. / 3.;
/// Le marqueur de ligne de base : un caractère transparent, dans une boîte de
/// largeur nulle, que Typst pose sur la ligne de base comme tout texte (un
/// caractère sans glyphe ne laisserait rien dans le cadre).
const MARK: &str = r#"#box(width: 0pt, text(fill: rgb(0, 0, 0, 0), "x"))"#;
const FORMULA: &str = "/formula.typ";

/// La bibliothèque, les polices : chargées une fois pour toutes les formules.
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
    RootedPath::new(VirtualRoot::Project, VirtualPath::new(path).expect("chemin virtuel")).intern()
}

/// Un monde Typst d'un seul document : la formule, et les définitions mitex.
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

/// Le document Typst d'une formule déjà traduite : page à sa taille, sans
/// marge ni fond, bornée aux glyphes. La traduction est lue comme un fichier,
/// jamais insérée dans le code : rien à échapper.
fn document(display: bool, look: &Look) -> String {
    format!(
        r##"#import "/mitex/specs/mod.typ": mitex-scope
#set page(width: auto, height: auto, margin: 0pt, fill: none)
#set text(size: {size}pt, fill: rgb("#{ink:06x}"), top-edge: "bounds", bottom-edge: "bounds")
#math.equation(block: {display}, eval("$" + read("{FORMULA}") + "$", scope: mitex-scope)){mark}
"##,
        size = look.size / PX_PER_PT,
        // Après un bloc, il passerait à la ligne : un bloc n'a pas de ligne de base.
        mark = if display { "" } else { MARK },
        ink = look.ink,
    )
}

/// La ligne de base de la formule, depuis le haut de la page : la position du
/// marqueur posé derrière elle, sur la même ligne.
fn baseline(frame: &Frame, at: Point) -> Option<Abs> {
    frame.items().find_map(|(pos, item)| match item {
        FrameItem::Text(t) if matches!(&t.fill, Paint::Solid(c) if c.alpha() == Some(0.)) => Some(at.y + pos.y),
        FrameItem::Group(g) => baseline(&g.frame, at + *pos + Point::new(g.transform.tx, g.transform.ty)),
        _ => None,
    })
}

/// Le SVG de la formule LaTeX `tex`, et sa ligne de base ; l'erreur de mitex
/// ou de Typst sinon (C20).
pub fn svg(tex: &str, display: bool, look: &Look) -> Result<(String, f32), String> {
    if tex.trim().is_empty() {
        return Err(crate::lang::tr("formule vide", "empty formula").into());
    }
    let formula =
        mitex::convert_math(tex, None).map_err(|e| crate::tr!("LaTeX illisible : {e}", "unreadable LaTeX: {e}"))?;
    let world = Single { main: Source::new(id(MAIN), document(display, look)), formula };
    let compiled = typst::compile::<PagedDocument>(&world).output;
    // Les compilations ne se ressemblent pas : leur mémoire n'a pas à durer.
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

/// La formule `tex`, prête à afficher à l'échelle `scale` (C19, C20).
pub fn render(tex: &str, display: bool, look: &Look, scale: f32) -> Result<Formula, String> {
    guarded("Typst", || {
        let (svg, baseline) = svg(tex, display, look)?;
        let raster = rasterize(&svg, scale)?;
        // Une formule sans un pixel dessiné n'est pas une formule (C20).
        if raster.rgba.chunks_exact(4).all(|p| p[3] == 0) {
            return Err(crate::lang::tr("formule vide", "empty formula").into());
        }
        Ok(Formula { raster, baseline })
    })
}

#[cfg(test)]
mod tests;
