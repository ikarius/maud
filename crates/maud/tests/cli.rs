//! C25 — refus de la ligne de commande, sans fenêtre ; C108 — sans
//! argument, plus de refus : l'accueil.
//!
//! Le binaire tourne sans session graphique (WAYLAND_DISPLAY et DISPLAY
//! retirés) : s'il tentait d'ouvrir une fenêtre avant de refuser, il
//! échouerait autrement qu'avec le code 2 et le message attendu.

use std::process::{Command, Output};

fn maud(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_maud"))
        .args(args)
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .output()
        .expect("lancement de maud")
}

// Sans session graphique, l'accueil ne peut s'ouvrir : l'échec vient de la
// fenêtre, plus du refus d'avant (code 2, « usage »).
#[test]
fn c108_without_argument_opens_the_welcome() {
    let out = maud(&[]);
    assert_ne!(out.status.code(), Some(2), "refusé comme avant C108");
    assert!(!String::from_utf8_lossy(&out.stderr).contains("usage : maud"), "l'usage au lieu de l'accueil");
}

#[test]
fn c25_unreadable_file_exits_2_naming_the_path() {
    let missing = "/nonexistent/maud/absent.md";
    let out = maud(&[missing]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains(missing));
}

#[test]
fn c25_directory_exits_2_naming_the_path() {
    let dir = std::env::temp_dir();
    let dir = dir.to_str().expect("chemin UTF-8");
    let out = maud(&[dir]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains(dir));
}

#[test]
fn c25_non_utf8_file_exits_2_naming_the_path() {
    let path = std::env::temp_dir().join(format!("maud-c25-{}.md", std::process::id()));
    std::fs::write(&path, [0xff, 0xfe]).expect("écriture du fichier de test");
    let out = maud(&[path.to_str().expect("chemin UTF-8")]);
    std::fs::remove_file(&path).ok();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains(path.to_str().unwrap()));
}
