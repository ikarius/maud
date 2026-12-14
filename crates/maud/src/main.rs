//! `maud <file.md>…`: opens the first document in a window, the others waiting
//! ahead in its history (C146); `maud` alone, the welcome page (C108); `maud --demo <scenario> <file.md>`, a demo that
//! plays by itself, to be filmed (C111); `maud --version`, the version (C128).

mod config;
mod demo;
mod hit;
mod look;
mod pictures;
mod scroll;
mod vault;
mod view;
mod watch;

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    // The version, before anything else: no window, no configuration (C128).
    if std::env::args_os().nth(1).is_some_and(|a| a == "--version") {
        println!("maud {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let config = user_config();
    let mut args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    // The demo: its scenario, read and checked before any window (C111).
    let demo = if args.first().is_some_and(|a| a.as_os_str() == "--demo") {
        let Some(scenario) = args.get(1).cloned() else {
            eprintln!(
                "{}",
                maud_doc::lang::tr(
                    "usage : maud --demo <scénario> <fichier.md>",
                    "usage: maud --demo <scenario> <file.md>"
                )
            );
            return ExitCode::from(2);
        };
        args.drain(..2);
        match std::fs::read_to_string(&scenario)
            .map_err(|e| maud_doc::tr!("{} : {e}", "{}: {e}", scenario.display()))
            .and_then(|s| demo::parse(&s))
        {
            Ok(steps) => Some(steps),
            Err(e) => {
                eprintln!("{}", maud_doc::tr!("maud : {e}", "maud: {e}"));
                return ExitCode::from(2);
            }
        }
    } else {
        None
    };
    if args.is_empty() {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        view::open("Maud".into(), || maud_doc::parse(""), None, home, config.0, config.1, demo, Vec::new());
        return ExitCode::SUCCESS;
    }
    let (files, unreadable) = readable(args);
    unreadable.iter().for_each(|e| eprintln!("{e}"));
    // Read before any window: the first file whose text reads; none, and
    // nothing opens.
    let (first, ahead, unread) = first_text(files);
    unread.iter().for_each(|e| eprintln!("{e}"));
    let Some((path, source)) = first else {
        return ExitCode::from(2);
    };
    let title = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
    let dir = path.parent().map(std::path::Path::to_path_buf).unwrap_or_default();
    // Parsing (highlighting included) runs while the window initializes.
    let parsing = {
        let path = path.clone();
        std::thread::spawn(move || vault::parse_at(&path, &source))
    };
    view::open(
        title,
        move || parsing.join().expect("document parsing"),
        Some(path),
        dir,
        config.0,
        config.1,
        demo,
        ahead,
    );
    ExitCode::SUCCESS
}

/// The files of the command line that can be opened, in their order, and a
/// message for each of the others: they are left out, the rest opens (C150).
fn readable(args: Vec<PathBuf>) -> (Vec<PathBuf>, Vec<String>) {
    let mut files = Vec::new();
    let mut unreadable = Vec::new();
    for path in args {
        let opened = std::fs::File::open(&path).and_then(|f| f.metadata());
        match opened {
            Ok(meta) if meta.is_file() => files.push(path),
            Ok(_) => {
                unreadable.push(maud_doc::tr!("maud : {} : pas un fichier", "maud: {}: not a file", path.display()))
            }
            Err(err) => unreadable.push(maud_doc::tr!("maud : {} : {err}", "maud: {}: {err}", path.display())),
        }
    }
    (files, unreadable)
}

/// The first of `files` whose text reads, the files after it, and a message
/// for each one before it that did not read (not UTF-8 text, for one) (C150).
fn first_text(files: Vec<PathBuf>) -> (Option<(PathBuf, String)>, Vec<PathBuf>, Vec<String>) {
    let mut unread = Vec::new();
    let mut files = files.into_iter();
    while let Some(path) = files.next() {
        match std::fs::read_to_string(&path) {
            Ok(source) => return (Some((path, source)), files.collect(), unread),
            Err(err) => unread.push(maud_doc::tr!("maud : {} : {err}", "maud: {}: {err}", path.display())),
        }
    }
    (None, Vec::new(), unread)
}

#[cfg(test)]
mod tests {
    use super::{first_text, readable};

    // C150 — a first file that opens but is no UTF-8 text is named, and the
    // next readable one opens, the rest waiting after it.
    #[test]
    fn c150_first_file_that_does_not_read_gives_way() {
        let dir = std::env::temp_dir().join(format!("maud-c150-text-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("image.png"), b"\x89PNG\r\n\x1a\n\xff\xfe").unwrap();
        std::fs::write(dir.join("b.md"), "# B").unwrap();
        std::fs::write(dir.join("c.md"), "# C").unwrap();
        let files = ["image.png", "b.md", "c.md"].map(|n| dir.join(n)).to_vec();
        let (first, ahead, unread) = first_text(files);
        assert_eq!(first, Some((dir.join("b.md"), "# B".to_string())), "le premier lisible ne s'ouvre pas");
        assert_eq!(ahead, [dir.join("c.md")], "la suite après le premier lisible");
        assert!(unread.len() == 1 && unread[0].contains("image.png"), "fichier non nommé : {unread:?}");
        let (first, _, unread) = first_text(vec![dir.join("image.png")]);
        assert!(first.is_none() && unread.len() == 1, "aucun lisible : rien à ouvrir");
        std::fs::remove_dir_all(&dir).ok();
    }

    // C150 — an unreadable file of the command line is named and left out;
    // the others keep their order, the first readable one being opened.
    #[test]
    fn c150_unreadable_files_are_named_and_left_out() {
        let dir = std::env::temp_dir().join(format!("maud-c150-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("dossier")).unwrap();
        for name in ["b.md", "d.md"] {
            std::fs::write(dir.join(name), "# texte").unwrap();
        }
        let args = ["absent.md", "b.md", "dossier", "d.md"].map(|n| dir.join(n)).to_vec();
        let (files, unreadable) = readable(args);
        assert_eq!(files, [dir.join("b.md"), dir.join("d.md")], "fichiers lisibles, dans l'ordre");
        assert_eq!(unreadable.len(), 2, "un message par fichier illisible : {unreadable:?}");
        assert!(
            unreadable[0].contains("absent.md") && unreadable[1].contains("dossier"),
            "fichier non nommé : {unreadable:?}"
        );
        let (files, unreadable) = readable(vec![dir.join("absent.md")]);
        assert!(files.is_empty() && unreadable.len() == 1, "tous illisibles : rien à ouvrir");
        std::fs::remove_dir_all(&dir).ok();
    }
}

/// An unreadable or invalid configuration does not prevent opening (C12).
fn user_config() -> (config::Config, Option<PathBuf>) {
    // The language of the environment, while the configuration is being read (C115).
    maud_doc::lang::set(maud_doc::lang::Lang::of_env());
    let config_path = config::user_path();
    let config = match config_path.as_deref().map(config::load) {
        Some(Ok((config, ignored))) => {
            ignored.iter().for_each(|m| eprintln!("{}", maud_doc::tr!("maud : {m}", "maud: {m}")));
            config
        }
        Some(Err(e)) => {
            eprintln!("{}", maud_doc::tr!("maud : {e} ; configuration par défaut", "maud: {e}; default configuration"));
            config::Config::default()
        }
        None => config::Config::default(),
    };
    view::apply_language(&config);
    vault::set(&config);
    (config, config_path)
}
