# Développer Maud

## Construire et tester

Deux chemins, au choix : cargo directement sur la machine, ou cargo dans un
conteneur Podman qui porte déjà tout.

### Avec cargo, sur la machine

Il faut **Rust 1.92 au moins** (exigé par les dépendances de Typst), un
compilateur C, `pkg-config` et quatre bibliothèques de développement :
fontconfig, freetype, xkbcommon et xkbcommon-x11.

| Distribution | Paquets |
|---|---|
| Fedora | `sudo dnf install rust cargo gcc pkgconf-pkg-config fontconfig-devel freetype-devel libxkbcommon-devel libxkbcommon-x11-devel` |
| Debian, Ubuntu | `sudo apt install gcc libc6-dev pkg-config libfontconfig-dev libfreetype-dev libxkbcommon-dev libxkbcommon-x11-dev`, et Rust par [rustup](https://rustup.rs) : le `rustc` des dépôts est souvent trop ancien (1.75 sous Ubuntu 24.04) |

Cette liste est vérifiée : un Fedora 45 et un Ubuntu 24.04 neufs, avec ces
seuls paquets, construisent Maud et passent toute la suite (`cargo test
--locked`).

```sh
cargo build --release                  # target/release/maud
cargo test                             # toute la suite
cargo test -p maud-doc                 # le modèle seul
scripts/install                        # installe le binaire construit
```

### Avec Podman

`scripts/cargo` lance cargo dans le conteneur `maud-build`, décrit par le
`Containerfile` (Fedora, les paquets ci-dessus, plus `clippy` et
`rustfmt`). Le premier appel construit l'image ; le binaire produit tourne
sur l'hôte.

```sh
scripts/cargo build --release          # target/release/maud
scripts/cargo test                     # toute la suite
scripts/cargo test -p maud-doc         # le modèle seul
```

Les mêmes gestes en tâches [mise](https://mise.jdx.dev) :

| Tâche | Effet |
|---|---|
| `mise run build` | la version optimisée |
| `mise run test` | toute la suite |
| `mise run ci` | la CI de GitHub en local (`scripts/ci`) : formatage vérifié, puis toute la suite |
| `mise run install` | construit et installe pour l'utilisateur (binaire, lanceur, icônes) |
| `mise run default` | Maud par défaut pour `text/markdown` |
| `mise run samples` | génère des documents lourds dans `examples/lourd/` (300 Ko, 1,5 Mo, 6 Mo) |
| `maud --demo scripts/demo/scenario.txt <copie de enorme.md>` | joue la démo dans la fenêtre, à filmer avec l'outil de capture de GNOME (mode d'emploi en tête du scénario) |

Pour essayer une installation sans toucher à la sienne : fixer
`XDG_BIN_HOME` et `XDG_DATA_HOME` vers un dossier jetable. Le build de debug
démarre presque aussi vite que la version optimisée : ses dépendances sont
optimisées (`[profile.dev.package."*"]`).

La suite tourne sans écran : elle utilise la plateforme de test de gpui
(fenêtre simulée de 1920 × 1080, horloge simulée).

## La méthode : contrat d'abord

Chaque fonctionnalité ou correction de comportement suit le même chemin :

1. **Le contrat.** Une ligne `Cnn` dans la liste des contrats : ce que
   Maud promet, du point de vue de l'utilisateur, et la **mutation** qui doit
   faire échouer son test.
2. **Le test**, nommé d'après le contrat (`fn c86_…`).
3. **Le code.**
4. **La preuve par mutation.** On copie le fichier, on applique la mutation
   nommée, on constate que le test échoue sur l'assertion visée, puis on
   restaure la copie. Un test qui ne sait pas échouer ne prouve rien : une
   mutation qui reste verte se rectifie (le test ou le contrat), elle ne
   s'ignore pas.
5. **Le formatage** : `cargo fmt` (ou `scripts/cargo fmt`), réglé par
   `rustfmt.toml` ; la CI le vérifie.
6. **Le commit**, seulement sur une suite verte, en Conventional Commits, en
   anglais, le contrat entre parenthèses :
   `fix: keep the view on the section being read (C104)`.

Un raccourci ajouté va dans la fiche Ctrl+H (`view/help.rs`) et dans le
manuel ; le test `c86_every_binding_is_in_the_help` échoue sinon. Une clé de
configuration nouvelle va dans le bloc TOML du manuel, avec son défaut.

## Organisation du code

| Chemin | Rôle |
|---|---|
| `crates/maud-doc` | le modèle, sans interface : Markdown → blocs et feuilles de texte (`lib.rs`), recherche et table des matières (`find.rs`), sélection, coloration, diagrammes Mermaid, formules (MiTeX + Typst), rastérisation SVG |
| `crates/maud/src/main.rs` | la ligne de commande |
| `crates/maud/src/view.rs` | la fenêtre : rendu, actions, raccourcis (`bind_keys`), liens, historique, zoom |
| `crates/maud/src/view/page.rs` | la page virtualisée : une `gpui::list`, un élément par bloc, une table de hauteurs estimées puis mesurées, les sauts |
| `crates/maud/src/view/nav.rs` | le déplacement au clavier, la section courante, la barre de position |
| `crates/maud/src/view/` | aussi `frame.rs` (décorations GNOME), `status.rs` (barre de statut), `help.rs` (fiche Ctrl+H), `welcome.rs` (accueil, Ctrl+O), `tests.rs` |
| `crates/maud/src/config.rs`, `look.rs` | configuration TOML, bornes, palettes |
| `crates/maud/src/pictures.rs` | le cache des diagrammes et formules rendus |
| `patches/xattr-0.2.3` | correctif d'une ligne d'une dépendance de gpui 0.2.2 (`ENOATTR` absent de la libc sous Linux) |
| `assets/`, `packaging/` | charte graphique, icônes, lanceur `.desktop` |
| `scripts/` | `cargo` (build en conteneur), `install`, `samples` |

## Pièges de gpui 0.2.2

Le fichier `CLAUDE.md` à la racine les tient à jour ; les principaux :

- La page n'a de mise en page que pour les blocs en vue. Les autres n'existent
  pas pour gpui : leur position est estimée (`leaf_y`), et
  `TextLayout::bounds()` panique sur un texte jamais peint.
- Les actions liées à une touche passent avant `on_key_down`.
- Sous Wayland, `primary_display()` vaut `None` ; GNOME ne dessine pas de
  décorations, la fenêtre les demande côté client.
- Un dépôt de fichier ne se simule pas en test (`ExternalPaths` est privé), ni
  le sélecteur de fichiers.
- L'horloge simulée des tests n'avance pas `SystemTime`.
