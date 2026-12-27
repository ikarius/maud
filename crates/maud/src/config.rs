//! The configuration: `config.toml`, read at startup and reloaded live.
//!
//! Nothing it contains prevents opening a document: a missing key keeps its
//! default (C11), an invalid file returns the defaults and tells where the
//! error is, an unknown key is reported without losing the others (C12).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use maud_doc::lang::Lang;
use serde::Deserialize;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct Config {
    /// `fr` or `en`; when absent, that of the environment (C115).
    pub language: Option<String>,
    pub fonts: Fonts,
    pub layout: Layout,
    pub code: Code,
    pub theme: Theme,
    pub reading: Reading,
    pub obsidian: Obsidian,
}

/// Obsidian vaults (C154): where a document is read in Obsidian's Markdown.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct Obsidian {
    pub flavor: FlavorChoice,
    /// Vaults without a `.obsidian/` folder, or found that way anyway; `~`
    /// stands for the home folder.
    pub vaults: Vec<String>,
}

/// `auto`: Obsidian's Markdown in a vault, GitHub's elsewhere; the others force it.
#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FlavorChoice {
    #[default]
    Auto,
    Github,
    Obsidian,
}

impl Obsidian {
    /// The configured vaults, `~` expanded with `home` (C154).
    pub fn roots(&self, home: Option<&Path>) -> Vec<PathBuf> {
        self.vaults.iter().map(|v| expand(v, home)).collect()
    }
}

/// `~` and `~/…` from `home`; any other path as it is.
fn expand(path: &str, home: Option<&Path>) -> PathBuf {
    match (path.strip_prefix('~'), home) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => home.join(rest.trim_start_matches('/')),
        _ => PathBuf::from(path),
    }
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct Fonts {
    pub body: BodyFont,
    pub heading: HeadingFont,
    pub code: CodeFont,
    pub toc: TocFont,
    pub status: StatusFont,
}

/// The table of contents, in px, without zoom (C84).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct TocFont {
    pub size: f32,
}

impl Default for TocFont {
    fn default() -> Self {
        TocFont { size: 14. }
    }
}

/// The status bar, in px, without zoom (C84).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct StatusFont {
    pub size: f32,
}

impl Default for StatusFont {
    fn default() -> Self {
        StatusFont { size: 13. }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct BodyFont {
    pub family: String,
    pub size: f32,
}

impl Default for BodyFont {
    fn default() -> Self {
        BodyFont { family: "Inter".into(), size: 16. }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct HeadingFont {
    pub family: String,
    pub weight: f32,
}

impl Default for HeadingFont {
    fn default() -> Self {
        HeadingFont { family: "Inter Display".into(), weight: 650. }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct CodeFont {
    pub family: String,
    pub size: f32,
    pub ligatures: bool,
}

impl Default for CodeFont {
    fn default() -> Self {
        CodeFont { family: "JetBrains Mono".into(), size: 14., ligatures: true }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct Layout {
    /// In characters of the body font (C48).
    pub max_width: f32,
    pub line_height: f32,
    /// The front matter on opening: as a table, or hidden (C80).
    pub front_matter: FrontMatter,
    /// The status bar on opening (C83).
    pub status_bar: bool,
    /// On reload, the view follows the changed area out of view (C110).
    pub follow_edits: bool,
    /// On reload, the changed blocks are briefly highlighted (C129).
    pub flash_edits: bool,
}

impl Default for Layout {
    fn default() -> Self {
        Layout {
            max_width: 72.,
            line_height: 1.6,
            front_matter: FrontMatter::Table,
            status_bar: false,
            follow_edits: true,
            flash_edits: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FrontMatter {
    #[default]
    Table,
    Hidden,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct Code {
    pub line_numbers: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub mode: Mode,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Auto,
    Light,
    Dark,
}

/// The reading mode, for low vision: what it changes over the rest (C168).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct Reading {
    /// In the mode on opening; Ctrl+L toggles (C166, C171).
    pub enabled: bool,
    /// Absent: that of the mode, or the ordinary one if it is larger (C168).
    pub body_size: Option<f32>,
    pub line_height: f32,
    /// In characters of its body font.
    pub max_width: f32,
}

impl Default for Reading {
    fn default() -> Self {
        Reading { enabled: false, body_size: None, line_height: 1.8, max_width: 60. }
    }
}

/// A configuration read, and what it ignored (unknown keys).
pub type Loaded = Result<(Config, Vec<String>), String>;

/// `$XDG_CONFIG_HOME/maud/config.toml`, failing that `$HOME/.config/maud/config.toml`.
pub fn path(xdg_config_home: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let base = match xdg_config_home.filter(|x| !x.is_empty()) {
        Some(x) => PathBuf::from(x),
        None => PathBuf::from(home.filter(|h| !h.is_empty())?).join(".config"),
    };
    Some(base.join("maud").join("config.toml"))
}

/// The configuration path of this session.
pub fn user_path() -> Option<PathBuf> {
    path(std::env::var_os("XDG_CONFIG_HOME"), std::env::var_os("HOME"))
}

/// Reads `path`; when absent, the defaults without a message.
pub fn load(path: &Path) -> Loaded {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(path, &text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((Config::default(), Vec::new())),
        Err(e) => Err(maud_doc::tr!("{} : {e}", "{}: {e}", path.display())),
    }
}

/// `text`, read as the content of `path` (which only serves the messages).
pub fn parse(path: &Path, text: &str) -> Loaded {
    let located = |e: toml::de::Error| match e.span() {
        Some(span) => {
            let (line, column) = line_column(text, span.start);
            maud_doc::tr!("{}:{line}:{column} : {}", "{}:{line}:{column}: {}", path.display(), e.message())
        }
        None => maud_doc::tr!("{} : {}", "{}: {}", path.display(), e.message()),
    };
    let de = toml::Deserializer::parse(text).map_err(located)?;
    let mut keys = Vec::new();
    let config: Config = serde_ignored::deserialize(de, |key| keys.push(key.to_string())).map_err(located)?;
    // The messages speak the language this configuration is about to set.
    let lang = config.resolve(env_lang());
    let mut ignored: Vec<String> = keys
        .iter()
        .map(|key| match lang {
            Lang::Fr => format!("{} : clé inconnue `{key}`, ignorée", path.display()),
            Lang::En => format!("{}: unknown key `{key}`, ignored", path.display()),
        })
        .collect();
    if let Some(name) = config.language.as_deref().filter(|n| Lang::parse(n).is_none()) {
        ignored.push(match lang {
            Lang::Fr => {
                format!("{} : langue inconnue « {name} » (fr ou en), celle de la session à la place", path.display())
            }
            Lang::En => format!(
                "{}: unknown language \"{name}\" (fr or en), using the session's language instead",
                path.display()
            ),
        });
    }
    // A configured vault that is not there: said, and ignored (C154).
    let home = std::env::var_os("HOME").map(PathBuf::from);
    for root in config.obsidian.roots(home.as_deref()).iter().filter(|r| !r.is_dir()) {
        ignored.push(match lang {
            Lang::Fr => format!("{} : coffre Obsidian {} introuvable, ignoré", path.display(), root.display()),
            Lang::En => format!("{}: Obsidian vault {} not found, ignored", path.display(), root.display()),
        });
    }
    Ok((config, ignored))
}

impl Config {
    /// The language the configuration asks for, if it is known (C115).
    pub fn lang(&self) -> Option<Lang> {
        self.language.as_deref().and_then(Lang::parse)
    }

    /// The language to set: the requested one if it is known, otherwise `env`,
    /// that of the session (C115).
    pub fn resolve(&self, env: Lang) -> Lang {
        self.lang().unwrap_or(env)
    }
}

/// The language of the session; in tests, French, without looking at the
/// machine (C119).
pub fn env_lang() -> Lang {
    #[cfg(test)]
    return Lang::Fr;
    #[cfg(not(test))]
    Lang::of_env()
}

/// Line and column (from 1, in characters) of byte `at`.
fn line_column(text: &str, at: usize) -> (usize, usize) {
    let before = &text[..at.min(text.len())];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    (line, column)
}
