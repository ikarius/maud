//! Surveiller un fichier (C47) : la configuration comme le document.
//!
//! On surveille son **dossier** : un éditeur écrit souvent un fichier voisin
//! puis le renomme par-dessus, ce qui remplace le fichier surveillé et ferait
//! perdre une surveillance posée sur lui.

use std::path::{Path, PathBuf};

use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};

/// La surveillance : tant qu'elle vit, chaque changement du fichier envoie
/// `()` sur le récepteur rendu par [`watch`].
pub struct Watch {
    _watcher: RecommendedWatcher,
}

/// Les chemins à surveiller pour `path` : lui-même, et la cible s'il est un
/// lien symbolique (C47) — on écrit dans la cible, pas dans le lien.
fn targets(path: &Path) -> Vec<PathBuf> {
    let mut t = vec![path.to_path_buf()];
    if let Ok(real) = std::fs::canonicalize(path)
        && real != path
    {
        t.push(real);
    }
    t
}

pub fn watch(path: &Path) -> notify::Result<(Watch, UnboundedReceiver<()>)> {
    let targets = targets(path);
    let (tx, changes) = unbounded();
    let wanted = targets.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        // Une lecture (la nôtre, à chaque relecture) n'est pas un changement.
        let ours = event.paths.iter().any(|p| wanted.contains(p));
        if ours && !matches!(event.kind, EventKind::Access(_)) {
            let _ = tx.unbounded_send(());
        }
    })?;
    let mut dirs: Vec<&Path> = Vec::new();
    for t in &targets {
        let dir = t.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        if !dirs.contains(&dir) {
            watcher.watch(dir, RecursiveMode::NonRecursive)?;
            dirs.push(dir);
        }
    }
    Ok((Watch { _watcher: watcher }, changes))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("maud-watch-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    type Rx = UnboundedReceiver<()>;

    /// Un signal arrive-t-il en moins d'une seconde ?
    fn signaled(w: &mut Rx) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(1) {
            if w.try_recv().is_ok() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    fn drain(w: &mut Rx) {
        std::thread::sleep(Duration::from_millis(100));
        while w.try_recv().is_ok() {}
    }

    // C47 — écriture directe, puis remplacement par renommage, sont signalés.
    #[test]
    fn c47_write_and_rename_over_are_signaled() {
        let d = dir("ecrit");
        let file = d.join("config.toml");
        std::fs::write(&file, "a").unwrap();
        let (_guard, mut w) = watch(&file).unwrap();
        std::fs::write(&file, "b").unwrap();
        assert!(signaled(&mut w), "écriture directe");
        drain(&mut w);
        let tmp = d.join(".config.toml.swp");
        std::fs::write(&tmp, "c").unwrap();
        drain(&mut w);
        std::fs::rename(&tmp, &file).unwrap();
        assert!(signaled(&mut w), "remplacement par renommage");
        drain(&mut w);
        std::fs::write(&file, "d").unwrap();
        assert!(signaled(&mut w), "écriture après le remplacement");
        std::fs::remove_dir_all(&d).ok();
    }

    // C14 — un chemin relatif sans dossier (`maud doc.md` lancé du
    // terminal) se surveille dans le dossier courant.
    #[test]
    fn c14_relative_path_is_watched() {
        struct Gone(PathBuf);
        impl Drop for Gone {
            fn drop(&mut self) {
                std::fs::remove_file(&self.0).ok();
            }
        }
        let name = PathBuf::from(format!("maud-c14-relatif-{}.md", std::process::id()));
        std::fs::write(&name, "a").unwrap();
        let _gone = Gone(name.clone());
        let (_guard, mut w) = watch(&name).expect("chemin relatif non surveillé");
        drain(&mut w);
        std::fs::write(&name, "b").unwrap();
        assert!(signaled(&mut w), "écriture d'un fichier désigné par un chemin relatif");
    }

    // C47 — un autre fichier du dossier n'est pas signalé ; témoin : le nôtre l'est.
    #[test]
    fn c47_neighbour_file_is_not_signaled() {
        let d = dir("voisin");
        let file = d.join("config.toml");
        let (_guard, mut w) = watch(&file).unwrap();
        std::fs::write(d.join("autre.toml"), "x").unwrap();
        assert!(!signaled(&mut w), "voisin signalé");
        std::fs::write(&file, "y").unwrap();
        assert!(signaled(&mut w), "témoin : notre fichier");
        std::fs::remove_dir_all(&d).ok();
    }

    // C47 — une lecture du fichier n'est pas un changement ; témoin : une écriture l'est.
    #[test]
    fn c47_reading_is_not_signaled() {
        let d = dir("lecture");
        let file = d.join("config.toml");
        std::fs::write(&file, "a").unwrap();
        let (_guard, mut w) = watch(&file).unwrap();
        drain(&mut w);
        std::fs::read_to_string(&file).unwrap();
        assert!(!signaled(&mut w), "lecture signalée : chaque relecture se relancerait");
        std::fs::write(&file, "b").unwrap();
        assert!(signaled(&mut w), "témoin : écriture");
        std::fs::remove_dir_all(&d).ok();
    }

    // C47 — un lien symbolique : modifier sa cible est signalé.
    #[test]
    fn c47_symlink_target_change_is_signaled() {
        let d = dir("lien");
        std::fs::create_dir_all(d.join("dotfiles")).unwrap();
        std::fs::create_dir_all(d.join("config")).unwrap();
        let target = d.join("dotfiles").join("maud.toml");
        std::fs::write(&target, "a").unwrap();
        let link = d.join("config").join("config.toml");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let (_guard, mut w) = watch(&link).unwrap();
        drain(&mut w);
        std::fs::write(&target, "b").unwrap();
        assert!(signaled(&mut w), "cible du lien modifiée sans signal");
        std::fs::remove_dir_all(&d).ok();
    }
}
