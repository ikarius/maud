# Changelog

All notable changes to Maud are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Fixed

- In the centred and right-aligned columns of a table, a link is followed where
  it is shown, the mouse selects the characters it points at, and a formula is
  drawn in its place.
- In those columns too, the background of a selection, of code or of a search
  match no longer vanishes when it reaches the end of a line.
- An entity-relationship diagram no longer loses words, nor hides how many of an
  entity a relation takes. Each attribute has one row, with its type, name, keys
  and comment; the signs at both ends of a relation are drawn outside the
  entities, clear of its label, and a relation goes around the entities it does
  not join. The title of the diagram is shown.

## [0.5.0] - 2026-12-28

### Added

- A reading mode for low vision, toggled by Ctrl+L: the document in Atkinson
  Hyperlegible Next and Mono, which come with Maud, larger, with more space
  between lines, no italics, and text, links and code at a contrast of 7:1 or
  more. The `[reading]` section of the configuration sets it, and opens Maud in
  it.
- Rest the mouse on a link, and a small label at the bottom of the page says
  where it leads, or why a click would not follow it.

### Fixed

- A configuration reloaded with only another `line_height` or code size lays
  the page out again: scrolling no longer relies on the previous heights.

## [0.4.0] - 2026-12-14

### Added

- `maud a.md b.md c.md` opens the first document, the others waiting ahead in
  the history (Alt+→). With two documents or more, each change of document
  shows its place, "2/3", for a moment.
- A click on an image designates it, with an outline; Ctrl+C then copies the
  image, as its "Copy" button does.
- Obsidian vaults: in a vault (a `.obsidian/` folder above, or
  `[obsidian] vaults` in the configuration), `[[note]]` links to the note of
  that name anywhere in the vault, `[[note#Heading]]` to its heading, and
  `![[image.png|300]]` shows the vault's image 300 px wide. Elsewhere,
  nothing changes.
- `![alt|300](image.png)` sets an image's width without HTML.
- In a vault, too: Obsidian's callouts (`> [!info]`, `> [!bug]`…), hidden
  `%%comments%%` and `^block-ids`, and `==highlighted==` text.

## [0.3.0] - 2026-12-13

### Added

- A Flatpak bundle, `maud-<version>-x86_64.flatpak`, on each release
  (`dev.ikarius.Maud`). It carries `wl-copy`, so that copying an image works
  there too.
- A "Copy" button on images, on hover: the image itself goes to the
  clipboard, through `wl-copy` (wl-clipboard), and a remote image's address
  as text.

## [0.2.0] - 2026-12-12

### Added

- `maud --version`, and the version in the bottom right corner of the Ctrl+H
  help sheet.
- On reload, the changed blocks are briefly highlighted
  (`[layout] flash_edits`).

### Changed

- The launcher's description is in English, with a French translation.
- Demo scenarios use English commands: `keys`, `type`, `repeat`, `replace`,
  `end`; the former French ones are refused.

## [0.1.0] - 2026-12-11

First public release. Maud reads GitHub Markdown in a native Linux window:

- GitHub Markdown: tables, task lists, alerts, footnotes, local images,
  common HTML, YAML front matter;
- code highlighted by tree-sitter in 18 languages;
- Mermaid diagrams and LaTeX formulas, rendered offline;
- table of contents, search, zoom, status bar, back/forward history;
- live reload on save, configuration reloaded on the fly;
- interface in French and English.
