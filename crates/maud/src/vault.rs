//! Obsidian vaults (note 0009): which documents are read in Obsidian's
//! Markdown, and the files a `[[name]]` designates.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use maud_doc::{Document, Flavor, WIKI};

use crate::config::{Config, FlavorChoice};

/// What the configuration says about vaults (C154).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    pub choice: FlavorChoice,
    pub vaults: Vec<PathBuf>,
}

impl Settings {
    pub fn of(config: &Config) -> Self {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        Settings { choice: config.obsidian.flavor, vaults: config.obsidian.roots(home.as_deref()) }
    }
}

static SETTINGS: RwLock<Option<Settings>> = RwLock::new(None);

thread_local! {
    static LOCAL: RefCell<Option<Settings>> = const { RefCell::new(None) };
}

/// Follows `config`; in tests, for the test's thread only, as the language
/// (C119).
pub fn set(config: &Config) {
    let settings = Settings::of(config);
    #[cfg(not(test))]
    {
        *SETTINGS.write().unwrap() = Some(settings);
    }
    #[cfg(test)]
    LOCAL.with(|l| *l.borrow_mut() = Some(settings));
}

pub fn settings() -> Settings {
    LOCAL.with(|l| l.borrow().clone()).or_else(|| SETTINGS.read().unwrap().clone()).unwrap_or_default()
}

/// The flavor of the document at `path`, and its vault: a configured vault
/// that contains it, otherwise the nearest folder above it holding
/// `.obsidian/`; the configuration may force the flavor (C154).
pub fn flavor_of(path: &Path, settings: &Settings) -> (Flavor, Option<PathBuf>) {
    // Compared as they really are: `/home` may be a link to `/var/home`.
    let real =
        |p: &Path| std::fs::canonicalize(p).or_else(|_| std::path::absolute(p)).unwrap_or_else(|_| p.to_path_buf());
    let dir = real(path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")));
    let dir = dir.as_path();
    let vaults: Vec<PathBuf> = settings.vaults.iter().map(|v| real(v)).collect();
    let configured = vaults.iter().filter(|v| dir.starts_with(v)).max_by_key(|v| v.components().count());
    let root =
        configured.cloned().or_else(|| dir.ancestors().find(|a| a.join(".obsidian").is_dir()).map(Path::to_path_buf));
    match (settings.choice, root) {
        (FlavorChoice::Github, _) => (Flavor::Gfm, None),
        (FlavorChoice::Obsidian, root) => (Flavor::Obsidian, Some(root.unwrap_or_else(|| dir.to_path_buf()))),
        (FlavorChoice::Auto, Some(root)) => (Flavor::Obsidian, Some(root)),
        (FlavorChoice::Auto, None) => (Flavor::Gfm, None),
    }
}

/// The vault of the document at `path`, under the current settings.
pub fn root_of(path: &Path) -> Option<PathBuf> {
    flavor_of(path, &settings()).1
}

/// The document `source`, read from `path`, in its flavor; its `![[images]]`
/// found in the vault (C154, C159).
pub fn parse_at(path: &Path, source: &str) -> Document {
    let (flavor, root) = flavor_of(path, &settings());
    let mut doc = maud_doc::parse_with(source, flavor);
    if let Some(root) = root {
        maud_doc::image_sources(&mut doc.blocks, &mut |src| {
            if let Some(name) = src.strip_prefix(WIKI) {
                // A path, which `resolve` decodes: its `%` kept as such.
                let path = find(&root, name).map_or_else(|| name.to_owned(), |found| found.display().to_string());
                *src = path.replace('%', "%25");
            }
        });
    }
    doc
}

/// The files of each vault already walked, relative to its root (C156).
static INDEX: Mutex<Option<HashMap<PathBuf, Arc<Vec<PathBuf>>>>> = Mutex::new(None);

/// The file `target` designates in the vault `root`, as Obsidian finds it:
/// the file whose path ends with it, `.md` optional, case ignored; several,
/// the shortest path, then the first in alphabetical order. The vault is
/// walked the first time; a name not found, or found where the file no longer
/// is, walks it again, once. The walk holds no lock (C156).
pub fn find(root: &Path, target: &str) -> Option<PathBuf> {
    let target = target.trim().trim_start_matches('/').to_lowercase();
    if target.is_empty() {
        return None;
    }
    let cached = INDEX.lock().unwrap().get_or_insert_with(HashMap::new).get(root).cloned();
    let walked = cached.is_none();
    let files = cached.unwrap_or_else(|| store(root, walk(root)));
    best(root, &files, &target).or_else(|| if walked { None } else { best(root, &store(root, walk(root)), &target) })
}

fn store(root: &Path, files: Vec<PathBuf>) -> Arc<Vec<PathBuf>> {
    let files = Arc::new(files);
    INDEX.lock().unwrap().get_or_insert_with(HashMap::new).insert(root.to_path_buf(), files.clone());
    files
}

/// The best of `files` for `target`, among those still there.
fn best(root: &Path, files: &[PathBuf], target: &str) -> Option<PathBuf> {
    files
        .iter()
        .filter(|rel| designates(rel, target) && root.join(rel).is_file())
        .min_by_key(|rel| (rel.components().count(), rel.to_string_lossy().to_lowercase()))
        .map(|rel| root.join(rel))
}

/// `rel`, relative to the vault, is what `target` (lowercase) names.
fn designates(rel: &Path, target: &str) -> bool {
    let path = rel.to_string_lossy().to_lowercase();
    let note = crate::view::is_markdown(rel).then(|| path.rsplit_once('.').map_or(path.as_str(), |(p, _)| p));
    [Some(path.as_str()), note].into_iter().flatten().any(|p| p == target || p.ends_with(&format!("/{target}")))
}

/// The files under `root`, relative to it; hidden files and folders
/// (`.obsidian`, `.git`, `.trash`) left out, links not followed.
fn walk(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut dirs = vec![PathBuf::new()];
    while let Some(rel) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(root.join(&rel)) else { continue };
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let Ok(kind) = entry.file_type() else { continue };
            let path = rel.join(entry.file_name());
            if kind.is_dir() {
                dirs.push(path);
            } else if kind.is_file() {
                out.push(path);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
