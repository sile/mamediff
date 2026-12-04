# Plan: Move to the latest `tuinix` and drop `mame`

## Goal

`Cargo.toml` lists neither `mame` nor any other first-party dependency beyond
`tuinix`, and the tree and the legend are drawn by mamediff's own code on top
of the latest `tuinix`.

Concretely, when this plan is finished:

- `Cargo.toml`'s `[dependencies]` is `noargs` and `tuinix` (the `tuinix`
  line matching the latest release, today `0.8.1`, which is what
  [kk](https://github.com/sile/kk/blob/main/Cargo.toml) uses).
- `src/canvas.rs` renders into `tuinix::Frame` directly; the
  `mame::terminal::UnicodeTerminalFrame` conversion in `Canvas::into_frame`
  is gone, as are `mame::terminal::char_cols` and `mame::terminal::str_cols`
  in favour of `tuinix`'s equivalents.
- `src/app.rs` drives the terminal through the `tuinix` 0.8 API (`Frame`,
  `Style`, `Position`, `Size`, `Input`/input decoding) rather than through
  `mame`'s wrappers, and the frame loop, the resize handling, and
  `poll_event` keep their current behaviour.
- No binding, trigger, label, or legend label changes meaning. The table in
  `src/action.rs` is the whole of the bindings, and `--hide-legend` the
  whole of the settings, since the config file was removed before this plan
  started.
- The legend is drawn with
  [kk](https://github.com/sile/kk)'s approach: rows are whole strings (border
  stroke, chord, label) in legend order with the bottom border last, the
  frame's top-right corner holds the box, nothing is painted when the box
  does not fit whole, and the box is painted into a frame of its own before
  being pasted in so the gaps are blank (see
  [kk's `render_legend`](https://github.com/sile/kk/blob/main/src/render.rs)).
- The legend keeps mamediff's live list: which bindings are applicable to the
  current cursor decides what is shown, and the per-binding label still comes
  from the table in `src/action.rs` -- only the drawing and the box layout
  come from `kk`. The legend's border is written with plain characters, not
  box-drawing glyphs, so a row string is the same text in the source and on
  screen.
- `cargo test` passes against `tuinix` 0.8, including the frame-snapshot tests
  that today assert on the rendered frame.

This plan assumes [20261203-plan-replace-orfail-with-a-local-error](../closed/20261203-plan-replace-orfail-with-a-local-error.md)
lands first or in parallel: the new code in this plan returns the local
`Result` and raises errors with `?` and `From`, not with `orfail`'s helpers.

The steps that ported the key-binding config and the preview pane are gone,
because
[20261203-rfc-simplify-the-config-file-format](../closed/20261203-rfc-simplify-the-config-file-format.md)
deleted what they would have ported.

## Steps

- [x] Inventory what `mame` provides today -- `legend::Legend` and
      `terminal::UnicodeTerminalFrame`/`char_cols`/`str_cols` -- and write the
      list with the file and line of each use into `## Notes`, so the
      replacement can be ordered by risk rather than by module order.
- [x] Bump `tuinix` to 0.8 in `Cargo.toml` and fix the mechanical breakages
      (`TerminalSize`/`TerminalPosition`/`TerminalStyle` names,
      `Frame`/`Style`/`Position`/`Size`, the terminal driver and input
      decoder), leaving `mame` in place for the parts not yet replaced, so
      the crate compiles at every step.
- [x] Replace `canvas.rs`'s `into_frame` with a direct `tuinix::Frame` writer:
      each `FrameLine`'s tokens become styled runs written at the same row and
      column, `Token::cols` uses `tuinix`'s column function, and the
      control-character escaping in `Token::with_style` and the "…" padding
      in `split_prefix_off` keep their behaviour.
- [x] Rewrite the legend on
      [kk](https://github.com/sile/kk)'s approach: `LegendWidget` produces the
      row strings (mamediff's live, applicability-filtered list) plus the
      bottom border, a `legend_size`/`full_legend_size` pair decides from the
      frame size whether the box fits whole, and `render_legend` paints it
      into a frame of its own and pastes it into the top-right corner. The
      border is plain characters, not box-drawing glyphs.
- [x] Drop `mame` from `Cargo.toml`, run `cargo build --all-targets` and
      `cargo test` to find leftovers, and add the frame tests that pin the
      legend's corner placement and its nothing-when-it-does-not-fit rule.
- [x] Run `cargo package --list` and `cargo run` in a scratch Git repository
      as the last check: the startup frame, the legend toggle (`H`), and a
      stage/discard round trip each behave as before.

## Notes

- The dependency situation is two problems, not one. `mame` is a crate
  mamediff cannot keep (it is a UI framework whose only consumer here is
  mamediff itself), while `tuinix` stays and must be current. Bumping
  `tuinix` under an old `mame` is the risky part: `mame` 0.3 is pinned to
  `tuinix` 0.3, so the bump and the replacement of the `mame` types that the
  bump breaks (`UnicodeTerminalFrame`, the `Terminal*` names, the event API)
  have to land together even though the plan orders them as steps.
- Of the pieces taken from `mame`, the legend is the only one that draws a
  box, and it is the one that needs the frame API settled before it can be
  rewritten. The config and the trigger matching were the pure data and
  parsing this plan used to order first; the config removal took them, so the
  legend and the frame are what is left.
- [kk](https://github.com/sile/kk) is the model for the legend, not a source
  to copy: kk's rows are
  hard-coded constants with no applicability filter and no per-binding
  highlight, so mamediff keeps its own row generation and takes kk's layout
  rules -- corner placement, whole-box-or-nothing, paint into a frame of its
  own before pasting. kk's `legend_size`/`full_legend_size` pair is the part
  worth lifting as-is, since the "does it fit" comparison is exactly what
  mamediff needs when the terminal is short.
- `tuinix` 0.8 is not purely additive over 0.3: the `Terminal*`-prefixed
  names in `src/app.rs`, `src/canvas.rs`, `src/widget_diff_tree.rs`, and
  `src/widget_legend.rs` are the first thing the compiler will complain
  about, and `src/app.rs`'s `poll_event(&[], &[], None)` is the call to
  check against 0.8's input API before anything else is designed.
- The step most likely to get stuck is the legend rewrite: the box has to
  land in the same corner and keep the same live, applicability-filtered
  rows while the frame type under it changes, and
  [kk](https://github.com/sile/kk)'s layout rules are lifted without its
  hard-coded rows.
- If the plan turns out too big, the step to cut is the legend rewrite:
  `mame::legend::Legend` can stay until its own item replaces it, since the
  `tuinix` bump and the frame writer stand on their own.

## Outcome

Done in `5998adc` (the merge of the branch's commits `aeb9237`,
`187dd56`, `2893102`, `4c28c22`, `eea3378`, and `2920ddf`). `mame` is gone
from `Cargo.toml` and `Cargo.lock`, and `src/canvas.rs` writes into
`tuinix::Frame` directly, so `into_frame` and the `mame` column functions
have no successor to convert to.

The shape differs from the Goal in five places.

- The dependency list is longer than `noargs` and `tuinix`. `tuinix` 0.8
  hands the event loop to the caller, so `src/app.rs` polls the input and
  resize descriptors itself and has `libc` for the `poll` call; and 0.8 has
  no column measurement, `Char::new(ch, width, style)` taking the width from
  the caller, so `unicode-width` is a direct dependency and `char_cols` and
  `str_cols` in `src/canvas.rs` are thin wrappers over it rather than over
  `mame`.
- The legend is mamediff's own, but not the two-frame paste the Goal
  describes. `LegendWidget` produces whole row strings with the bottom
  border last and sizes them against the frame, as the plan asked; the box
  is then drawn onto the diff's own `Canvas` at the frame's top-right corner
  rather than into a second frame, since the canvas already clips to the
  frame and the second frame only cost a copy.
- The corner placement and the toggle are checked against the real binary
  behind a PTY, in `tests/e2e_legend.rs`, not against the frame type, which
  is the shape the next plan's e2e step asks for anyway.
- The legend's box is drawn with box-drawing characters, not the plain
  strokes the Goal named: `┌`/`│`/`└`/`─` on screen, and the tests find the
  box by the bottom border.
- `rust-version` is not kept. The crate is a binary with one consumer, so
  the field had nothing to promise, and it went rather than being pinned to
  what `tuinix` 0.8 wants.

Two dependencies were dropped on the way that the plan did not name: `mame`
as planned, and `tempfile`, whose two uses in the tests became `mktemp -d`
and a scratch directory under `CARGO_TARGET_TMPDIR`.
