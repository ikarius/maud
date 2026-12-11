//! La configuration : `config.toml`, lu au démarrage et relu à chaud.
//!
//! Rien de ce qu'il contient n'empêche d'ouvrir un document : une clé absente
//! garde son défaut (C11), un fichier invalide rend les défauts et dit où est
//! l'erreur, une clé inconnue est signalée sans perdre les autres (C12).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use maud_doc::lang::Lang;
use serde::Deserialize;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct Config {
    /// `fr` ou `en` ; absente, celle de l'environnement (C115).
    pub language: Option<String>,
    pub fonts: Fonts,
    pub layout: Layout,
    pub code: Code,
    pub theme: Theme,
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

/// La table des matières, en px, sans zoom (C84).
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

/// La barre de statut, en px, sans zoom (C84).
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
    /// En caractères de la police du corps (C48).
    pub max_width: f32,
    pub line_height: f32,
    /// Le front matter à l'ouverture : en tableau, ou caché (C80).
    pub front_matter: FrontMatter,
    /// La barre de statut à l'ouverture (C83).
    pub status_bar: bool,
    /// Au rechargement, la vue suit la zone modifiée hors de vue (C110).
    pub follow_edits: bool,
}

impl Default for Layout {
    fn default() -> Self {
        Layout {
            max_width: 72.,
            line_height: 1.6,
            front_matter: FrontMatter::Table,
            status_bar: false,
            follow_edits: true,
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

/// Une configuration lue, et ce qu'elle a ignoré (clés inconnues).
pub type Loaded = Result<(Config, Vec<String>), String>;

/// `$XDG_CONFIG_HOME/maud/config.toml`, à défaut `$HOME/.config/maud/config.toml`.
pub fn path(xdg_config_home: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let base = match xdg_config_home.filter(|x| !x.is_empty()) {
        Some(x) => PathBuf::from(x),
        None => PathBuf::from(home.filter(|h| !h.is_empty())?).join(".config"),
    };
    Some(base.join("maud").join("config.toml"))
}

/// Le chemin de la configuration de cette session.
pub fn user_path() -> Option<PathBuf> {
    path(std::env::var_os("XDG_CONFIG_HOME"), std::env::var_os("HOME"))
}

/// Lit `path` ; absent, les défauts sans message.
pub fn load(path: &Path) -> Loaded {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(path, &text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((Config::default(), Vec::new())),
        Err(e) => Err(maud_doc::tr!("{} : {e}", "{}: {e}", path.display())),
    }
}

/// `text`, lu comme le contenu de `path` (qui ne sert qu'aux messages).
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
    // Les messages parlent la langue que cette configuration va poser.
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
    Ok((config, ignored))
}

impl Config {
    /// La langue que la configuration demande, si elle est connue (C115).
    pub fn lang(&self) -> Option<Lang> {
        self.language.as_deref().and_then(Lang::parse)
    }

    /// La langue à poser : celle demandée si elle est connue, sinon `env`,
    /// celle de la session (C115).
    pub fn resolve(&self, env: Lang) -> Lang {
        self.lang().unwrap_or(env)
    }
}

/// La langue de la session ; en test, le français, sans regarder le poste
/// (C119).
pub fn env_lang() -> Lang {
    #[cfg(test)]
    return Lang::Fr;
    #[cfg(not(test))]
    Lang::of_env()
}

/// Ligne et colonne (à partir de 1, en caractères) de l'octet `at`.
fn line_column(text: &str, at: usize) -> (usize, usize) {
    let before = &text[..at.min(text.len())];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    (line, column)
}
