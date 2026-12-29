<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/maud-wordmark-light.svg">
    <img src="assets/logo/maud-wordmark.svg" alt="maud" height="96">
  </picture>
</p>

<p align="center">
  <strong>Un lecteur Markdown natif et minimaliste pour le bureau Linux.</strong><br>
  Pas un éditeur : on écrit dans Helix ou Neovim, on lit dans Maud.
</p>

<p align="center">
  <a href="README.md">English</a> · <strong>Français</strong>
</p>

<p align="center">
  <a href="docs/manuel.fr.md">Manuel</a> ·
  <a href="#installer">Installer</a> ·
  <a href="#configurer">Configurer</a> ·
  <a href="docs/development.md">Développer</a>
</p>

<p align="center">
  <img src="docs/images/minimal.png" alt="Maud affichant un document, thème clair d'un côté d'une diagonale, thème sombre de l'autre" width="720"><br>
  <em>Mode minimal : le document, rien d'autre (thèmes clair et sombre).</em>
</p>

---

Maud ouvre un fichier `.md` et le montre comme un document soigné : typographie
lisible, code coloré, diagrammes, formules, thème clair ou sombre. Il le relit
dès qu'il est enregistré : on écrit dans son éditeur, on lit dans Maud, côte à
côte.

Écrit en Rust sur [GPUI](https://docs.rs/gpui), le moteur d'interface de
l'éditeur Zed : le rendu passe par la carte graphique, et seule la partie
visible du document est mise en page. Un document de 6 Mo s'ouvre en une
fraction de seconde et défile sans à-coups.

## Minimaliste, exprès

Pas de navigateur, pas d'Electron, ni menus, ni barre d'outils, ni panneau
latéral, ni onglets. Par défaut, la fenêtre ne contient que le document : la
table des matières (Ctrl+T) et la barre de statut (Ctrl+B) ne paraissent que
sur demande. Tout se fait au clavier, et le fichier de configuration est
facultatif.

<p align="center">
  <img src="docs/images/complet.png" alt="Maud avec sa table des matières à gauche et sa barre de statut en bas, thèmes clair et sombre coupés en diagonale" width="720"><br>
  <em>Sur demande : la table des matières (Ctrl+T) et la barre de statut (Ctrl+B).</em>
</p>

## Pas un éditeur

Maud ne fait qu'afficher. Il n'a pas de mode d'édition et n'en aura pas : il
se place à côté de votre éditeur.

Maud est né d'un usage avec un éditeur modal : on écrit dans
[Helix](https://helix-editor.com) ou [Neovim](https://neovim.io), Maud ouvert
à côté. Une touche ouvre le fichier courant dans Maud, chaque enregistrement
le redessine, et quand la modification est hors de vue, la vue y saute.

Helix, dans `~/.config/helix/config.toml` (Espace puis m) :

```toml
[keys.normal.space]
m = ":sh setsid -f maud %{buffer_name} >/dev/null 2>&1"
```

Neovim, dans `~/.config/nvim/init.lua` (*leader* puis m) :

```lua
vim.keymap.set("n", "<leader>m", function()
  vim.fn.jobstart({ "maud", vim.fn.expand("%:p") }, { detach = true })
end, { desc = "Ouvrir dans Maud" })
```

Pour voir le résultat sans `:w`, laisser l'éditeur enregistrer seul : le
[manuel](docs/manuel.fr.md#écrire-à-côté--le-rechargement) donne les deux
réglages.

## Ce qu'il sait faire

| | |
|---|---|
| **Tout le Markdown GitHub** | titres, emphase, listes et tâches, citations, alertes (`> [!NOTE]`…), tableaux alignés, notes de bas de page, filets, images locales (copiées d'un clic), HTML courant (`<kbd>`, `<sub>`, `<sup>`, `<br>`, `<picture>` clair/sombre, en-têtes centrés avec liens et images), front matter YAML |
| **Code** | coloration tree-sitter dans 18 langages, copie à l'octet près d'un clic, numéros de ligne en option |
| **Diagrammes Mermaid** | organigrammes, séquences, classes, états, entités, Gantt, camemberts, cartes mentales… rendus en Rust, aux couleurs du thème, sans navigateur |
| **Formules** | LaTeX (`$…$`, `$$…$$`) composé par Typst, sans réseau, sur la ligne de base du texte |
| **Lecture** | table des matières qui suit la section courante, recherche sans casse ni accents, zoom de 50 % à 300 %, barre de statut (mots, temps de lecture, position) |
| **Navigation** | liens internes et entre fichiers `.md`, historique précédent/suivant, défilement au clavier, tableaux larges qui défilent |
| **En direct** | rechargement à chaque enregistrement, la vue restant sur la section lue ; configuration relue à chaud |
| **Bureau** | décorations GNOME dessinées par la fenêtre, thème qui suit le système, double-clic sur un `.md`, dépôt de fichier, Ctrl+O |

Tout le détail, geste par geste : le **[manuel](docs/manuel.fr.md)**.

## Installer

### Depuis une release

Télécharger `maud-<version>-x86_64-linux.tar.gz` depuis les
[releases](https://github.com/ikarius/maud/releases), puis :

```sh
sha256sum -c maud-<version>-x86_64-linux.tar.gz.sha256
tar -xzf maud-<version>-x86_64-linux.tar.gz
maud-<version>-x86_64-linux/install
```

`install` pose `maud` dans `~/.local/bin`, avec son lanceur et ses icônes
(détails plus bas). Le binaire tourne sur les distributions à glibc 2.35 ou
plus récente (Ubuntu 22.04, Debian 12, Fedora 36 et suivantes) ; il demande
libxcb, xkbcommon et un pilote Vulkan, présents sur un bureau ordinaire.

### En Flatpak

Chaque release porte aussi `maud-<version>-x86_64.flatpak` et son `.sha256` :

```sh
sha256sum -c maud-<version>-x86_64.flatpak.sha256
flatpak install --user maud-<version>-x86_64.flatpak
flatpak run dev.ikarius.Maud notes.md
```

Son runtime (freedesktop 26.08) vient de Flathub : s'il manque, `flatpak
install` propose d'ajouter Flathub. Le Flatpak lit votre dossier personnel, en
lecture seule (les images d'un
document, ses liens vers d'autres documents), et votre
`~/.config/maud/config.toml`. Depuis un terminal ou un éditeur, la commande est
`flatpak run dev.ikarius.Maud` ; un alias garde le nom court
(`alias maud='flatpak run dev.ikarius.Maud'`).

### Depuis les sources

Maud se construit avec Rust 1.92 au moins et quatre
bibliothèques de développement (fontconfig, freetype, xkbcommon,
xkbcommon-x11) : les paquets par distribution sont dans le
[guide de développement](docs/development.md#building-and-testing) (en anglais).

```sh
cargo build --release
target/release/maud README.md
```

Sans rien installer sur la machine, le même build passe par un conteneur
Podman : `scripts/cargo build --release` (l'image se construit au premier
appel ; le binaire produit tourne sur l'hôte).

Avec [mise](https://mise.jdx.dev) (une fois `mise trust` passé), l'installation
complète pour l'utilisateur :

```sh
mise run install   # version optimisée, lanceur de bureau et icônes
mise run default   # Maud devient l'application par défaut des .md
```

`install` pose `maud` dans `$XDG_BIN_HOME` (à défaut `~/.local/bin`), son
lanceur et ses icônes dans `$XDG_DATA_HOME` (à défaut `~/.local/share`) : Maud
apparaît dans les applications et dans « Ouvrir avec ». Après une mise à jour
du dépôt, relancer `mise run install`. Pour revenir à l'ancienne application
des `.md` : `xdg-mime default <ancienne>.desktop text/markdown`.

Linux seulement, testé sous GNOME (Wayland).

## Utiliser

```sh
maud notes.md         # ouvre le document
maud a.md b.md c.md   # le premier ; Alt+→ passe au suivant, « 2/3 » dit où
maud                  # page d'accueil : Ctrl+O, ou déposer un fichier
maud --version        # la version, que montre aussi la fiche Ctrl+H
```

Les gestes essentiels ; la fiche complète s'affiche avec **Ctrl+H** :

| Geste | Effet |
|---|---|
| Ctrl+O, ou déposer un `.md` | ouvrir un document |
| Ctrl+T | table des matières |
| Ctrl+F, Entrée, Échap | rechercher, occurrence suivante, fermer |
| ↑ ↓, Espace, Page↑ Page↓, Début Fin | défiler |
| Ctrl+= Ctrl+- Ctrl+0, Ctrl+molette | zoom |
| Alt+← Alt+→ | document précédent, suivant |
| Ctrl+I | inverser le thème clair/sombre |
| Ctrl+L | mode lecture pour la basse vision : police très lisible, plus grand, contrasté |
| Ctrl+B | barre de statut |

Pour tout voir d'un coup, [`examples/complet.md`](examples/complet.md) éprouve
chaque construction et dit, section par section, ce qu'on doit voir.

## Configurer

Facultatif : `~/.config/maud/config.toml` (ou `$XDG_CONFIG_HOME/maud/`).
Toutes les clés ont un défaut, et le fichier est relu dès qu'il change.

```toml
language = "fr"       # fr | en ; absente : la langue de la session

[fonts]
body    = { family = "Inter", size = 16 }
heading = { family = "Inter Display", weight = 650 }
code    = { family = "JetBrains Mono", size = 14, ligatures = true }

[layout]
max_width   = 72      # en caractères
line_height = 1.6

[theme]
mode = "auto"         # auto | light | dark
```

Toutes les clés, et ce qui se passe quand l'une est fausse : le
[manuel](docs/manuel.fr.md#configuration).

## Le projet

Maud est un outil personnel, développé avec une règle simple : chaque
comportement est d'abord écrit comme un **contrat**, prouvé par un test qu'on a
vu échouer en cassant le code exprès. Plus de 250 tests le gardent.

| Document | Contenu |
|---|---|
| [`docs/manuel.fr.md`](docs/manuel.fr.md) | le manuel d'utilisation |
| [`docs/development.md`](docs/development.md) | construire, tester, publier, la méthode, l'organisation du code (en anglais) |
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | contribuer : contrat d'abord, preuve par mutation, CI (en anglais) |
| [`CHANGELOG.md`](CHANGELOG.md) | les changements d'une version à l'autre (en anglais) |
| [`assets/`](assets/) | logo, icônes et charte graphique |

Licence : au choix, [MIT](LICENSE-MIT) ou [Apache-2.0](LICENSE-APACHE).
Les fichiers MiTeX embarqués (`crates/maud-doc/assets/mitex/`), les polices
Atkinson Hyperlegible Next et Mono (`crates/maud-doc/assets/fonts/`, SIL OFL
1.1, Braille Institute) et le correctif de `xattr` (`patches/xattr-0.2.3/`)
gardent leur propre licence, jointe.
Le logo, les icônes et la charte graphique (`assets/`) sont sous
[CC BY-SA 4.0](assets/LICENSE).
