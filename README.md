<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/maud-wordmark-light.svg">
    <img src="assets/logo/maud-wordmark.svg" alt="maud" height="96">
  </picture>
</p>

<p align="center">
  <strong>A native, minimalist Markdown reader for the Linux desktop.</strong><br>
  Not an editor: write in Helix or Neovim, read in Maud.
</p>

<p align="center">
  <strong>English</strong> · <a href="README.fr.md">Français</a>
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#use">Use</a> ·
  <a href="#configure">Configure</a> ·
  <a href="docs/manual.md">Manual</a>
</p>

<p align="center">
  <img src="docs/images/minimal.png" alt="Maud showing a document, light theme on one side of a diagonal, dark theme on the other" width="720"><br>
  <em>Minimal mode: the document, nothing else (light and dark themes).</em>
</p>

---

Maud opens a `.md` file and shows it as a carefully typeset document: readable
typography, highlighted code, diagrams, formulas, light or dark theme. It
reloads the file as soon as it is saved: write in your editor, read in Maud,
side by side.

Written in Rust on [GPUI](https://docs.rs/gpui), the UI engine of the Zed
editor: rendering runs on the GPU, and only the visible part of the document is
laid out. A 6 MB document opens in a fraction of a second and scrolls smoothly.

The interface speaks English and French.

## Minimalist by design

No browser, no Electron, no menus, no toolbar, no sidebar, no tabs. By
default the window holds the document and nothing else: the table of contents
(Ctrl+T) and the status bar (Ctrl+B) only show up when asked for. Everything
is done from the keyboard, and the configuration file is optional.

<p align="center">
  <img src="docs/images/complet.png" alt="Maud with its table of contents on the left and its status bar at the bottom, light and dark themes split diagonally" width="720"><br>
  <em>On demand: the table of contents (Ctrl+T) and the status bar (Ctrl+B).</em>
</p>

## Not an editor

Maud only displays. It has no editing mode and never will: it is meant to sit
next to your editor.

Maud was born from a modal editor workflow: write in
[Helix](https://helix-editor.com) or [Neovim](https://neovim.io), with Maud
open beside it. One key opens the current file in Maud, every save redraws it,
and when the change is out of sight, the view jumps to it.

Helix, in `~/.config/helix/config.toml` (Space then m):

```toml
[keys.normal.space]
m = ":sh setsid -f maud %{buffer_name} >/dev/null 2>&1"
```

Neovim, in `~/.config/nvim/init.lua` (leader then m):

```lua
vim.keymap.set("n", "<leader>m", function()
  vim.fn.jobstart({ "maud", vim.fn.expand("%:p") }, { detach = true })
end, { desc = "Open in Maud" })
```

To see the result without `:w`, let the editor save on its own: the
[manual](docs/manual.md#writing-alongside-reloading) has both
settings.

## What it does

| | |
|---|---|
| **All of GitHub Markdown** | headings, emphasis, lists and task lists, quotes, alerts (`> [!NOTE]`…), aligned tables, footnotes, rules, local images (copied in one click), common HTML (`<kbd>`, `<sub>`, `<sup>`, `<br>`, light/dark `<picture>`, centred headers with links and images), YAML front matter |
| **Code** | tree-sitter highlighting for 18 languages, byte-exact copy in one click, optional line numbers |
| **Mermaid diagrams** | flowcharts, sequences, classes, states, entities, Gantt, pie charts, mind maps… rendered in Rust, in the theme's colours, without a browser |
| **Formulas** | LaTeX (`$…$`, `$$…$$`) typeset by Typst, offline, on the text baseline |
| **Reading** | table of contents that follows the current section, case- and accent-insensitive search, zoom from 50 % to 300 %, status bar (words, reading time, position) |
| **Navigation** | internal links and links between `.md` files, back/forward history, keyboard scrolling, wide tables that scroll |
| **Live** | reload on every save, the view staying on the section being read; configuration reloaded on the fly |
| **Desktop** | GNOME decorations drawn by the window, theme that follows the system, double-click on a `.md`, file drop, Ctrl+O |

## Install

### From a release

Download `maud-<version>-x86_64-linux.tar.gz` from the
[releases](https://github.com/ikarius/maud/releases), then:

```sh
sha256sum -c maud-<version>-x86_64-linux.tar.gz.sha256
tar -xzf maud-<version>-x86_64-linux.tar.gz
maud-<version>-x86_64-linux/install
```

`install` puts `maud` in `~/.local/bin`, with its launcher and icons (details
below). The binary runs on distributions with glibc 2.35 or later (Ubuntu
22.04, Debian 12, Fedora 36 and newer) and needs libxcb, xkbcommon and a
Vulkan driver, all present on a standard desktop.

### As a Flatpak

Each release also carries `maud-<version>-x86_64.flatpak` and its `.sha256`:

```sh
sha256sum -c maud-<version>-x86_64.flatpak.sha256
flatpak install --user maud-<version>-x86_64.flatpak
flatpak run dev.ikarius.Maud notes.md
```

Its runtime (freedesktop 26.08) comes from Flathub: without it, `flatpak
install` offers to add Flathub. The Flatpak reads your home folder, read-only
(a document's images, its links to other documents), and your
`~/.config/maud/config.toml`. From a terminal or
an editor, the command is `flatpak run dev.ikarius.Maud`; an alias keeps the
short name (`alias maud='flatpak run dev.ikarius.Maud'`).

### From source

Maud is built from source with Rust 1.92 or later and four development
libraries (fontconfig, freetype, xkbcommon, xkbcommon-x11):

| Distribution | Packages |
|---|---|
| Fedora | `sudo dnf install rust cargo gcc pkgconf-pkg-config fontconfig-devel freetype-devel libxkbcommon-devel libxkbcommon-x11-devel` |
| Debian, Ubuntu | `sudo apt install gcc libc6-dev pkg-config libfontconfig-dev libfreetype-dev libxkbcommon-dev libxkbcommon-x11-dev`, and Rust through [rustup](https://rustup.rs): the distribution's `rustc` is often too old (1.75 on Ubuntu 24.04) |

```sh
cargo build --release
target/release/maud README.md
```

Without installing anything on the machine, the same build runs in a Podman
container: `scripts/cargo build --release` (the image is built on first use;
the resulting binary runs on the host).

To install for the current user: `scripts/install` once the binary is built,
or with [mise](https://mise.jdx.dev) (after `mise trust`):

```sh
mise run install   # optimised build, desktop launcher and icons
mise run default   # make Maud the default application for .md files
```

`install` puts `maud` in `$XDG_BIN_HOME` (default `~/.local/bin`), its
launcher and icons in `$XDG_DATA_HOME` (default `~/.local/share`): Maud then
shows up among the applications and in "Open With". After updating the
repository, run `mise run install` again. To go back to the previous
application for `.md` files: `xdg-mime default <previous>.desktop text/markdown`.

Linux only, tested on GNOME (Wayland).

## Use

```sh
maud notes.md         # open the document
maud a.md b.md c.md   # the first; Alt+→ goes to the next, "2/3" shows where
maud                  # start page: Ctrl+O, or drop a file
maud --version        # the version, also shown by the Ctrl+H sheet
```

The essential keys; the full sheet opens with **Ctrl+H**:

| Key | Action |
|---|---|
| Ctrl+O, or drop a `.md` | open a document |
| Ctrl+T | table of contents |
| Ctrl+F, Enter, Esc | search, next match, close |
| ↑ ↓, Space, Page↑ Page↓, Home End | scroll |
| Ctrl+= Ctrl+- Ctrl+0, Ctrl+wheel | zoom |
| Alt+← Alt+→ | previous, next document |
| Ctrl+I | switch light/dark theme |
| Ctrl+L | reading mode for low vision: highly legible font, larger, high contrast |
| Ctrl+B | status bar |

To see everything at once, [`examples/complet.md`](examples/complet.md)
exercises every construct and says, section by section, what you should see
(in French).

## Configure

Optional: `~/.config/maud/config.toml` (or `$XDG_CONFIG_HOME/maud/`). Every
key has a default, and the file is reloaded as soon as it changes.

```toml
language = "en"       # fr | en; absent: the session's language

[fonts]
body    = { family = "Inter", size = 16 }
heading = { family = "Inter Display", weight = 650 }
code    = { family = "JetBrains Mono", size = 14, ligatures = true }

[layout]
max_width   = 72      # in characters
line_height = 1.6

[theme]
mode = "auto"         # auto | light | dark
```

Every key, and what happens when one is wrong: the
[manual](docs/manual.md#configuration).

## The project

Maud started as a personal tool, developed with one simple rule: every
behaviour is first written down as a **contract**, proven by a test that was
seen to fail by breaking the code on purpose. More than 250 tests guard it.

| Document | Content |
|---|---|
| [`docs/manual.md`](docs/manual.md) | the user manual ([French](docs/manuel.fr.md)) |
| [`docs/development.md`](docs/development.md) | building, testing, releases, the method, code layout |
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | how to contribute: contract first, mutation proof, CI |
| [`CHANGELOG.md`](CHANGELOG.md) | changes from one version to the next |
| [`assets/`](assets/) | logo, icons and visual identity |

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at
your option. The bundled MiTeX files (`crates/maud-doc/assets/mitex/`), the
Atkinson Hyperlegible Next and Mono fonts (`crates/maud-doc/assets/fonts/`, SIL
OFL 1.1, Braille Institute) and the `xattr` patch (`patches/xattr-0.2.3/`) keep
their own license, included next to them. The logo, icons and visual identity (`assets/`) are licensed under
[CC BY-SA 4.0](assets/LICENSE).
