//! C25 — command-line refusals, without a window; C108 — without an
//! argument, no more refusal: the welcome screen.
//!
//! The binary runs without a graphical session (WAYLAND_DISPLAY and DISPLAY
//! removed): if it tried to open a window before refusing, it would
//! fail some other way than with code 2 and the expected message.

use std::process::{Command, Output};

fn maud(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_maud"))
        .args(args)
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .output()
        .expect("lancement de maud")
}

// Without a graphical session, the welcome screen cannot open: the failure comes
// from the window, no longer from the former refusal (code 2, "usage").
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

/// The version written in the workspace's Cargo.toml, read as text.
fn cargo_toml_version() -> String {
    let manifest = include_str!("../../../Cargo.toml");
    let package = &manifest[manifest.find("[workspace.package]").expect("[workspace.package]")..];
    let line = package.lines().find(|l| l.starts_with("version = ")).expect("version");
    line.trim_start_matches("version = ").trim_matches('"').to_string()
}

// C128 — `maud --version` prints the version on stdout and exits 0, without a
// window: with no graphical session, opening one would fail.
#[test]
fn c128_version_flag_prints_the_version() {
    let out = maud(&["--version"]);
    assert_eq!(String::from_utf8_lossy(&out.stdout), format!("maud {}\n", cargo_toml_version()));
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert!(out.stderr.is_empty(), "something written on stderr");
}

// C128 — `--version` does not read the configuration: an invalid one writes
// nothing on stderr.
#[test]
fn c128_version_ignores_the_configuration() {
    let home = std::env::temp_dir().join(format!("maud-c128-{}", std::process::id()));
    std::fs::create_dir_all(home.join("maud")).expect("configuration directory");
    std::fs::write(home.join("maud/config.toml"), "zoom = [").expect("invalid configuration");
    let out = Command::new(env!("CARGO_BIN_EXE_maud"))
        .arg("--version")
        .env("XDG_CONFIG_HOME", &home)
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .output()
        .expect("lancement de maud");
    std::fs::remove_dir_all(&home).ok();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stderr), "", "the configuration was read");
}
