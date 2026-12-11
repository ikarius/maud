# Contributing to Maud

Thank you for your interest. Maud is a small project with one maintainer;
issues and pull requests are welcome, in English or in French.

The code, its comments, the development documents and the commit messages
are in English. The interface and the user documents (README, manual) exist in
English and French: a change to one language goes into the other too.

## Building and testing

Everything you need is in the [README](README.md#install) (packages per
distribution, Rust 1.92 or later) and in
[`docs/development.md`](docs/development.md). In short:

```sh
cargo test               # the whole suite, runs without a display
cargo fmt --all          # formatting, set by rustfmt.toml
scripts/ci               # what the CI runs: formatting check, then the suite
```

`scripts/ci` runs inside a Podman container; without Podman, run
`cargo fmt --all --check` and `cargo test --locked` instead. A pull request
is only merged when the CI is green.

## The method: contract first

Every feature or behaviour fix follows the same path:

1. **The contract.** One sentence stating what Maud promises, from the
   user's point of view, and the **mutation**: what you would break in the
   code to make its test fail. Put it in the issue or the pull request
   description; the maintainer gives it its number (`Cnn`).
2. **The test**, named after the contract (`fn c86_…`).
3. **The code.**
4. **The mutation proof.** Apply the mutation, check that the test fails on
   the intended assertion, then restore the code. A test that cannot fail
   proves nothing: if the mutation stays green, fix the test or the
   contract.
5. **Formatting and CI**: `cargo fmt --all`, then `scripts/ci`.

A few rules that tests enforce or that keep the documents honest:

- A new keyboard shortcut goes into the Ctrl+H sheet (`view/help.rs`, table
  `HELP`) and into both manuals (`docs/manual.md`, `docs/manuel.fr.md`); the test
  `c86_every_binding_is_in_the_help` fails otherwise.
- A new configuration key goes into the manual's TOML block, with its
  default.
- User-facing text exists in both French and English.

## Commits

[Conventional Commits](https://www.conventionalcommits.org), with the
contract in parentheses, written in English:
`fix: keep the view on the section being read (C104)`.

## Platform

Maud targets Linux (GNOME, Wayland) only. Changes for other platforms are
out of scope for now.
