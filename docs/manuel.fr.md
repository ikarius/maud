# Manuel de Maud

*[English version](manual.md)*

Ce manuel décrit tout ce que Maud sait faire, geste par geste. La fiche
**Ctrl+H** en reprend l'essentiel dans la fenêtre.

- [Ouvrir un document](#ouvrir-un-document)
- [Lire et se déplacer](#lire-et-se-déplacer)
- [Table des matières](#table-des-matières)
- [Rechercher](#rechercher)
- [Sélectionner et copier](#sélectionner-et-copier)
- [Liens et historique](#liens-et-historique)
- [Zoom, thème, affichage](#zoom-thème-affichage)
- [Écrire à côté : le rechargement](#écrire-à-côté--le-rechargement)
- [Ce qui s'affiche](#ce-qui-saffiche)
- [Configuration](#configuration)
- [Messages et erreurs](#messages-et-erreurs)
- [Limites connues](#limites-connues)

## Ouvrir un document

| Comment | Effet |
|---|---|
| `maud fichier.md` | ouvre le document |
| `maud a.md b.md c.md` | ouvre le premier ; les autres attendent devant dans l'historique, Alt+→ les ouvre tour à tour. Un fichier illisible est nommé dans le terminal et laissé de côté |
| `maud`, ou depuis le lanceur du bureau | page d'accueil, le logo au centre |
| Ctrl+O | sélecteur de fichiers de GNOME ; le fichier choisi remplace le document affiché |
| déposer un fichier sur la fenêtre | l'ouvre à la place ; parmi plusieurs, le premier Markdown |
| double-clic sur un `.md` | l'ouvre, si Maud est l'application par défaut (`mise run default`) |

Sont reconnus comme Markdown : `.md`, `.markdown`, `.mdown`, `.mkd`, quelle
que soit la casse. Un autre fichier est refusé, et le document affiché reste.

`maud --version` écrit la version ; la fiche d'aide (Ctrl+H) la montre aussi,
en bas à droite.

Le sélecteur de fichiers est celui du système (portail XDG). Il montre tous les
fichiers et s'intitule « Open File » : gpui ne lui transmet ni filtre ni
titre.

## Lire et se déplacer

| Geste | Effet |
|---|---|
| molette, pavé tactile | défile |
| ↑, ↓ | deux lignes |
| Page↑, Page↓, Maj+Espace, Espace | un écran, moins une ligne |
| Début, Fin | haut, bas du document |
| Maj+←, Maj+→, Maj+molette | fait défiler un tableau trop large (celui sous le pointeur, sinon le premier en vue) |

À chaque mouvement, une fine barre apparaît une seconde sur le bord droit :
elle situe la vue dans le document.

Un tableau trop large pour la colonne répartit d'abord ses colonnes et replie
le texte des cellules ; s'il dépasse encore, il défile, et un dégradé sur un
bord signale ce qui reste à voir. Un bloc de code ou un diagramme trop large
défile de même.

## Table des matières

**Ctrl+T** l'ouvre à gauche ; la colonne de texte se recentre dans la place
restante.

- Un clic sur un titre l'amène en haut de la vue.
- La section courante est marquée.
- Table ouverte, **↑** et **↓** vont au titre précédent, suivant.

## Rechercher

**Ctrl+F** ouvre la recherche en haut à droite de la fenêtre.

- La recherche ignore la casse et les accents (`ecole` trouve « École »), et
  porte aussi sur le code.
- Toutes les occurrences sont surlignées ; le compte `n/m` s'affiche.
- **Entrée**, **Maj+Entrée** : occurrence suivante, précédente, en boucle. La
  vue ne bouge que si l'occurrence est hors de vue ; elle l'amène alors au
  tiers de la hauteur.
- **Échap** ferme la recherche.

## Sélectionner et copier

| Geste | Effet |
|---|---|
| glisser | sélectionne, même en partant d'un lien |
| double-clic | le mot |
| triple-clic | le bloc : titre, paragraphe, cellule |
| Ctrl+A | tout |
| Ctrl+C | copie en texte brut : un item de liste par ligne, les cellules séparées par des tabulations, le LaTeX d'une formule |
| clic du milieu (dans une autre application) | colle la sélection, qui suit la sélection primaire de Linux |
| « Copier » sur un bloc de code (au survol, en haut à droite) | copie sa source exacte, sans numéros de ligne |
| clic sur une image, puis Ctrl+C | copie l'image, comme son bouton « Copier » ; un contour montre l'image désignée. Un clic ailleurs, Ctrl+A, Échap, un changement de document ou de thème la relâchent |
| « Copier » sur une image (au survol, en haut à droite) | copie l'image elle-même, les octets de son fichier, à coller dans un éditeur d'images, un document, un courriel ; une image distante copie son adresse |

La copie d'une image passe par `wl-copy`, de
[wl-clipboard](https://github.com/bugaevc/wl-clipboard) (paquet `wl-clipboard`
sur la plupart des distributions) : gpui, la bibliothèque graphique de Maud, ne
pose que du texte dans le presse-papiers de Wayland. Sans `wl-copy`, le bouton
copie le chemin de l'image en texte, et un message le dit.

## Liens et historique

| Lien | Au clic |
|---|---|
| `https://…`, `http://…`, `mailto:…` | s'ouvre dans l'application du système |
| une URL écrite en clair, ou dans du code inline | idem : c'est un lien |
| `#ancre` | amène le titre en haut de la vue |
| `autre.md`, `autre.md#titre` | ouvre l'autre document à la place, sur son titre s'il est donné |

Le curseur devient une main au survol d'un lien.

Arrêtez la souris sur un lien : une petite étiquette, en bas à gauche de la
page, dit **où il mène** : le site d'abord, puis le reste de l'adresse ; le
titre (`§ Zoom`) ; le fichier ; le texte d'une note de bas de page. `http://`
est montré, `https://` seulement pour un site au nom de fichier
(`https://setup.md`). Un lien qu'un clic ne suit pas dit
pourquoi : « introuvable », « Maud n'ouvre que le Markdown ». L'étiquette passe
à droite quand la souris est dans le coin gauche. Le site montré est celui où
ira le navigateur : pour `https://github.com@example.org`, `example.org`.

**Alt+←** / **Alt+→** (ou Ctrl+←, Ctrl+→, ou les boutons précédent/suivant de
la souris) reviennent au document précédent, suivant, à l'endroit où on le
lisait.

Dès deux documents dans l'historique, chaque changement de document montre un
instant sa place au centre : **2/3** sur le deuxième de trois, compté depuis
le plus ancien. Suivre un lien depuis un document qui en a d'autres devant les
oublie, comme un navigateur. Un seul document ne montre rien.

## Zoom, thème, affichage

| Geste | Effet |
|---|---|
| Ctrl+=, Ctrl++, Ctrl+-, Ctrl+molette | agrandit, réduit le texte et les images par pas de 10 %, de 50 % à 300 % |
| Ctrl+0 | revient à la taille de la configuration |
| Ctrl+I | inverse le thème clair/sombre, pour la session |
| Ctrl+L | le mode lecture, pour la basse vision ; encore, l'aspect ordinaire |
| Ctrl+M | montre ou cache le front matter |
| Ctrl+B | barre de statut : fichier, section, position, zoom, taille, encodage et fins de ligne, mots et temps de lecture, dernière modification |
| Ctrl+H | la fiche des gestes ; Ctrl+H, Échap ou un clic la ferment |
| Ctrl+Q, Ctrl+W | ferme la fenêtre |

Une rafale de zoom s'applique d'un coup, 150 ms après le dernier pas, sous un
voile qui annonce le zoom visé. La table des matières garde sa taille.

Sous GNOME, la fenêtre dessine elle-même ses bords : on la déplace en
glissant depuis le haut, un double-clic l'agrandit, ses bords et ses coins la
redimensionnent.

### Le mode lecture

Ctrl+L compose le document pour la basse vision, et Ctrl+L à nouveau rend
l'aspect ordinaire ; la vue reste sur la même section. Dans ce mode :

- le texte est en **Atkinson Hyperlegible Next** et le code en **Atkinson
  Hyperlegible Mono**, des polices dessinées par le Braille Institute pour
  qu'on ne confonde pas les lettres. Elles viennent avec Maud : rien à
  installer ;
- le texte est plus grand (20 px, ou votre taille si elle l'est déjà plus), les
  lignes plus espacées (1,8) et plus courtes (60 caractères) ;
- rien n'est en italique : l'emphase est en gras ;
- les couleurs sont plus contrastées : 7:1 au moins (WCAG AAA) pour le texte,
  les liens et le code, même sélectionnés ou trouvés par une recherche. En
  thème clair, la page est crème.

Le thème (Ctrl+I) et le zoom marchent comme ailleurs. La section `[reading]`
de la [configuration](#configuration) règle les tailles, et ouvre Maud
directement dans ce mode avec `enabled = true`. La table des matières et la
barre de statut gardent leur taille : `[fonts] toc` et `status`.

## Écrire à côté : le rechargement

Maud surveille le fichier ouvert. Dès qu'il est enregistré, par n'importe quel
éditeur, le document se recharge et la vue reste sur la section qu'elle
montrait. Les images modifiées sont relues aussi. Un fichier momentanément
illisible (enregistrement en cours) laisse le document affiché en place.

Si la modification tombe **hors de la vue** (on écrit plus bas que ce que
Maud montre), la vue y saute, au tiers de la hauteur. Elle ne bouge pas si la
modification est déjà visible, si elle est dispersée (un rechercher-remplacer,
un reformatage), ou si elle touche un front matter caché. La clé
`[layout] follow_edits = false` coupe ce suivi.

Chaque bloc modifié est alors **brièvement surligné**, d'une teinte qui
s'efface en moins d'une seconde : en vue, après le saut, et chacun des blocs
d'une modification dispersée. La clé `[layout] flash_edits = false` coupe ce
surlignement.

L'usage visé : l'éditeur d'un côté, Maud de l'autre.

### Avec Helix

Un raccourci (Espace puis m) ouvre le fichier courant dans Maud, détaché de
Helix ; à ajouter dans `~/.config/helix/config.toml` :

```toml
[keys.normal.space]
m = ":sh setsid -f maud %{buffer_name} >/dev/null 2>&1"
```

Pour un aperçu sans `:w`, l'enregistrement automatique de Helix (à la place
de `auto-save = false` sous `[editor]`) :

```toml
[editor.auto-save]
focus-lost = true
after-delay.enable = true
after-delay.timeout = 1000   # millisecondes
```

Avec le Flatpak, la commande est `flatpak run dev.ikarius.Maud` au lieu de
`maud` :

```toml
[keys.normal.space]
m = ":sh setsid -f flatpak run dev.ikarius.Maud %{buffer_name} >/dev/null 2>&1"
```

### Avec Neovim

Le même raccourci (la touche *leader*, ici Espace, puis m) et le même
aperçu sans `:w`, dans `~/.config/nvim/init.lua` :

```lua
vim.g.mapleader = " "
-- Leader puis m : ouvrir le fichier courant dans Maud, détaché de Neovim.
vim.keymap.set("n", "<leader>m", function()
  vim.fn.jobstart({ "maud", vim.fn.expand("%:p") }, { detach = true })
end, { desc = "Ouvrir dans Maud" })
-- Aperçu sans :w : enregistrer les .md dès qu'ils changent.
vim.api.nvim_create_autocmd({ "InsertLeave", "TextChanged" }, {
  pattern = "*.md",
  command = "silent! update",
})
```

## Ce qui s'affiche

**Markdown GitHub complet** : titres, paragraphes, emphase, gras, barré, code
inline ; listes, listes de tâches ; citations ; alertes `> [!NOTE]`, `[!TIP]`,
`[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]` ; tableaux et leurs alignements ;
blocs de code ; filets ; notes de bas de page ; images locales.

**HTML courant** : `<br>`, `<kbd>`, `<sub>`, `<sup>` ; les commentaires sont
masqués.

**Blocs HTML des README** : `<p>`, `<div>`, `<center>` et `<h1>` à `<h6>`, avec
du texte, `<strong>`, `<em>`, `<code>`, `<a>` et des images. `align="center"`
centre le texte, les titres et les images, y compris le Markdown placé entre
`<div align="center">` et `</div>` ; les listes, les tableaux et le code restent
à gauche. Une image locale prend sa propre ligne, dans sa variante claire ou
sombre (`<picture>`) ; une image distante, comme un badge, laisse son texte
alternatif. Le lien posé autour d'une image locale n'est pas suivi, et un lien
`#ancre` ne vise qu'un titre, pas l'`id` d'une balise. Un bloc qui contient une autre balise (`<details>`, `<table>`…), ou
une balise mal fermée, s'affiche tel qu'écrit : rien n'est caché.

**Taille d'une image sans HTML** : `![Le logo|300](logo.png)` l'affiche à
300 px de large, le ratio gardé ; `|300x200` aussi, la largeur l'emportant.
Ailleurs (GitHub, un autre lecteur), le `|300` reste dans le texte
alternatif, invisible.

**Coffres Obsidian** : un document placé dans un coffre (un dossier parent
contient `.obsidian/`, ou un coffre est nommé dans la configuration) se lit
comme dans Obsidian.

| Écriture | Effet |
|---|---|
| `[[note]]`, `[[note\|libellé]]` | un lien vers la note de ce nom, où qu'elle soit dans le coffre, `.md` facultatif, sans égard à la casse ; plusieurs du même nom : le chemin le plus court |
| `[[dossier/note]]` | le chemin à partir de la racine du coffre |
| `[[note#Un titre]]`, `[[#Un titre]]` | la note, ouverte sur ce titre ; ou ce titre dans le document affiché |
| `![[image.png]]`, `![[image.png\|300]]` | l'image, cherchée dans tout le coffre, à 300 px de large |
| `> [!info] Titre`, `> [!bug]`, `> [!todo]-`… | un encadré, à la couleur de l'alerte GitHub la plus proche, titre écrit ou nom du type ; replié dans Obsidian, ouvert ici |
| `%%commentaire%%`, en ligne ou en bloc | masqué : ni dessiné, ni cherché, ni copié |
| `==surligné==` | surligné, d'une teinte plus douce qu'un résultat de recherche |
| `^id-du-bloc` en fin de paragraphe | masqué |
| `![[rapport.pdf]]`, `![[note]]` | un lien vers le fichier ; une note n'est pas insérée dans une autre, et un clic sur un fichier joint dit que Maud n'ouvre que les notes |

Une note absente se dessine en lien ; un clic dit qu'elle n'existe pas, sans
rien créer. Hors coffre, `[[x]]` reste du texte, comme sur GitHub.

**Front matter** YAML : en tableau en tête du document, ou masqué
(configuration, ou Ctrl+M).

**Code** coloré par tree-sitter : rust, python, go, js/jsx, ts/tsx, bash, fish,
json, toml, yaml, c, c++, sql, html, css, markdown, diff. Les lignes ne sont
pas repliées : un bloc large défile.

**Diagrammes Mermaid** (bloc ```` ```mermaid ````) : flowchart, sequence,
class, state, ER, gantt, pie, mindmap… Rendus en Rust aux couleurs du thème.
Un diagramme invalide garde sa source et dit pourquoi.

**Formules LaTeX** : `$…$` dans le texte, `$$…$$` en bloc, composées par
Typst, sans réseau. Une formule invalide garde sa source.

## Configuration

Le fichier `$XDG_CONFIG_HOME/maud/config.toml`, à défaut
`~/.config/maud/config.toml`. Toutes les clés sont facultatives ; voici leurs
défauts :

```toml
language = "fr"       # fr | en ; absente : celle de l'environnement (LANG), sinon fr

[fonts]
body    = { family = "Inter", size = 16 }
heading = { family = "Inter Display", weight = 650 }
code    = { family = "JetBrains Mono", size = 14, ligatures = true }
toc     = { size = 14 }   # table des matières, en px, sans zoom
status  = { size = 13 }   # barre de statut, en px, sans zoom

[layout]
max_width   = 72      # en caractères de la police du corps
line_height = 1.6
front_matter = "table" # table (en tête du document) | hidden ; Ctrl+M bascule
status_bar  = false   # barre de statut à l'ouverture ; Ctrl+B bascule
follow_edits = true   # au rechargement, aller à la modification hors de vue
flash_edits = true    # au rechargement, surligner brièvement les blocs modifiés

[code]
line_numbers = false

[theme]
mode = "auto"         # auto (suit le système) | light | dark

[reading]             # le mode lecture, pour la basse vision
enabled     = false   # dans ce mode à l'ouverture ; Ctrl+L bascule
body_size   = 20      # en px ; le code suit. Absente : 20, ou les tailles de [fonts] si plus grandes
line_height = 1.8
max_width   = 60      # en caractères

[obsidian]
flavor = "auto"       # auto (Obsidian dans un coffre) | github | obsidian
vaults = []           # coffres sans .obsidian/ : ["~/Documents/obsidian2"]
```

Le fichier est relu dès qu'il change, éditeur ou non, lien symbolique compris
(vers un dépôt de dotfiles, par exemple).

| Cas | Effet |
|---|---|
| fichier absent | les défauts, sans message |
| fichier invalide au lancement | les défauts ; `chemin:ligne:colonne : erreur` |
| fichier devenu invalide pendant la lecture | l'aspect en cours reste ; même message |
| clé inconnue (faute de frappe) | ``clé inconnue `section.clé`, ignorée`` ; le reste s'applique |
| langue inconnue (`language = "de"`) | celle de l'environnement, dite |
| coffre Obsidian absent (`vaults`) | ``coffre Obsidian … introuvable, ignoré`` ; les autres valent |
| valeur non finie (`nan`) ou hors bornes | son défaut ou sa borne, dit ; sous `[reading]`, toujours son défaut |
| police introuvable | la police système de la même catégorie (fontconfig : `monospace` pour le code, `sans-serif` sinon), dite une fois ; un titre sans sa police prend celle du corps |

### Langue

Maud parle français ou anglais : interface, fiche Ctrl+H, barre de statut,
messages, titres des encadrés (« Remarque », « Attention »… ; un titre
écrit dans le document reste tel quel). La clé `language` (en tête du fichier, hors de toute section)
choisit ; sans elle, Maud suit la langue de la session (`LC_ALL`, puis
`LC_MESSAGES`, puis `LANG`) : l'anglais si elle commence par `en`, le
français sinon. Changée dans le fichier, la langue s'applique aussitôt.

## Messages et erreurs

Ce que Maud a à dire (fichier refusé, document ou configuration illisible,
clé ignorée, sélecteur indisponible) s'affiche dans un **bandeau** en bas de
la page, quatre secondes après le dernier message. Les messages vont aussi sur
la sortie d'erreur, préfixés de `maud :`.

Les remplacements de police ne sont dits que sur la sortie d'erreur : lancer
`maud` depuis un terminal pour les lire.

| Situation | Code de sortie |
|---|---|
| fichier donné illisible, absent, dossier, ou pas en UTF-8 | 2, avec un message qui nomme le chemin, sans ouvrir de fenêtre |
| fenêtre fermée normalement | 0 |

## Limites connues

- Linux seulement ; testé sous GNOME (Wayland).
- La largeur des tabulations (4 colonnes) n'est pas réglable : gpui 0.2.2 la
  fixe dans son moteur de texte.
- Le moteur des diagrammes garde une copie des polices mesurées dans
  `~/.cache/mmdr` : après l'installation ou la mise à jour d'une police,
  `rm -r ~/.cache/mmdr`.
- Pas d'icône dans la fenêtre elle-même : l'icône vient du lanceur
  `maud.desktop`.
