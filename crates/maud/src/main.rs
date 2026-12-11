//! `maud <fichier.md>` : ouvre le document dans une fenêtre ; `maud` seul,
//! l'accueil (C108) ; `maud --demo <scénario> <fichier.md>`, une démo
//! jouée seule, à filmer (C111).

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
    let config = user_config();
    let mut args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    // La démo : son scénario, lu et vérifié avant toute fenêtre (C111).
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
    // Lu avant toute fenêtre : un fichier illisible n'ouvre rien.
    let source = match std::fs::read_to_string(&path) {
        Ok(source) => source,
        Err(err) => {
            eprintln!("{}", maud_doc::tr!("maud : {} : {err}", "maud: {}: {err}", path.display()));
            return ExitCode::from(2);
        }
    };
    let title = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
    let dir = path.parent().map(std::path::Path::to_path_buf).unwrap_or_default();
    // L'analyse (coloration comprise) tourne pendant que la fenêtre s'initialise.
    let parsing = std::thread::spawn(move || maud_doc::parse(&source));
    view::open(title, move || parsing.join().expect("analyse du document"), Some(path), dir, config.0, config.1, demo);
    ExitCode::SUCCESS
}

/// Une configuration illisible ou invalide n'empêche pas d'ouvrir (C12).
fn user_config() -> (config::Config, Option<PathBuf>) {
    // La langue de l'environnement, le temps de lire la configuration (C115).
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
