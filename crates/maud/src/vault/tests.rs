//! C154, C156 — the vault of a document, and the files of a vault.

use super::*;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("maud-vault-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn touch(root: &Path, rel: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, "x").unwrap();
}

fn settings(choice: FlavorChoice, vaults: &[&Path]) -> Settings {
    Settings { choice, vaults: vaults.iter().map(|v| v.to_path_buf()).collect() }
}

// C154 — a `.obsidian/` folder above, or a configured vault: Obsidian's
// flavor; elsewhere GitHub's; the configuration forces it.
#[test]
fn c154_flavor_of_a_document() {
    let dir = scratch("flavor");
    std::fs::create_dir_all(dir.join("coffre/.obsidian")).unwrap();
    std::fs::create_dir_all(dir.join("coffre/a/b")).unwrap();
    std::fs::create_dir_all(dir.join("ailleurs/x")).unwrap();
    let auto = settings(FlavorChoice::Auto, &[]);
    let deep = dir.join("coffre/a/b/note.md");
    assert_eq!(flavor_of(&deep, &auto), (Flavor::Obsidian, Some(dir.join("coffre"))), "dossiers parents non remontés");
    let other = dir.join("ailleurs/x/note.md");
    assert_eq!(flavor_of(&other, &auto), (Flavor::Gfm, None), "témoin : hors coffre");
    let configured = settings(FlavorChoice::Auto, &[&dir.join("ailleurs")]);
    assert_eq!(
        flavor_of(&other, &configured),
        (Flavor::Obsidian, Some(dir.join("ailleurs"))),
        "coffre configuré ignoré"
    );
    assert_eq!(flavor_of(&deep, &settings(FlavorChoice::Github, &[])).0, Flavor::Gfm, "saveur GitHub non forcée");
    let forced = flavor_of(&other, &settings(FlavorChoice::Obsidian, &[]));
    assert_eq!(forced, (Flavor::Obsidian, Some(dir.join("ailleurs/x"))), "saveur Obsidian non forcée");
    std::fs::remove_dir_all(&dir).ok();
}

// C156 — a name found anywhere in the vault, `.md` optional, case ignored;
// a path from the root; the shortest path first, then alphabetical; a note
// created afterwards is found.
#[test]
fn c156_names_resolve_as_in_obsidian() {
    let root = scratch("find");
    for rel in [
        "Projets/Maud.md",
        "archives/vieux/maud.md",
        "b/doublon.md",
        "a/doublon.md",
        "pièces/schéma.PNG",
        "x/note.v2.md",
    ] {
        touch(&root, rel);
    }
    assert_eq!(find(&root, "maud"), Some(root.join("Projets/Maud.md")), "chemin le plus court, casse ignorée");
    assert_eq!(find(&root, "vieux/maud.md"), Some(root.join("archives/vieux/maud.md")), "chemin partiel");
    assert_eq!(find(&root, "doublon"), Some(root.join("a/doublon.md")), "ordre alphabétique à égalité");
    assert_eq!(find(&root, "schéma.png"), Some(root.join("pièces/schéma.PNG")), "fichier joint");
    assert_eq!(find(&root, "note.v2"), Some(root.join("x/note.v2.md")), "point dans le nom");
    assert_eq!(find(&root, "aud"), None, "un bout de nom désigne un fichier");
    touch(&root, "nouvelle.md");
    assert_eq!(find(&root, "nouvelle"), Some(root.join("nouvelle.md")), "note créée après le parcours introuvable");
    std::fs::remove_dir_all(&root).ok();
}
