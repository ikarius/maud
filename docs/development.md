# Developing Maud

## Building and testing

Two ways, pick one: cargo directly on the machine, or cargo inside a Podman
container that already has everything.

### With cargo, on the machine

You need **Rust 1.92 or later** (required by Typst's dependencies), a C
compiler, `pkg-config` and four development libraries: fontconfig, freetype,
xkbcommon and xkbcommon-x11.

| Distribution | Packages |
|---|---|
| Fedora | `sudo dnf install rust cargo gcc pkgconf-pkg-config fontconfig-devel freetype-devel libxkbcommon-devel libxkbcommon-x11-devel` |
| Debian, Ubuntu | `sudo apt install gcc libc6-dev pkg-config libfontconfig-dev libfreetype-dev libxkbcommon-dev libxkbcommon-x11-dev`, and Rust through [rustup](https://rustup.rs): the distribution's `rustc` is often too old (1.75 on Ubuntu 24.04) |

This list is verified: fresh Fedora 45 and Ubuntu 24.04 systems with only
these packages build Maud and pass the whole suite (`cargo test --locked`).
On older systems, `g++` may be needed too: Ubuntu 22.04's freetype is too old
for `freetype-sys`, which then builds its own.

```sh
cargo build --release                  # target/release/maud
cargo test                             # the whole suite
cargo test -p maud-doc                 # the model only
scripts/install                        # install the built binary
```

### With Podman

`scripts/cargo` runs cargo inside the `maud-build` container, described by the
`Containerfile` (Fedora, the packages above, plus `clippy` and `rustfmt`). The
first call builds the image; the resulting binary runs on the host.

```sh
scripts/cargo build --release          # target/release/maud
scripts/cargo test                     # the whole suite
scripts/cargo test -p maud-doc         # the model only
```

The same steps as [mise](https://mise.jdx.dev) tasks:

| Task | Effect |
|---|---|
| `mise run build` | the optimised build |
| `mise run test` | the whole suite |
| `mise run ci` | the GitHub CI, locally (`scripts/ci`): formatting check, release packaging, then the whole suite |
| `mise run install` | build and install for the current user (binary, launcher, icons) |
| `mise run default` | make Maud the default application for `text/markdown` |
| `mise run samples` | generate heavy documents in `examples/lourd/` (300 KB, 1.5 MB, 6 MB) |
| `maud --demo scripts/demo/scenario.txt <copy of enorme.md>` | play the demo in the window, to record with GNOME's screen recorder (instructions at the top of the scenario) |

To try an installation without touching your own: point `XDG_BIN_HOME` and
`XDG_DATA_HOME` at a throwaway directory. The debug build starts almost as
fast as the optimised one: its dependencies are optimised
(`[profile.dev.package."*"]`).

The suite runs without a display: it uses gpui's test platform (simulated
1920 × 1080 window, simulated clock).

## Releases

Pushing a `vX.Y.Z` tag runs `.github/workflows/release.yml`: it builds on
Ubuntu 22.04 (glibc 2.35, so the binary runs on current distributions),
packages the archive with `scripts/package`, takes the notes from the
`CHANGELOG.md` section of that version (`scripts/release-notes`) and publishes
the release. The version must match `Cargo.toml`, `CHANGELOG.md` must have a
`## [X.Y.Z]` section, and the AppStream entry
(`packaging/flatpak/dev.ikarius.Maud.metainfo.xml`) its `<release>`. `scripts/test-package` checks the packaging on a dummy
binary; `scripts/ci` and the CI run it.

The release also publishes the Flatpak bundle, `maud-X.Y.Z-x86_64.flatpak`,
built by `.github/workflows/flatpak.yml` (`scripts/flatpak` in Flathub's build
image). That workflow also runs, without publishing, on every pull request that
touches the Flatpak or `Cargo.lock`: a release never meets it untested.

## The Flatpak

`packaging/flatpak/` holds the manifest (`dev.ikarius.Maud.yml`), the AppStream
entry (`dev.ikarius.Maud.metainfo.xml`), the offline cargo sources
(`cargo-sources.json`) and the linter exceptions (`lint-exceptions.json`). The
bundle also carries `wl-copy`, built from wl-clipboard's sources (GPL-3.0 or
later, a separate program, its licence in `share/licenses`): an image's copy
button needs it, and `scripts/flatpak` fails without it.

```sh
nice -n 19 scripts/flatpak <version>   # dist/maud-<version>-x86_64.flatpak and its .sha256
flatpak install --user dist/maud-<version>-x86_64.flatpak
```

Locally, the script uses the `org.flatpak.Builder` application
(`flatpak install --user flathub org.flatpak.Builder`) and installs the SDK for
the user. It refuses a version that is not `Cargo.toml`'s or has no
`<release>` in the AppStream entry, then lints the manifest and the built
repository with Flathub's linter. Only the screenshot and icon mirroring checks
are excepted: Flathub's servers do that mirroring, a local build cannot.

The build is offline: every crate of `Cargo.lock` comes from
`cargo-sources.json`. `scripts/flatpak-sources-check` (run by
`scripts/test-package`) fails when they drift apart. After changing
dependencies, regenerate the file with flatpak-builder-tools' generator, which
needs Python with `aiohttp` and `tomlkit`:

```sh
curl -LO https://raw.githubusercontent.com/flatpak/flatpak-builder-tools/master/cargo/flatpak-cargo-generator.py
python3 flatpak-cargo-generator.py Cargo.lock -o packaging/flatpak/cargo-sources.json
```

Under Flatpak, the window's Wayland app id is `FLATPAK_ID` (`dev.ikarius.Maud`),
so that the launcher of that name gives it its icon; elsewhere, `maud`.
A new release adds its `<release>` to the AppStream entry.

## The method: contract first

Every feature or behaviour fix follows the same path:

1. **The contract.** One `Cnn` line in the list of contracts: what Maud
   promises, from the user's point of view, and the **mutation** that must
   make its test fail.
2. **The test**, named after the contract (`fn c86_…`).
3. **The code.**
4. **The mutation proof.** Copy the file, apply the named mutation, check
   that the test fails on the intended assertion, then restore the copy. A
   test that cannot fail proves nothing: a mutation that stays green is fixed
   (the test or the contract), never ignored.
5. **Formatting**: `cargo fmt` (or `scripts/cargo fmt`), configured by
   `rustfmt.toml`; the CI checks it.
6. **The commit**, only on a green suite, in Conventional Commits, in English,
   with the contract in parentheses:
   `fix: keep the view on the section being read (C104)`.

A new shortcut goes into the Ctrl+H sheet (`view/help.rs`) and into both
manuals (`docs/manual.md`, `docs/manuel.fr.md`); the test
`c86_every_binding_is_in_the_help` fails otherwise. A new configuration key
goes into the manuals' TOML block, with its default.

## Code layout

| Path | Role |
|---|---|
| `crates/maud-doc` | the model, without UI: Markdown → blocks and text leaves (`lib.rs`), search and table of contents (`find.rs`), selection, highlighting, Mermaid diagrams, formulas (MiTeX + Typst), SVG rasterization, the reading mode's fonts (`fonts.rs`), interface language (`lang.rs`) |
| `crates/maud/src/main.rs` | the command line |
| `crates/maud/src/view.rs` | the window: rendering, actions, shortcuts (`bind_keys`), links, history, zoom |
| `crates/maud/src/view/page.rs` | the virtualised page: a `gpui::list`, one element per block, a table of estimated then measured heights, jumps |
| `crates/maud/src/view/nav.rs` | keyboard movement, the current section, the position bar |
| `crates/maud/src/view/` | also `frame.rs` (GNOME decorations), `status.rs` (status bar), `help.rs` (Ctrl+H sheet), `link.rs` (where a link leads), `welcome.rs` (start page, Ctrl+O), `tests.rs` |
| `crates/maud/src/config.rs`, `look.rs` | TOML configuration, bounds, palettes |
| `crates/maud/src/pictures.rs` | the cache of rendered diagrams and formulas |
| `patches/xattr-0.2.3` | a one-line fix to a gpui 0.2.2 dependency (`ENOATTR` missing from the libc on Linux) |
| `assets/`, `packaging/` | visual identity, icons, `.desktop` launcher, third-party notices |
| `scripts/` | `cargo` (containerised build), `ci`, `install`, `package`, `flatpak`, `flatpak-sources-check`, `release-notes`, `test-package`, `samples` |

## gpui 0.2.2 pitfalls

`CLAUDE.md` at the root keeps them up to date; the main ones:

- The page only has a layout for the blocks in view. The others do not exist
  for gpui: their position is estimated (`leaf_y`), and
  `TextLayout::bounds()` panics on a text that was never painted.
- Actions bound to a key run before `on_key_down`.
- Under Wayland, `primary_display()` is `None`; GNOME draws no decorations, so
  the window asks for client-side ones.
- A file drop cannot be simulated in tests (`ExternalPaths` is private), nor
  can the file chooser.
- The tests' simulated clock does not advance `SystemTime`.
