# Maud

Lecteur Markdown natif en Rust sur GPUI 0.2.2 (Linux, GNOME Wayland), sans
technologie web. Commentaires, tests, messages et documents de
développement en français ; **messages de commit en anglais**.

## Où est quoi

| Chemin | Rôle |
|---|---|
| `crates/maud-doc` | le modèle : Markdown → blocs et feuilles (`lib.rs`), recherche et table (`find.rs`), sélection, coloration, diagrammes Mermaid, maths (MiTeX + Typst) |
| `crates/maud/src/view.rs` | la fenêtre : rendu, actions, raccourcis (`bind_keys`), liens, historique, zoom |
| `crates/maud/src/view/` | `frame.rs` (décorations GNOME), `status.rs` (barre de statut), `help.rs` (fiche Ctrl+H), `welcome.rs` (accueil sans fichier, sélecteur Ctrl+O), `tests.rs` |
| `crates/maud/src/config.rs`, `look.rs` | configuration TOML, bornes et palette |
| `assets/`, `packaging/` | charte graphique et lanceur (fichiers finaux, ne pas les redessiner) |
| `README.md` (anglais), `README.fr.md`, `docs/` | la vitrine, à tenir en phase dans les deux langues, le manuel d'utilisation, le guide de développement |

## Construire et tester

Toujours par `scripts/cargo` (cargo dans le conteneur podman `maud-build`),
**bridé** : le poste sert pendant ce temps.

```sh
nice -n 19 scripts/cargo test -q -j 4 -- --test-threads=4
nice -n 19 scripts/cargo build --release -q -j 4
```

Une seule compilation à la fois, sous-agents compris. `mise run install`
construit et installe pour l'utilisateur ; pour l'essayer sans toucher à
son installation, fixer `XDG_BIN_HOME` et `XDG_DATA_HOME` vers un dossier
jetable. `mise run <tâche> --dry-run` **exécute** la tâche (l'option passe
à la tâche).

## Travailler

- **Contrat d'abord** : toute fonctionnalité ou correction de comportement
  ajoute sa ligne `Cnn` à la liste des contrats, avec sa
  mutation, avant le code. Le test porte le numéro (`fn c86_…`).
- **Chaque test se voit rougir** : copier le fichier, appliquer la
  mutation nommée, compiler et constater l'échec *sur l'assertion visée*,
  restaurer **par `cp`**, jamais par git. Une mutation verte se rectifie
  (test ou contrat), elle ne s'ignore pas.
- **Un raccourci ajouté va dans la fiche Ctrl+H** (`view/help.rs`, table
  `HELP`) et dans le manuel (`docs/manuel.md`). Le test
  `c86_every_binding_is_in_the_help` échoue sinon.
- Une clé de configuration nouvelle va dans le bloc TOML du manuel, avec
  son défaut.
- **Formater avant de commiter** : `scripts/cargo fmt --all` (réglages
  dans `rustfmt.toml`) ; la CI échoue sur `cargo fmt --check`.
- **Avant de proposer une modification** : `scripts/ci` (ou `mise run
  ci`), la CI de GitHub rejouée en local ; elle doit être verte.
- Commit conditionné au vert, fichiers indexés nommément, message en
  Conventional Commits **en anglais**, avec le contrat entre parenthèses
  (`fix: keep the view on the section being read (C104)`).

## Pièges de gpui 0.2.2

- La page est une `gpui::list` (`view/page.rs`) : seuls les blocs
  en vue ont une mise en page. Ceux que gpui mesure pour la marge sont
  bâtis sans être peints, et leur `TextLayout::bounds()` panique. Pendant
  la peinture, filtrer par `built.painted` (comme `rects`) ; `leaf_y` et
  `layouts` ne sont sûrs qu'après `end_page`, premier retour différé de
  l'image. Un test qui lit une feuille la fait d'abord venir en vue.
- `debug_bounds` n'est jamais vidé entre deux images : l'absence d'un
  élément se prouve par un effet (un état, une mise en page `None`), pas
  par des bornes disparues.
- Les actions liées passent avant `on_key_down`.
- `TextLayout::bounds()` panique avant la mise en page : ce qui lit les
  positions des feuilles s'exécute après le dessin (`cx.defer_in`).
- Sous Wayland, `primary_display()` vaut `None` (passer par
  `cx.displays()`) ; GNOME ne dessine pas de décorations : la fenêtre les
  demande `Client`.
- La molette verticale défile un élément qui ne défile qu'en x, sauf
  `restrict_scroll_to_axis`.
- `ExternalPaths` est privé : un dépôt de fichier ne se simule pas en test.
- Pas de flou ni d'icône de fenêtre ; l'icône vient du `.desktop` nommé
  comme l'`app_id` (`maud`).
- L'horloge simulée des tests n'avance pas `SystemTime`.
