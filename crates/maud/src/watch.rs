//! Watching a file (C47): the configuration as well as the document.
//!
//! Its **folder** is watched: an editor often writes a neighbouring file
//! then renames it over the original, which replaces the watched file and
//! would lose a watch set on it.

use std::path::{Path, PathBuf};

use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};

/// The watch: as long as it lives, each change of the file sends `()` on
/// the receiver returned by [`watch`].
pub struct Watch {
    _watcher: RecommendedWatcher,
}

/// The paths to watch for `path`: itself, and the target if it is a
/// symbolic link (C47) — writes go to the target, not to the link.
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
        // A read (ours, at each reload) is not a change.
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

    /// Does a signal arrive in less than a second?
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

    // C47 — a direct write, then a replacement by renaming, are signaled.
    #[test]
    fn c47_write_and_rename_over_are_signaled() {
        let d = dir("ecrit");
        let file = d.join("config.toml");
        std::fs::write(&file, "a").unwrap();
        let (_guard, mut w) = watch(&file).unwrap();
        std::fs::write(&file, "b").unwrap();
        assert!(signaled(&mut w), "direct write");
        drain(&mut w);
        let tmp = d.join(".config.toml.swp");
        std::fs::write(&tmp, "c").unwrap();
        drain(&mut w);
        std::fs::rename(&tmp, &file).unwrap();
        assert!(signaled(&mut w), "replacement by renaming");
        drain(&mut w);
        std::fs::write(&file, "d").unwrap();
        assert!(signaled(&mut w), "write after the replacement");
        std::fs::remove_dir_all(&d).ok();
    }

    // C14 — a relative path without a folder (`maud doc.md` launched from
    // the terminal) is watched in the current folder.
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
        let (_guard, mut w) = watch(&name).expect("relative path not watched");
        drain(&mut w);
        std::fs::write(&name, "b").unwrap();
        assert!(signaled(&mut w), "write to a file named by a relative path");
    }

    // C47 — another file of the folder is not signaled; control: ours is.
    #[test]
    fn c47_neighbour_file_is_not_signaled() {
        let d = dir("voisin");
        let file = d.join("config.toml");
        let (_guard, mut w) = watch(&file).unwrap();
        std::fs::write(d.join("autre.toml"), "x").unwrap();
        assert!(!signaled(&mut w), "neighbour signaled");
        std::fs::write(&file, "y").unwrap();
        assert!(signaled(&mut w), "control: our file");
        std::fs::remove_dir_all(&d).ok();
    }

    // C47 — a read of the file is not a change; control: a write is.
    #[test]
    fn c47_reading_is_not_signaled() {
        let d = dir("lecture");
        let file = d.join("config.toml");
        std::fs::write(&file, "a").unwrap();
        let (_guard, mut w) = watch(&file).unwrap();
        drain(&mut w);
        std::fs::read_to_string(&file).unwrap();
        assert!(!signaled(&mut w), "read signaled: each reload would trigger another");
        std::fs::write(&file, "b").unwrap();
        assert!(signaled(&mut w), "control: write");
        std::fs::remove_dir_all(&d).ok();
    }

    // C47 — a symbolic link: changing its target is signaled.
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
        assert!(signaled(&mut w), "link target changed without a signal");
        std::fs::remove_dir_all(&d).ok();
    }
}
