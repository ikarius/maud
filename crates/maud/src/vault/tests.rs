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
    // Compared as they really are: through a link, or with `..`.
    std::os::unix::fs::symlink(dir.join("ailleurs"), dir.join("lien")).unwrap();
    let linked = dir.join("lien/x/note.md");
    assert_eq!(flavor_of(&linked, &configured).0, Flavor::Obsidian, "chemin non comparé sous sa forme réelle");
    let dotted = dir.join("coffre/a/../a/b/note.md");
    assert_eq!(flavor_of(&dotted, &auto).1, Some(dir.join("coffre")), "chemin pris tel quel");
    // Nested configured vaults: the deepest.
    let nested = settings(FlavorChoice::Auto, &[&dir, &dir.join("ailleurs")]);
    assert_eq!(flavor_of(&other, &nested).1, Some(dir.join("ailleurs")), "coffre le moins profond");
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
    // Moved after the walk: found where it is now.
    std::fs::create_dir_all(root.join("archives")).unwrap();
    std::fs::rename(root.join("nouvelle.md"), root.join("archives/nouvelle.md")).unwrap();
    assert_eq!(find(&root, "nouvelle"), Some(root.join("archives/nouvelle.md")), "note déplacée perdue");
    std::fs::remove_dir_all(&root).ok();
}

// C156 — hidden folders are left out, links not followed, an attachment named
// only with its extension, ties ordered without case.
#[test]
fn c156_what_the_walk_leaves_out() {
    let root = scratch("walk");
    for rel in ["Projets/Maud.md", ".trash/maud.md", ".obsidian/maud.md", "pièces/schéma.png", "B/égal.md", "a/égal.md"]
    {
        touch(&root, rel);
    }
    std::os::unix::fs::symlink(&root, root.join("boucle")).unwrap();
    assert_eq!(find(&root, "maud"), Some(root.join("Projets/Maud.md")), "dossier caché parcouru, ou boucle suivie");
    assert_eq!(find(&root, ".trash/maud"), None, "corbeille parcourue");
    assert!(!walk(&root).iter().any(|rel| rel.starts_with("boucle")), "lien symbolique suivi");
    assert_eq!(find(&root, "schéma"), None, "fichier joint désigné sans son extension");
    assert_eq!(find(&root, "égal"), Some(root.join("a/égal.md")), "ordre sensible à la casse");
    std::fs::remove_dir_all(&root).ok();
}

// C159 — an image of the vault in a list, a quote or a footnote is found too;
// a `%` in its name is kept, found or not.
#[test]
fn c159_images_found_at_any_depth() {
    let root = scratch("depth");
    std::fs::create_dir_all(root.join(".obsidian")).unwrap();
    for rel in ["pieces/a.png", "pieces/b.png", "pieces/c.png", "pieces/100%.png"] {
        touch(&root, rel);
    }
    let md = "- ![[a.png]]\n\n> ![[b.png]]\n\nVoir[^n].\n\n[^n]: ![[c.png]]\n\n![[100%.png]]\n\n![[50%.png]]\n";
    let mut doc = parse_at(&root.join("index.md"), md);
    let mut srcs = Vec::new();
    maud_doc::image_sources(&mut doc.blocks, &mut |src| srcs.push(src.clone()));
    let pieces = root.join("pieces");
    let at = |n: &str| pieces.join(n).display().to_string();
    assert_eq!(
        srcs,
        [at("a.png"), at("b.png"), at("100%25.png"), "50%25.png".to_owned(), at("c.png")],
        "images en profondeur non trouvées, ou % décodé"
    );
    std::fs::remove_dir_all(&root).ok();
}
