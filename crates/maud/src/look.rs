//! The resolved look: the configuration, its checked fonts (C13) and the
//! theme palette (C45).

use std::collections::{HashMap, HashSet};

use gpui::{SharedString, WindowAppearance};
use maud_doc::AlertKind;
use maud_doc::syntax::Token;

use crate::config::{Config, HeadingFont, Mode};

/// The names gpui 0.2.2 adds to its known fonts without them being
/// installed: its fallback stack and its virtual names (`text_system.rs`).
const GPUI_PHANTOMS: &[&str] = &[
    ".ZedMono",
    ".ZedSans",
    ".SystemUIFont",
    "Helvetica",
    "Segoe UI",
    "Ubuntu",
    "Adwaita Sans",
    "Cantarell",
    "Noto Sans",
    "DejaVu Sans",
    "Arial",
];

/// The fonts actually present: those of gpui, minus its phantom names that
/// fontconfig does not know (`installed`); without fontconfig, minus all of them.
pub fn real_fonts(gpui: impl IntoIterator<Item = String>, installed: Option<&HashSet<String>>) -> Vec<String> {
    gpui.into_iter()
        .filter(|n| !GPUI_PHANTOMS.contains(&n.as_str()) || installed.is_some_and(|i| i.contains(n)))
        .collect()
}

#[cfg(test)]
mod tests;

/// The colours of a theme, as `0xRRGGBB` (GitHub palettes).
#[derive(Debug, PartialEq)]
pub struct Palette {
    pub background: u32,
    pub ink: u32,
    pub muted: u32,
    pub link: u32,
    pub code_background: u32,
    pub selection: u32,
    /// The matches of a search, and the current one (C61).
    pub found: u32,
    /// `==highlighted==` text (C164), softer than a search match.
    pub mark: u32,
    pub current: u32,
    pub rule: u32,
    pub header_background: u32,
    pub keyword: u32,
    pub string: u32,
    pub function: u32,
    pub ty: u32,
    pub constant: u32,
    pub tag: u32,
    pub added: u32,
    pub removed: u32,
    /// Note, Tip, Important, Warning, Caution.
    pub alerts: [u32; 5],
}

pub const LIGHT: Palette = Palette {
    background: 0xfdfdfc,
    ink: 0x1f2328,
    muted: 0x59636e,
    link: 0x0b5fcc,
    code_background: 0xeff1f3,
    selection: 0xb4d5fe,
    found: 0xfbe9a0,
    mark: 0xfdf3c8,
    current: 0xf5b14c,
    rule: 0xd1d9e0,
    header_background: 0xf6f8fa,
    keyword: 0xcf222e,
    string: 0x0a3069,
    function: 0x8250df,
    ty: 0x953800,
    constant: 0x0550ae,
    tag: 0x116329,
    added: 0x116329,
    removed: 0xcf222e,
    alerts: [0x0969da, 0x1a7f37, 0x8250df, 0x9a6700, 0xcf222e],
};

pub const DARK: Palette = Palette {
    background: 0x0d1117,
    ink: 0xe6edf3,
    muted: 0x9198a1,
    link: 0x4493f8,
    code_background: 0x151b23,
    selection: 0x264f78,
    found: 0x5a4a14,
    mark: 0x3d3518,
    current: 0x9a6b10,
    rule: 0x3d444d,
    header_background: 0x151b23,
    keyword: 0xff7b72,
    string: 0xa5d6ff,
    function: 0xd2a8ff,
    ty: 0xffa657,
    constant: 0x79c0ff,
    tag: 0x7ee787,
    added: 0xaff5b4,
    removed: 0xffa198,
    alerts: [0x4493f8, 0x3fb950, 0xab7df8, 0xd29922, 0xf85149],
};

impl Palette {
    /// The colour of a code token.
    pub fn token(&self, token: Token) -> u32 {
        match token {
            Token::Keyword => self.keyword,
            Token::Removed => self.removed,
            Token::String => self.string,
            Token::Comment => self.muted,
            Token::Function => self.function,
            Token::Type => self.ty,
            Token::Constant | Token::Property | Token::Heading | Token::Link => self.constant,
            Token::Tag => self.tag,
            Token::Added => self.added,
        }
    }

    pub fn alert(&self, kind: AlertKind) -> u32 {
        self.alerts[kind as usize]
    }
}

/// The palette of a mode: `auto` follows the system appearance (C45).
pub fn palette(mode: Mode, appearance: WindowAppearance) -> &'static Palette {
    match (mode, appearance) {
        (Mode::Light, _) => &LIGHT,
        (Mode::Dark, _) => &DARK,
        (Mode::Auto, WindowAppearance::Dark | WindowAppearance::VibrantDark) => &DARK,
        (Mode::Auto, WindowAppearance::Light | WindowAppearance::VibrantLight) => &LIGHT,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    /// Body and headings.
    Sans,
    /// Code.
    Mono,
}

/// The choice of fonts: a missing family falls back on the system font of
/// its category, and says so only once (C13).
pub struct FontPicker {
    available: HashSet<String>,
    system: Box<dyn Fn(Category) -> Option<String>>,
    /// The system's answer per category: it does not change from one
    /// reload to the next, and `fc-match` costs tens of ms.
    asked: HashMap<Category, Option<String>>,
    warned: HashSet<String>,
}

impl FontPicker {
    pub fn new(
        available: impl IntoIterator<Item = String>,
        system: impl Fn(Category) -> Option<String> + 'static,
    ) -> Self {
        FontPicker {
            available: available.into_iter().collect(),
            system: Box::new(system),
            asked: HashMap::new(),
            warned: HashSet::new(),
        }
    }

    /// The fonts gpui knows, checked by fontconfig, and fontconfig for the
    /// system font.
    pub fn from_system(gpui: impl IntoIterator<Item = String>) -> Self {
        FontPicker::new(real_fonts(gpui, fc_families().as_ref()), fontconfig)
    }

    pub fn has(&self, family: &str) -> bool {
        self.available.contains(family)
    }

    fn system(&mut self, category: Category) -> Option<String> {
        if !self.asked.contains_key(&category) {
            let answer = (self.system)(category);
            self.asked.insert(category, answer);
        }
        self.asked[&category].clone()
    }

    /// The family to use for `requested`, and the warning to write the
    /// first time it is missing.
    pub fn pick(&mut self, requested: &str, category: Category) -> (String, Option<String>) {
        if self.available.contains(requested) {
            return (requested.to_owned(), None);
        }
        let fallback = self.system(category).filter(|f| self.available.contains(f));
        let first = self.warned.insert(requested.to_owned());
        let kind = fc_pattern(category);
        match fallback {
            Some(f) => {
                let warning = first.then(|| {
                    maud_doc::tr!(
                        "police « {requested} » introuvable : « {f} » ({kind} du système) à la place",
                        "font \"{requested}\" not found: using \"{f}\" (system {kind}) instead"
                    )
                });
                (f, warning)
            }
            None => {
                let warning = first.then(|| {
                    maud_doc::tr!(
                        "police « {requested} » introuvable, et aucune police {kind} du système",
                        "font \"{requested}\" not found, and no system {kind} font"
                    )
                });
                (requested.to_owned(), warning)
            }
        }
    }
}

/// The fontconfig pattern of a category: never a proportional font
/// for code.
fn fc_pattern(category: Category) -> &'static str {
    match category {
        Category::Sans => "sans-serif",
        Category::Mono => "monospace",
    }
}

/// The installed families, according to fontconfig (`fc-list`, ~16 ms).
fn fc_families() -> Option<HashSet<String>> {
    let out = std::process::Command::new("fc-list").args([":", "family"]).output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    out.status.success().then(|| text.lines().flat_map(|l| l.split(',')).map(|f| f.trim().to_owned()).collect())
}

/// The system font of a category, according to fontconfig.
fn fontconfig(category: Category) -> Option<String> {
    let out =
        std::process::Command::new("fc-match").args(["-f", "%{family[0]}", fc_pattern(category)]).output().ok()?;
    let family = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (out.status.success() && !family.is_empty()).then_some(family)
}

/// The look the view applies.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub body: SharedString,
    pub body_size: f32,
    pub heading: SharedString,
    pub heading_weight: f32,
    pub code: SharedString,
    pub code_size: f32,
    /// The table of contents and the status bar, without zoom (C84).
    pub toc_size: f32,
    pub status_size: f32,
    pub ligatures: bool,
    /// In characters of the body font.
    pub max_width: f32,
    pub line_height: f32,
    pub line_numbers: bool,
    pub palette: &'static Palette,
}

impl Look {
    /// The look enlarged by `zoom`: body and code sizes (C71).
    pub fn zoomed(&self, zoom: f32) -> Look {
        Look { body_size: self.body_size * zoom, code_size: self.code_size * zoom, ..self.clone() }
    }

    /// Resolves `config`: checked fonts, non-finite or out-of-bounds values
    /// brought back (C12), theme palette. Also returns the warnings.
    pub fn new(config: &Config, fonts: &mut FontPicker, appearance: WindowAppearance) -> (Look, Vec<String>) {
        let f = &config.fonts;
        let defaults = Config::default();
        let d = &defaults.fonts;
        let mut warnings = Vec::new();
        let mut num = |key: &str, value: f32, default: f32, lo: f32, hi: f32| {
            let (v, warning) = bounded(key, value, default, lo, hi);
            warnings.extend(warning);
            v
        };
        let body_size = num("fonts.body.size", f.body.size, d.body.size, 8., 48.);
        let heading_weight = num("fonts.heading.weight", f.heading.weight, d.heading.weight, 100., 900.);
        let code_size = num("fonts.code.size", f.code.size, d.code.size, 8., 48.);
        let toc_size = num("fonts.toc.size", f.toc.size, d.toc.size, 8., 48.);
        let status_size = num("fonts.status.size", f.status.size, d.status.size, 8., 48.);
        let max_width = num("layout.max_width", config.layout.max_width, defaults.layout.max_width, 20., 400.);
        let line_height = num("layout.line_height", config.layout.line_height, defaults.layout.line_height, 1., 3.);
        let mut pick = |family: &str, category| {
            let (family, warning) = fonts.pick(family, category);
            warnings.extend(warning);
            SharedString::from(family)
        };
        let body = pick(&f.body.family, Category::Sans);
        let code = pick(&f.code.family, Category::Mono);
        // A heading without its font takes the body one: a missing optical
        // variant must not make the headings clash with the text (C13).
        let heading = if fonts.has(&f.heading.family) {
            SharedString::from(f.heading.family.clone())
        } else {
            if f.heading.family != HeadingFont::default().family {
                warnings.push(maud_doc::tr!(
                    "police « {} » introuvable : celle du corps pour les titres",
                    "font \"{}\" not found: using the body font for headings",
                    f.heading.family
                ));
            }
            body.clone()
        };
        let look = Look {
            body,
            body_size,
            heading,
            heading_weight,
            code,
            code_size,
            toc_size,
            status_size,
            ligatures: f.code.ligatures,
            max_width,
            line_height,
            line_numbers: config.code.line_numbers,
            palette: palette(config.theme.mode, appearance),
        };
        (look, warnings)
    }
}

/// `value` if it is finite and within `lo..=hi`; otherwise the default or the
/// bound, with a warning (C12). `nan` gets through `f32::clamp`: it must be filtered.
fn bounded(key: &str, value: f32, default: f32, lo: f32, hi: f32) -> (f32, Option<String>) {
    if !value.is_finite() {
        return (
            default,
            Some(maud_doc::tr!(
                "`{key}` = {value} n'est pas un nombre fini : {default} à la place",
                "`{key}` = {value} is not a finite number: using {default} instead"
            )),
        );
    }
    let v = value.clamp(lo, hi);
    let warning = (v != value).then(|| {
        maud_doc::tr!(
            "`{key}` = {value} hors de {lo}..{hi} : {v} à la place",
            "`{key}` = {value} outside {lo}..{hi}: using {v} instead"
        )
    });
    (v, warning)
}
