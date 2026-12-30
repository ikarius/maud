# Maud manual

*[Version française](manuel.fr.md)*

This manual describes everything Maud can do, gesture by gesture. The
**Ctrl+H** help sheet shows the essentials inside the window.

- [Opening a document](#opening-a-document)
- [Reading and moving around](#reading-and-moving-around)
- [Table of contents](#table-of-contents)
- [Search](#search)
- [Selecting and copying](#selecting-and-copying)
- [Links and history](#links-and-history)
- [Zoom, theme, display](#zoom-theme-display)
- [Writing alongside: reloading](#writing-alongside-reloading)
- [What is displayed](#what-is-displayed)
- [Configuration](#configuration)
- [Messages and errors](#messages-and-errors)
- [Known limitations](#known-limitations)

## Opening a document

| How | Effect |
|---|---|
| `maud file.md` | opens the document |
| `maud a.md b.md c.md` | opens the first; the others wait ahead in the history, Alt+→ opens them in turn. An unreadable file is named on the terminal and left out |
| `maud`, or from the desktop launcher | welcome page, the logo in the middle |
| Ctrl+O | GNOME file chooser; the chosen file replaces the displayed document |
| drop a file on the window | opens it instead; among several, the first Markdown one |
| double-click on a `.md` | opens it, if Maud is the default application (`mise run default`) |

Recognized as Markdown: `.md`, `.markdown`, `.mdown`, `.mkd`, whatever the
case. Any other file is refused, and the displayed document stays.

`maud --version` prints the version; the help sheet (Ctrl+H) also shows it, in
its bottom right corner.

The file chooser is the system one (XDG portal). It shows all files and is
titled "Open File": gpui passes it neither a filter nor a title.

## Reading and moving around

| Gesture | Effect |
|---|---|
| wheel, touchpad | scrolls |
| ↑, ↓ | two lines |
| PgUp, PgDn, Shift+Space, Space | one screen, minus one line |
| Home, End | top, bottom of the document |
| Shift+←, Shift+→, Shift+wheel | scrolls a table that is too wide (the one under the pointer, else the first in view) |

On every movement, a thin bar appears for one second on the right edge: it
shows where the view is in the document.

A table too wide for the column first distributes its columns and wraps the
cell text; if it still overflows, it scrolls, and a fade on one edge shows
that there is more to see. A code block or a diagram that is too wide
scrolls the same way.

## Table of contents

**Ctrl+T** opens it on the left; the text column re-centers in the remaining
space.

- Clicking a heading brings it to the top of the view.
- The current section is marked.
- With the table open, **↑** and **↓** go to the previous, next heading.

## Search

**Ctrl+F** opens the search at the top right of the window.

- The search ignores case and accents (`ecole` finds "École"), and also
  covers code.
- All matches are highlighted; the count `n/m` is shown.
- **Enter**, **Shift+Enter**: next, previous match, wrapping around. The
  view only moves if the match is out of view; it then brings it to a third
  of the height.
- **Esc** closes the search.

## Selecting and copying

| Gesture | Effect |
|---|---|
| drag | selects, even when starting on a link |
| double-click | the word |
| triple-click | the block: heading, paragraph, cell |
| Ctrl+A | everything |
| Ctrl+C | copies as plain text: one list item per line, cells separated by tabs, the LaTeX of a formula |
| middle click (in another application) | pastes the selection, which follows the Linux primary selection |
| "Copy" on a code block (on hover, top right) | copies its exact source, without line numbers |
| click an image, then Ctrl+C | copies the image, as its "Copy" button does; an outline shows the designated image. A click elsewhere, Ctrl+A, Escape, or a change of document or theme releases it |
| "Copy" on an image (on hover, top right) | copies the image itself, its file's bytes, to paste into an image editor, a document, an email; a remote image copies its address |

Copying an image goes through `wl-copy`, from
[wl-clipboard](https://github.com/bugaevc/wl-clipboard) (package
`wl-clipboard` on most distributions): gpui, Maud's toolkit, only puts text on
the Wayland clipboard. Without `wl-copy`, the button copies the image's path
as text, and a message says so.

## Links and history

| Link | On click |
|---|---|
| `https://…`, `http://…`, `mailto:…` | opens in the system application |
| a URL written in plain text, or in inline code | same: it is a link |
| `#anchor` | brings the heading to the top of the view |
| `other.md`, `other.md#heading` | opens the other document instead, at its heading if one is given |

The cursor turns into a hand when hovering over a link.

Rest the mouse on a link and a small label, at the bottom left of the page,
says **where it leads**: the site first, then the rest of the address; the
heading (`§ Zoom`); the file; the text of a footnote. `http://` is shown,
`https://` only for a site named like a file (`https://setup.md`). A link that a click does not follow says why: "not found",
"Maud only opens Markdown". The label is on the right when the mouse is in the
left corner. The site shown is the one the browser goes to: for
`https://github.com@example.org`, `example.org`.

**Alt+←** / **Alt+→** (or Ctrl+←, Ctrl+→, or the mouse back/forward buttons)
go back to the previous, next document, at the place where it was being
read.

With two documents or more in the history, each change of document shows its
place in the centre for a moment: **2/3** on the second of three, counted
from the oldest. Following a link from a document that has others ahead
forgets them, as a browser does. A single document shows nothing.

## Zoom, theme, display

| Gesture | Effect |
|---|---|
| Ctrl+=, Ctrl++, Ctrl+-, Ctrl+wheel | enlarges, shrinks text and images in steps of 10 %, from 50 % to 300 % |
| Ctrl+0 | returns to the configured size |
| Ctrl+I | toggles the light/dark theme, for the session |
| Ctrl+L | the reading mode, for low vision; again, back to the ordinary look |
| Ctrl+M | shows or hides the front matter |
| Ctrl+B | status bar: file, section, position, zoom, size, encoding and line endings, words and reading time, last modification |
| Ctrl+H | the help sheet; Ctrl+H, Esc or a click closes it |
| Ctrl+Q, Ctrl+W | closes the window |

A burst of zoom steps is applied all at once, 150 ms after the last step,
under an overlay that shows the target zoom. The table of contents keeps its
size.

Under GNOME, the window draws its own borders: drag from the top to move it,
double-click to maximize it, drag its edges and corners to resize it.

### The reading mode

Ctrl+L sets the document for low vision, and Ctrl+L again brings back the
ordinary look; the view stays on the same section. In this mode:

- the text is in **Atkinson Hyperlegible Next** and the code in **Atkinson
  Hyperlegible Mono**, fonts drawn by the Braille Institute so that letters are
  not mistaken for one another. They come with Maud: nothing to install;
- the text is larger (20 px, or your own size if it is already larger), the
  lines further apart (1.8) and shorter (60 characters);
- nothing is in italics: emphasis is in bold;
- the colors are more contrasted: 7:1 at least (WCAG AAA) for the text, the
  links and the code, selected or found by a search included. In the light
  theme, the page is cream.

The theme (Ctrl+I) and the zoom work as elsewhere. The `[reading]` section of
the [configuration](#configuration) sets the sizes, and opens Maud directly in
this mode with `enabled = true`. The table of contents and the status bar keep
their sizes: `[fonts] toc` and `status`.

## Writing alongside: reloading

Maud watches the open file. As soon as it is saved, by any editor, the
document reloads and the view stays on the section it was showing. Modified
images are read again too. A file that is briefly unreadable (save in
progress) leaves the displayed document in place.

If the change falls **out of view** (you are writing further down than what
Maud shows), the view jumps to it, at a third of the height. It does not move
if the change is already visible, if it is scattered (a search-and-replace, a
reformat), or if it touches a hidden front matter. The key
`[layout] follow_edits = false` turns this following off.

Each changed block is then **briefly highlighted**, a tint that fades out in
under a second: in view, after the jump, and every one of a scattered change.
The key `[layout] flash_edits = false` turns this highlight off.

The intended use: the editor on one side, Maud on the other.

### With Helix

A shortcut (Space then m) opens the current file in Maud, detached from
Helix; add to `~/.config/helix/config.toml`:

```toml
[keys.normal.space]
m = ":sh setsid -f maud %{buffer_name} >/dev/null 2>&1"
```

For a preview without `:w`, Helix's auto-save (instead of
`auto-save = false` under `[editor]`):

```toml
[editor.auto-save]
focus-lost = true
after-delay.enable = true
after-delay.timeout = 1000   # milliseconds
```

With the Flatpak, the command is `flatpak run dev.ikarius.Maud` instead of
`maud`:

```toml
[keys.normal.space]
m = ":sh setsid -f flatpak run dev.ikarius.Maud %{buffer_name} >/dev/null 2>&1"
```

### With Neovim

The same shortcut (the *leader* key, here Space, then m) and the same
preview without `:w`, in `~/.config/nvim/init.lua`:

```lua
vim.g.mapleader = " "
-- Leader then m: open the current file in Maud, detached from Neovim.
vim.keymap.set("n", "<leader>m", function()
  vim.fn.jobstart({ "maud", vim.fn.expand("%:p") }, { detach = true })
end, { desc = "Open in Maud" })
-- Preview without :w: save .md files as soon as they change.
vim.api.nvim_create_autocmd({ "InsertLeave", "TextChanged" }, {
  pattern = "*.md",
  command = "silent! update",
})
```

## What is displayed

**Full GitHub Markdown**: headings, paragraphs, emphasis, bold, strikethrough,
inline code; lists, task lists; blockquotes; alerts `> [!NOTE]`, `[!TIP]`,
`[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]`; tables and their alignments;
code blocks; horizontal rules; footnotes; local images.

**Common HTML**: `<br>`, `<kbd>`, `<sub>`, `<sup>`; comments are hidden.

**The HTML blocks of READMEs**: `<p>`, `<div>`, `<center>` and `<h1>` to `<h6>`,
with text, `<strong>`, `<em>`, `<code>`, `<a>` and images. `align="center"`
centres the text, the headings and the images, including the Markdown between
`<div align="center">` and `</div>`; lists, tables and code stay on the left. A
local image has a line of its own, in its light or dark variant (`<picture>`); a
remote one, such as a badge, leaves its alt text. The link around a local image is not followed, and an
`#anchor` link only leads to a heading, not to the `id` of a tag. A block with any
other tag
(`<details>`, `<table>`…), or one that is not closed, is shown as written:
nothing is hidden.

**Image size without HTML**: `![The logo|300](logo.png)` shows it 300 px
wide, its ratio kept; `|300x200` too, the width winning. Elsewhere (GitHub,
another reader), the `|300` stays in the alt text, unseen.

**Obsidian vaults**: a document in a vault (a parent folder holds
`.obsidian/`, or the configuration names the vault) reads as in Obsidian.

| Writing | Effect |
|---|---|
| `[[note]]`, `[[note\|label]]` | a link to the note of that name, wherever it is in the vault, `.md` optional, case ignored; several of that name: the shortest path |
| `[[folder/note]]` | the path from the vault's root |
| `[[note#A heading]]`, `[[#A heading]]` | the note, opened at that heading; or that heading in the displayed document |
| `![[image.png]]`, `![[image.png\|300]]` | the image, looked for in the whole vault, 300 px wide |
| `> [!info] Title`, `> [!bug]`, `> [!todo]-`… | a callout, in the colour of the nearest GitHub alert, with its written title or its type's name; folded in Obsidian, open here |
| `%%comment%%`, inline or as a block | hidden: not drawn, searched or copied |
| `==highlighted==` | highlighted, in a softer shade than a search match |
| `^block-id` at the end of a paragraph | hidden |
| `![[report.pdf]]`, `![[note]]` | a link to the file; a note is not inserted in another, and a click on an attachment says Maud opens only notes |

A missing note is drawn as a link; a click says it does not exist, and creates
nothing. Outside a vault, `[[x]]` stays text, as on GitHub.

**YAML front matter**: as a table at the top of the document, or hidden
(configuration, or Ctrl+M).

**Code** highlighted by tree-sitter: rust, python, go, js/jsx, ts/tsx, bash,
fish, json, toml, yaml, c, c++, sql, html, css, markdown, diff. Lines are not
wrapped: a wide block scrolls.

**Mermaid diagrams** (```` ```mermaid ```` block): flowchart, sequence,
class, state, ER, gantt, pie, mindmap… Rendered in Rust in the theme's
colors. An invalid diagram keeps its source and says why.

**LaTeX formulas**: `$…$` in text, `$$…$$` as a block, typeset by Typst,
without network. An invalid formula keeps its source.

## Configuration

The file `$XDG_CONFIG_HOME/maud/config.toml`, or else
`~/.config/maud/config.toml`. All keys are optional; here are their
defaults:

```toml
language = "en"       # fr | en; absent: the environment's (LANG), else fr

[fonts]
body    = { family = "Inter", size = 16 }
heading = { family = "Inter Display", weight = 650 }
code    = { family = "JetBrains Mono", size = 14, ligatures = true }
toc     = { size = 14 }   # table of contents, in px, without zoom
status  = { size = 13 }   # status bar, in px, without zoom

[layout]
max_width   = 72      # in characters of the body font
line_height = 1.6
front_matter = "table" # table (at the top of the document) | hidden; Ctrl+M toggles
status_bar  = false   # status bar when opening; Ctrl+B toggles
follow_edits = true   # on reload, go to the change if out of view
flash_edits = true    # on reload, briefly highlight the changed blocks

[code]
line_numbers = false

[theme]
mode = "auto"         # auto (follows the system) | light | dark

[reading]             # the reading mode, for low vision
enabled     = false   # in this mode when opening; Ctrl+L toggles
body_size   = 20      # in px; the code follows. Absent: 20, or [fonts] sizes if larger
line_height = 1.8
max_width   = 60      # in characters

[obsidian]
flavor = "auto"       # auto (Obsidian's in a vault) | github | obsidian
vaults = []           # vaults without .obsidian/: ["~/Documents/obsidian2"]
```

The file is read again as soon as it changes, whether from an editor or not,
symbolic links included (to a dotfiles repository, for example).

| Case | Effect |
|---|---|
| file missing | the defaults, without a message |
| file invalid at launch | the defaults; `path:line:column: error` |
| file becomes invalid while reading | the current look stays; same message |
| unknown key (typo) | ``unknown key `section.key`, ignored``; the rest applies |
| unknown language (`language = "de"`) | the environment's, stated |
| missing Obsidian vault (`vaults`) | ``Obsidian vault … not found, ignored``; the others apply |
| non-finite value (`nan`) or out of bounds | its default or its bound, stated; under `[reading]`, always its default |
| font not found | the system font of the same category (fontconfig: `monospace` for code, `sans-serif` otherwise), stated once; a heading without its font takes the body font |

### Language

Maud speaks French or English: interface, Ctrl+H help sheet, status bar,
messages, alert titles ("Note", "Warning"…; a title written in the document
stays as is). The `language` key (at the top of the file, outside any
section) chooses; without it, Maud follows the session language (`LC_ALL`,
then `LC_MESSAGES`, then `LANG`): English if it starts with `en`, French
otherwise. Changed in the file, the language applies immediately.

## Messages and errors

What Maud has to say (file refused, document or configuration unreadable,
key ignored, file chooser unavailable) is shown in a **banner** at the bottom
of the page, for four seconds after the last message. Messages also go to
standard error, prefixed with `maud:`.

Font substitutions are only reported on standard error: launch `maud` from a
terminal to read them.

| Situation | Exit code |
|---|---|
| given file unreadable, missing, a directory, or not UTF-8 | 2, with a message naming the path, without opening a window |
| window closed normally | 0 |

## Known limitations

- Linux only; tested under GNOME (Wayland).
- The tab width (4 columns) cannot be changed: gpui 0.2.2 fixes it in its
  text engine.
- The diagram engine keeps a copy of the measured fonts in
  `~/.cache/mmdr`: after installing or updating a font,
  `rm -r ~/.cache/mmdr`.
- No icon in the window itself: the icon comes from the `maud.desktop`
  launcher.
