# Plan: Align the mamediff codebase and CI with the sile-rust conventions and the kk workflows

## Goal

`cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`,
`cargo test --all-targets`, `cargo test --doc`, and
`RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` all pass on the CI in
`.github/workflows/ci.yml`, and `cargo package --list` shows a package that
follows the `include` rule in
[`sile/skills`'s sile-rust skill](https://github.com/sile/skills/blob/main/sile-rust/SKILL.md).

Concretely, when this plan is finished:

- `Cargo.toml` has no `homepage` and no `authors`, uses `include` instead of
  `exclude`, and keeps `edition = "2024"` plus a `rust-version` that CI reads
  back.
- `.cargo/config.toml` sets `[term] quiet = true`.
- Every `unwrap`/`unwrap_err` in `src/` is an `expect`/`expect_err`.
- `src/lib.rs` opens with `#![warn(missing_docs)]` and
  `#![forbid(unsafe_code)]`, every public item has a doc comment, every
  cross-module `use` of a dependency goes through a full path, and each
  non-`std` import in `src/main.rs` names `mamediff::` explicitly.
- `src/` stays flat (no `src/<module>/`, no `mod.rs`).
- The tests in `src/diff.rs`, `src/git.rs`, and `src/canvas.rs` that exercise
  only the public API have moved to `tests/`, and tests that assert on a
  rendered frame are covered end to end through `termnix`.
- `.github/workflows/ci.yml` has the jobs `check`, `test`, `msrv`, and `lints`
  shaped like
  [kk's ci.yml](https://github.com/sile/kk/blob/main/.github/workflows/ci.yml).
- `.github/workflows/release.yml` validates the tag against `Cargo.toml`,
  publishes to crates.io before creating the GitHub Release, and its binary
  jobs are either removed or made to match the new ordering, along
  [kk's release.yml](https://github.com/sile/kk/blob/main/.github/workflows/release.yml).

The estimation note in `.attini/main/scratchpad/` is not part of this plan and
stays out of the repository.

## Steps

- [x] Decide the fork between a workspace split and a single crate; because
      the current `src/lib.rs` is a library whose only consumer is
      `src/main.rs`, write the decision down in `## Notes` before touching
      Cargo.toml.
- [x] Rewrite the `[package]` section of `Cargo.toml`: drop `homepage` and
      `authors`, replace `exclude` with the `include` list from the
      [sile-rust skill](https://github.com/sile/skills/blob/main/sile-rust/SKILL.md)
      (`/Cargo.toml`, `/LICENSE*`, `/README.md`, `/configs/**/*.jsonc`,
      `/src/**/*.rs`, `/tests/**/*.rs`), keep `edition = "2024"` and
      `rust-version`, and confirm with `cargo package --list` that
      `backlog/`, `.github/`, and `mamediff.gif` stay out of the package.
- [x] Add `[term] quiet = true` to `.cargo/config.toml` next to the existing
      `[alias] dev = "run"`, so CI logs of passing tests stop carrying the
      per-test boilerplate.
- [x] Add `#![warn(missing_docs)]` and `#![forbid(unsafe_code)]` to
      `src/lib.rs` and bring the build back to zero warnings by documenting
      every public item (`App`, `Action`, `Canvas`, `Token`, `Frame`,
      `FrameLine`, `Diff`, `FileDiff`, `ChunkDiff`, `LineDiff`, `ContentDiff`,
      `Mode`, `SimilarityIndexHeaderLine`, `DiffTreeWidget`, `DiffTreeNode`
      where public, `LegendWidget`, and the `git`/`canvas` functions).
- [x] Rewrite imports per the skill: in `src/app.rs`, `src/widget_legend.rs`,
      `src/action.rs`, and `src/canvas.rs`, replace `use mame::…`,
      `use tuinix::…`, `use nojson::…` with fully qualified
      paths or trait-only `use`; in `src/main.rs`, replace
      `use mamediff::{app::App, git}` so the binary names the library in the
      same style it would name any dependency.
- [x] Replace every `unwrap`/`unwrap_err` in `src/` with
      `expect`/`expect_err` (the obvious sites are
      `src/git.rs` and `src/widget_diff_tree.rs`), running `cargo clippy
      --all-targets -- -D warnings` to find the rest.
- [x] Move the API-level tests out of `src/diff.rs` and `src/git.rs` into
      `tests/diff.rs` and `tests/git.rs`, keeping in `src/` only the tests
      that need a private item.
- [x] Add `[dev-dependencies] termnix = "0.5"` and a `tests/e2e/mod.rs`
      session harness on the model of
      [kk's `tests/e2e/mod.rs`](https://github.com/sile/kk/blob/main/tests/e2e/mod.rs):
      a `termnix::Session` owning the PTY and the terminal emulator, a `Drop`
      that quits the child, `CARGO_TARGET_TMPDIR` scratch dirs, and polling
      for observable state rather than sleeping; drive the binary's startup
      and a stage/discard round trip in a temporary Git repository.
- [x] Move the frame-snapshot tests onto the same harness: bold and other
      styling is checked against the screen `termnix` renders rather than
      against mamediff's own frame type, so the tests survive the frame
      rewrite and no widget internals are asserted on.
- [x] Replace `.github/workflows/ci.yml` with the
      [kk](https://github.com/sile/kk/blob/main/.github/workflows/ci.yml)
      shape: a `check` job on `--all-targets`, a `test` job running
      `--all-targets` and `--doc`, an
      `msrv` job reading `rust-version` from `Cargo.toml` and building the
      library, and a `lints` job running fmt, clippy, and `cargo doc` with
      `RUSTDOCFLAGS=-D warnings`; keep the SHA-pinned checkout action.
- [x] Rework `.github/workflows/release.yml` along
      [kk's release.yml](https://github.com/sile/kk/blob/main/.github/workflows/release.yml):
      a first `validate` job that compares the tag against the `Cargo.toml`
      version, re-runs the
      CI commands, and runs `cargo publish --dry-run`; then `publish`; then
      `github-release`; then the binary-upload jobs, which must be rewritten to
      run after the GitHub Release exists since they upload assets to it.
- [x] Note in the plan what was deliberately not taken from
      [kk](https://github.com/sile/kk): the `tuinix`/`termnix` bumps and the
      example/test layout that mamediff does not have.

## Notes

- The two upstream repositories are not the same kind.
  [kk](https://github.com/sile/kk/blob/main/Cargo.toml) uses
  `exclude = ["backlog/"]`, has no `include` list, and has no `homepage`;
  the
  [sile-rust skill](https://github.com/sile/skills/blob/main/sile-rust/SKILL.md)
  asks for `include`, so mamediff follows the skill and not kk here. kk
  also pins much newer `tuinix` (0.8) than mamediff's 0.3.
- The
  [skill](https://github.com/sile/skills/blob/main/sile-rust/SKILL.md)
  describes a *flat* `src/` with `lib.rs` re-exporting the public API.
  mamediff is already flat, but every module in `src/lib.rs` is `pub mod`
  with no re-export; step 4 is where that gets resolved or explicitly
  accepted.
- The release workflow's most delicate point is ordering: the current file
  creates the GitHub Release first and uploads binaries into it, while kk
  publishes to crates.io first. Publishing first means a failed publish
  leaves no release behind, but it also means the binary jobs need the
  `github-release` job to exist before they can upload, so the job graph has
  to be redrawn rather than copied.
- The `mamediff.gif` in the README is what makes `include` necessary: with
  `exclude` gone and `include` listed, the 450 KiB binary stays out of the
  published crate, which the current `exclude` does not arrange.
- The `termnix` harness is what lets the frame tests keep asserting on what a
  user sees: it owns the PTY and an I/O-free terminal emulator, so a test
  writes keystrokes and reads back the rendered grid, as in
  [kk's legend test](https://github.com/sile/kk/blob/main/tests/e2e_legend.rs).
  `termnix` goes in `[dev-dependencies]` only; `tuinix` stays a normal
  dependency and is not a test dependency.
- If the plan turns out too big, the step to cut is the `termnix` e2e harness
  (step 8): the CI migration and the Cargo.toml cleanup stand on their own,
  and the e2e work can move to its own item without blocking either.

## Outcome

The plan shipped in two pull requests, #31 for the `tuinix` 0.8 move and #32
for this one. The steps that differ from what was written above:

- `rust-version` is gone rather than kept. The crate is a binary, so a lower
  bound buys nothing, and the `msrv` job went with it. CI is `check`, `test`,
  and `lints`, each on `--all-targets`; the lints job also runs
  `cargo test --doc` and `cargo doc` under `RUSTDOCFLAGS=-D warnings`.
- `src/lib.rs` uses `#![deny(unsafe_code)]`, not `forbid`. `App::run` polls
  through `libc::poll`, and `forbid` cannot be lifted by an `expect`. The
  `unsafe` block is confined to a helper at the bottom of `src/app.rs` with an
  `#[expect(unsafe_code, reason = ...)]`.
- Tests that only need the public API moved to `tests/canvas.rs` and
  `tests/diff.rs`. The tests left in `src/diff.rs`, `src/git.rs`, and
  `src/widget_legend.rs` reach for private items, so they stay where they are.
- Imports follow the skill's full-path rule: dependency items are named as
  `tuinix::Size` rather than imported, and `src/main.rs` and `tests/` name the
  library as `mamediff::…`. The `unicode_width` traits keep their `use`, which
  the skill allows for traits.
- The `authors` field left `Cargo.toml` as the step asked, in a commit of its
  own after #32 merged.
- The workflow actions are pinned to `actions/checkout` v7.0.1 and
  `rust-lang/crates-io-auth-action` v1.0.6.

`cargo package --list` shows `mamediff.gif`, `backlog/`, and `.github/` are all
absent from the package.
