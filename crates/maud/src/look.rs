//! The resolved look: the configuration, its checked fonts (C13) and the
//! theme palette (C45).

use std::collections::{HashMap, HashSet};

use gpui::{SharedString, WindowAppearance};
use maud_doc::AlertKind;
use maud_doc::fonts;
use maud_doc::syntax::Token;

use crate::config::{Config, HeadingFont, Mode, Reading};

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
/// fontconfig does not know (`installed`); without fontconfig, minus all of
/// them. The embedded fonts count as phantoms: they have no italics, so that
/// outside the reading mode only an installed family serves (C175).
pub fn real_fonts(gpui: impl IntoIterator<Item = String>, installed: Option<&HashSet<String>>) -> Vec<String> {
    gpui.into_iter()
        .filter(|n| {
            let phantom = GPUI_PHANTOMS.contains(&n.as_str()) || [fonts::TEXT, fonts::CODE].contains(&n.as_str());
            !phantom || installed.is_some_and(|i| i.contains(n))
        })
        .collect()
}

#[cfg(test)]
mod tests;

/// The colours of a theme, as `0xRRGGBB` (GitHub palettes).
#[derive(Debug, PartialEq)]
pub struct Palette {
    /// A light text on a dark background.
    pub dark: bool,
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
    dark: false,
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
    dark: true,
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

/// The palettes of the reading mode (C170): every text at 7:1 or more
/// (WCAG AAA) on the page and on the code background; the light one on cream.
pub const READING_LIGHT: Palette = Palette {
    dark: false,
    background: 0xfbf5e6,
    ink: 0x1a1a1a,
    muted: 0x46413a,
    link: 0x003f8f,
    code_background: 0xf1e9d6,
    selection: 0xb4d5fe,
    found: 0xfbe08a,
    mark: 0xf7eaa8,
    current: 0xf5b14c,
    rule: 0x8c8473,
    header_background: 0xf1e9d6,
    keyword: 0x8a0f1f,
    string: 0x0a3069,
    function: 0x55259a,
    ty: 0x6b2c00,
    constant: 0x003e80,
    tag: 0x0b4a1c,
    added: 0x0b4a1c,
    removed: 0x8a0f1f,
    alerts: [0x003f8f, 0x0b4a1c, 0x55259a, 0x5c3d00, 0x8a0f1f],
};

pub const READING_DARK: Palette = Palette {
    dark: true,
    background: 0x101010,
    ink: 0xf5f0e6,
    muted: 0xc9c3b6,
    link: 0x9ecbff,
    code_background: 0x1c1c1c,
    selection: 0x264f78,
    found: 0x5a4a14,
    mark: 0x3d3518,
    current: 0x664607,
    rule: 0x7d7d7d,
    header_background: 0x1c1c1c,
    keyword: 0xffb3ad,
    string: 0xb8dcff,
    function: 0xdcc2ff,
    ty: 0xffc48a,
    constant: 0x9fd0ff,
    tag: 0x9be8a3,
    added: 0xb8f5bd,
    removed: 0xffb3ad,
    alerts: [0x9ecbff, 0x9be8a3, 0xdcc2ff, 0xf0c060, 0xffb3ad],
};

/// The slices of a pie chart in the reading mode, light then dark: the ink is
/// written on them, at 7:1 or more (C170).
pub const READING_SLICES: [[u32; 8]; 2] = [
    [0x9cc4f0, 0x9ed3a8, 0xcdb0ec, 0xf0c878, 0xf2a9a4, 0xd9b08c, 0x8fd0d0, 0xc8c8c8],
    [0x1f4f85, 0x1a5430, 0x5a3a8a, 0x664607, 0x862a2a, 0x6e3a14, 0x0f565a, 0x4a4a4a],
];

/// The palette of a theme, in the reading mode or not.
pub fn themed(dark: bool, reading: bool) -> &'static Palette {
    match (reading, dark) {
        (false, false) => &LIGHT,
        (false, true) => &DARK,
        (true, false) => &READING_LIGHT,
        (true, true) => &READING_DARK,
    }
}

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
    /// The look of the reading mode: emphasis in bold instead of italics
    /// (C169), highlighted text in ink (C170).
    pub reading: bool,
    pub palette: &'static Palette,
}

/// The body of the reading mode, in px (C168).
const READING_SIZE: f32 = 20.;

/// Gives gpui the fonts of the reading mode, whatever the system has (C167).
pub fn embed_fonts(text: &gpui::TextSystem) -> Result<(), String> {
    text.add_fonts(fonts::FILES.iter().map(|f| std::borrow::Cow::Borrowed(*f)).collect()).map_err(|e| e.to_string())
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
            let (v, warning) = bounded(key, value, default, value.clamp(lo, hi), lo, hi);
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
            reading: false,
            palette: palette(config.theme.mode, appearance),
        };
        (look, warnings)
    }

    /// The look of the reading mode over `self`, the ordinary one: the
    /// embedded fonts (C167), the sizes and the column of `[reading]` (C168),
    /// no italics (C169), a palette of its own (C170). Also returns the
    /// warnings: a value out of bounds takes that of the mode (C171).
    pub fn reading(&self, config: &Config) -> (Look, Vec<String>) {
        let (r, d) = (&config.reading, Reading::default());
        let mut warnings = Vec::new();
        let mut num = |key: &str, value: f32, default: f32, lo: f32, hi: f32| {
            let (v, warning) = bounded(key, value, default, default, lo, hi);
            warnings.extend(warning);
            v
        };
        // The mode never shrinks a text, unless told to (C168).
        let largest = self.body_size.max(READING_SIZE);
        let body_size = num("reading.body_size", r.body_size.unwrap_or(largest), largest, 8., 48.);
        // The proportion of the ordinary defaults, 14 for 16.
        let code_size = body_size * 0.875;
        let code_size = if r.body_size.is_some() { code_size } else { code_size.max(self.code_size) };
        let line_height = num("reading.line_height", r.line_height, d.line_height, 1., 3.);
        let max_width = num("reading.max_width", r.max_width, d.max_width, 20., 400.);
        let look = Look {
            body: fonts::TEXT.into(),
            body_size,
            heading: fonts::TEXT.into(),
            heading_weight: 700.,
            code: fonts::CODE.into(),
            code_size,
            max_width,
            line_height,
            reading: true,
            palette: themed(self.palette.dark, true),
            ..self.clone()
        };
        (look, warnings)
    }
}

/// `value` if it is finite and within `lo..=hi`; otherwise the default, or
/// `outside` when out of bounds, with a warning (C12, C171).
fn bounded(key: &str, value: f32, default: f32, outside: f32, lo: f32, hi: f32) -> (f32, Option<String>) {
    if !value.is_finite() {
        return (
            default,
            Some(maud_doc::tr!(
                "`{key}` = {value} n'est pas un nombre fini : {default} à la place",
                "`{key}` = {value} is not a finite number: using {default} instead"
            )),
        );
    }
    if (lo..=hi).contains(&value) {
        return (value, None);
    }
    let warning = maud_doc::tr!(
        "`{key}` = {value} hors de {lo}..{hi} : {outside} à la place",
        "`{key}` = {value} outside {lo}..{hi}: using {outside} instead"
    );
    (outside, Some(warning))
}
