//! C11, C12 — reading the configuration.

use std::path::Path;

use super::*;

fn ok(text: &str) -> (Config, Vec<String>) {
    parse(Path::new("/c/config.toml"), text).expect("configuration valide")
}

// C11 — the path follows XDG, then HOME.
#[test]
fn c11_path_follows_xdg_then_home() {
    assert_eq!(path(Some("/x".into()), Some("/h".into())), Some("/x/maud/config.toml".into()));
    assert_eq!(path(None, Some("/h".into())), Some("/h/.config/maud/config.toml".into()));
    assert_eq!(path(Some("".into()), Some("/h".into())), Some("/h/.config/maud/config.toml".into()));
    assert_eq!(path(None, None), None);
    assert_eq!(path(None, Some("".into())), None, "HOME vide : pas de chemin relatif");
}

// C11 — missing: the defaults, with no message.
#[test]
fn c11_missing_file_gives_defaults_silently() {
    let loaded = load(Path::new("/nulle/part/config.toml"));
    assert_eq!(loaded, Ok((Config::default(), Vec::new())));
}

// C11 — partial: each missing key keeps its default, in each section.
#[test]
fn c11_partial_file_keeps_defaults_per_key() {
    let (c, ignored) = ok(
        "[fonts.body]\nsize = 18\n\n[fonts.heading]\nweight = 700\n\n[fonts.code]\nligatures = false\n\n[layout]\nline_height = 1.4\n",
    );
    assert!(ignored.is_empty());
    assert_eq!(c.fonts.body.size, 18.);
    assert_eq!(c.fonts.body.family, "Inter", "famille gardée à côté d'une taille donnée");
    assert!(!c.fonts.code.ligatures);
    assert_eq!(c.fonts.code.family, "JetBrains Mono");
    assert_eq!(c.fonts.code.size, 14.);
    assert_eq!(c.fonts.heading, HeadingFont { family: "Inter Display".into(), weight: 700. });
    assert_eq!(c.layout.line_height, 1.4);
    assert_eq!(c.layout.max_width, 72.);
    assert_eq!(c.code, Code::default());
    assert_eq!(c.theme.mode, Mode::Auto);
}

#[test]
fn c11_full_file_is_read() {
    let (c, _) = ok(r#"
[fonts]
body    = { family = "Noto Sans", size = 15 }
heading = { family = "Noto Serif", weight = 700 }
code    = { family = "Fira Code", size = 13, ligatures = false }
toc     = { size = 15 }
status  = { size = 12 }

[layout]
max_width   = 80
line_height = 1.5

[code]
line_numbers = true

[theme]
mode = "dark"
"#);
    assert_eq!(c.fonts.body, BodyFont { family: "Noto Sans".into(), size: 15. });
    assert_eq!(c.fonts.heading, HeadingFont { family: "Noto Serif".into(), weight: 700. });
    assert_eq!(c.fonts.code, CodeFont { family: "Fira Code".into(), size: 13., ligatures: false });
    assert_eq!((c.fonts.toc.size, c.fonts.status.size), (15., 12.));
    assert_eq!(c.layout, Layout { max_width: 80., line_height: 1.5, ..Layout::default() });
    assert!(c.code.line_numbers);
    assert_eq!(c.theme.mode, Mode::Dark);
}

// C12 — invalid: error with path, line and column.
#[test]
fn c12_invalid_file_reports_line_and_column() {
    let err = parse(Path::new("/c/config.toml"), "[layout]\nmax_width = \"large\"\n").unwrap_err();
    assert!(err.starts_with("/c/config.toml:2:13 : "), "{err}");
    let err = parse(Path::new("/c/config.toml"), "[theme]\nmode = \"violet\"\n").unwrap_err();
    assert!(err.starts_with("/c/config.toml:2:8 : "), "{err}");
    let err = parse(Path::new("/c/config.toml"), "[fonts\n").unwrap_err();
    assert!(err.starts_with("/c/config.toml:1:"), "{err}");
}

// C12 — an unknown key is named; the other values apply.
#[test]
fn c12_unknown_key_is_named_and_the_rest_applies() {
    let (c, ignored) = ok("[code]\ntab_width = 2\nline_numbers = true\n\n[layout]\nmax_widht = 60\n");
    assert!(c.code.line_numbers);
    assert_eq!(c.layout.max_width, 72.);
    assert_eq!(
        ignored,
        [
            "/c/config.toml : clé inconnue `code.tab_width`, ignorée",
            "/c/config.toml : clé inconnue `layout.max_widht`, ignorée",
        ]
    );
}

// C11 — empty sections: the defaults, with no ignored key.
#[test]
fn c11_empty_sections_keep_defaults() {
    assert_eq!(
        ok("[fonts]\n[fonts.body]\n[fonts.heading]\n[fonts.code]\n[layout]\n[code]\n[theme]\n"),
        (Config::default(), Vec::new())
    );
}

// C11 — unreadable: the error is reported, with the path.
#[test]
fn c11_unreadable_file_is_an_error() {
    let dir = std::env::temp_dir();
    let err = load(&dir).unwrap_err();
    assert!(err.starts_with(&dir.display().to_string()), "{err}");
}

// C12 — the column is counted in characters, not bytes.
#[test]
fn c12_column_counts_characters() {
    let err = parse(Path::new("/c"), "[fonts.body]\nfamily = \"é\"; size = 1\n").unwrap_err();
    assert!(err.starts_with("/c:2:13 : "), "{err}");
}

// C115 — the `language` key wins; an unknown value is reported and
// leaves the environment's language.
#[test]
fn c115_language_key() {
    use maud_doc::lang::Lang;
    let lang = |text: &str| parse(Path::new("/c/config.toml"), text).unwrap();
    assert_eq!(lang("language = \"en\"\n").0.lang(), Some(Lang::En));
    assert_eq!(lang("language = \"fr\"\n").0.lang(), Some(Lang::Fr));
    assert_eq!(lang("").0.lang(), None, "absente : l'environnement décide");
    let (config, said) = lang("language = \"de\"\n");
    assert_eq!(config.lang(), None);
    assert_eq!(
        [config.resolve(Lang::En), config.resolve(Lang::Fr)],
        [Lang::En, Lang::Fr],
        "valeur inconnue : la langue de la session"
    );
    assert_eq!(lang("language = \"fr\"\n").0.resolve(Lang::En), Lang::Fr, "la clé passe avant la session");
    // Read after an English configuration, a configuration without the key
    // speaks the session's language (French in tests), not the previous one.
    maud_doc::lang::set_local(Some(Lang::En));
    let (_, said_after) = lang("[code]\nline_numbrs = true\n");
    maud_doc::lang::set_local(None);
    assert!(
        said_after.iter().any(|m| m.contains("clé inconnue")),
        "messages dans la langue précédente : {said_after:?}"
    );
    assert!(said.iter().any(|m| m.contains("langue inconnue « de »")), "valeur inconnue tue : {said:?}");
    // The messages speak the requested language.
    let (_, said) = lang("language = \"en\"\n[code]\nline_numbrs = true\n");
    assert!(
        said.iter().any(|m| m.contains("unknown key `code.line_numbrs`")),
        "message de clé inconnue en français : {said:?}"
    );
}

// C129 — `[layout] flash_edits` is read, true by default.
#[test]
fn c129_flash_edits_key() {
    assert!(Config::default().layout.flash_edits, "défaut");
    let (config, ignored) = ok("[layout]\nflash_edits = false\n");
    assert!(!config.layout.flash_edits && ignored.is_empty(), "{ignored:?}");
}

// C154 — `[obsidian]`: the flavor, and the vaults, `~` expanded; a vault that is
// not there is said and ignored.
#[test]
fn c154_obsidian_keys() {
    let (config, ignored) = ok("[obsidian]\nflavor = \"github\"\nvaults = [\"/nulle/part/coffre\"]\n");
    assert_eq!(config.obsidian.flavor, FlavorChoice::Github);
    assert!(ignored.iter().any(|m| m.contains("/nulle/part/coffre")), "coffre absent non signalé : {ignored:?}");
    let here = std::env::temp_dir();
    let (_, ignored) = ok(&format!("[obsidian]\nvaults = [\"{}\"]\n", here.display()));
    assert!(ignored.is_empty(), "coffre présent signalé : {ignored:?}");
    let tilde = Obsidian { vaults: vec!["~moi/x".into()], ..Default::default() };
    assert_eq!(tilde.roots(Some(Path::new("/home/moi"))), [PathBuf::from("~moi/x")], "~moi pris pour ~");
    let home = Path::new("/home/moi");
    let obsidian =
        Obsidian { vaults: vec!["~/Documents/obsidian2".into(), "~".into(), "/abs".into()], ..Default::default() };
    assert_eq!(
        obsidian.roots(Some(home)),
        [home.join("Documents/obsidian2"), home.to_path_buf(), PathBuf::from("/abs")],
        "~ non développé"
    );
    assert_eq!(ok("").0.obsidian, Obsidian::default(), "défaut : auto, aucun coffre");
}

// C171 — `[reading]`: off by default, each key read.
#[test]
fn c171_reading_keys() {
    let (c, ignored) = ok("");
    assert_eq!(c.reading, Reading { enabled: false, body_size: None, line_height: 1.8, max_width: 60. });
    assert!(ignored.is_empty());
    let (c, ignored) = ok("[reading]\nenabled = true\nbody_size = 24\nline_height = 2\nmax_width = 50\n");
    assert_eq!(c.reading, Reading { enabled: true, body_size: Some(24.), line_height: 2., max_width: 50. });
    assert!(ignored.is_empty(), "{ignored:?}");
}
