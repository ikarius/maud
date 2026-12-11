//! `maud <file.md>`: opens the document in a window; `maud` alone, the
//! welcome page (C108); `maud --demo <scenario> <file.md>`, a demo that
//! plays by itself, to be filmed (C111); `maud --version`, the version (C128).

mod config;
mod demo;
mod hit;
mod look;
mod pictures;
mod scroll;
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
    let Some(path) = args.into_iter().next() else {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        view::open("Maud".into(), || maud_doc::parse(""), None, home, config.0, config.1, demo);
        return ExitCode::SUCCESS;
    };
    // Read before any window: an unreadable file opens nothing.
    let source = match std::fs::read_to_string(&path) {
        Ok(source) => source,
        Err(err) => {
            eprintln!("{}", maud_doc::tr!("maud : {} : {err}", "maud: {}: {err}", path.display()));
            return ExitCode::from(2);
        }
    };
    let title = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
    let dir = path.parent().map(std::path::Path::to_path_buf).unwrap_or_default();
    // Parsing (highlighting included) runs while the window initializes.
    let parsing = std::thread::spawn(move || maud_doc::parse(&source));
    view::open(title, move || parsing.join().expect("document parsing"), Some(path), dir, config.0, config.1, demo);
    ExitCode::SUCCESS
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
    (config, config_path)
}
