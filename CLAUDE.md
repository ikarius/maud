# Maud

Native Markdown reader in Rust on GPUI 0.2.2 (Linux, GNOME Wayland), with no
web technology. **Everything in the repository is in English**: code,
comments, development documents, commit messages. Two exceptions, kept in
step with their English counterparts: the interface (French and English
variants) and the user documents (`README.fr.md`, `docs/manuel.fr.md`).

## Where things are

| Path | Role |
|---|---|
| `crates/maud-doc` | the model: Markdown → blocks and leaves (`lib.rs`), the HTML blocks of READMEs (`html.rs`), search and table of contents (`find.rs`), selection, highlighting, Mermaid diagrams, maths (MiTeX + Typst), the reading mode's fonts (`fonts.rs`), interface language (`lang.rs`) |
| `crates/maud/src/view.rs` | the window: rendering, actions, shortcuts (`bind_keys`), links, history, zoom |
| `crates/maud/src/view/` | `frame.rs` (GNOME decorations), `status.rs` (status bar), `help.rs` (Ctrl+H sheet), `link.rs` (where a link leads), `laid.rs` (a laid-out text and its alignment), `welcome.rs` (start page without a file, Ctrl+O chooser), `tests.rs` |
| `crates/maud/src/config.rs`, `look.rs` | TOML configuration, bounds and palette |
| `assets/`, `packaging/` | visual identity and launcher (final files, do not redraw them) |
| `README.md`, `README.fr.md`, `docs/` | the showcase, the user manual (`manual.md`, `manuel.fr.md`), the development guide (`development.md`) |
| `scripts/` | `cargo` (containerised build), `ci`, `install`, `package`, `release-notes`, `test-package`, `samples` |

## Building and testing

Always through `scripts/cargo` (cargo in the `maud-build` podman container),
**throttled**: the machine is in use meanwhile.

```sh
nice -n 19 scripts/cargo test -q -j 4 -- --test-threads=4
nice -n 19 scripts/cargo build --release -q -j 4
```

One compilation at a time, subagents included. `mise run install` builds and
installs for the user; to try it without touching their installation, point
`XDG_BIN_HOME` and `XDG_DATA_HOME` at a throwaway directory.
`mise run <task> --dry-run` **runs** the task (the option goes to the task).

## Working

- **Contract first**: every feature or behaviour fix adds its `Cnn` line to
  the list of contracts, with its mutation, before the code. The test carries
  the number (`fn c86_…`).
- **Every test is seen failing**: copy the file, apply the named mutation,
  build and check the failure *on the intended assertion*, restore **with
  `cp`**, never with git. A green mutation is fixed (test or contract), never
  ignored.
- **A new shortcut goes into the Ctrl+H sheet** (`view/help.rs`, table
  `HELP`) and into both manuals (`docs/manual.md`, `docs/manuel.fr.md`). The
  test `c86_every_binding_is_in_the_help` fails otherwise.
- A new configuration key goes into the manuals' TOML block, with its
  default.
- User-facing text exists in French and English; the README and the manual
  are kept in step in both languages.
- **Format before committing**: `scripts/cargo fmt --all` (settings in
  `rustfmt.toml`); the CI fails on `cargo fmt --check`.
- **Before proposing a change**: `scripts/ci` (or `mise run ci`), the GitHub
  CI replayed locally; it must be green.
- Commit only on green, stage files by name, message in Conventional Commits
  **in English**, with the contract in parentheses
  (`fix: keep the view on the section being read (C104)`).

## gpui 0.2.2 pitfalls

- The page is a `gpui::list` (`view/page.rs`): only the blocks in view have a
  layout. Those gpui measures for the overdraw margin are built without being
  painted, and their `TextLayout::bounds()` panics. While painting, filter on
  `built.painted` (as `rects` does); `leaf_y` and `layouts` are only safe
  after `end_page`, the frame's first deferred callback. A test that reads a
  leaf first brings it into view.
- `TextLayout` aligns a text when painting it, but its `index_for_position` and
  `position_for_index` count from the left edge: go through `Laid`
  (`view/laid.rs`), which corrects them (C189). It also misplaces the
  backgrounds and underlines of an aligned text: `take_marks` takes them out of
  the runs, and Maud paints them (C193).
- `debug_bounds` is never cleared between frames: prove an element's absence
  by an effect (a state, a `None` layout), not by vanished bounds.
- Bound actions run before `on_key_down`.
- `TextLayout::bounds()` panics before layout: whatever reads leaf positions
  runs after drawing (`cx.defer_in`).
- Under Wayland, `primary_display()` is `None` (go through `cx.displays()`);
  GNOME draws no decorations: the window asks for `Client` ones.
- The vertical wheel scrolls an element that only scrolls along x, unless
  `restrict_scroll_to_axis`.
- `ExternalPaths` is private: a file drop cannot be simulated in tests.
- No blur and no window icon; the icon comes from the `.desktop` named after
  the `app_id` (`maud`).
- The tests' simulated clock does not advance `SystemTime`.
