# Plan: Move to the latest `tuinix` and drop `mame`

## Goal

`Cargo.toml` lists neither `mame` nor any other first-party dependency beyond
`tuinix`, and the tree, the legend, the preview pane, the key-binding config,
and the external-command view are all drawn by mamediff's own code on top of
the latest `tuinix`.

Concretely, when this plan is finished:

- `Cargo.toml`'s `[dependencies]` is `noargs`, `nojson`, and `tuinix` (the
  `tuinix` line matching the latest release, today `0.8.1`, which is what
  [kk](https://github.com/sile/kk/blob/main/Cargo.toml) uses).
- `src/canvas.rs` renders into `tuinix::Frame` directly; the
  `mame::terminal::UnicodeTerminalFrame` conversion in `Canvas::into_frame`
  is gone, as are `mame::terminal::char_cols` and `mame::terminal::str_cols`
  in favour of `tuinix`'s equivalents.
- `src/app.rs` drives the terminal through the `tuinix` 0.8 API (`Frame`,
  `Style`, `Position`, `Size`, `Input`/input decoding) rather than through
  `mame`'s wrappers, and the frame loop, the resize handling, and
  `poll_event` keep their current behaviour.
- The binding config still loads from `configs/default.jsonc` and
  `MAMEDIFF_CONFIG_FILE`, and `sile.jsonc` still parses; no binding,
  trigger, label, or legend label changes meaning.
- `execute-command` still shows the executing/stdout/stderr panes, now painted
  by mamediff; the command runs only after the "executing" frame is drawn.
- The legend is drawn with
  [kk](https://github.com/sile/kk)'s approach: rows are whole strings (border
  stroke, chord, label) in legend order with the bottom border last, the
  frame's top-right corner holds the box, nothing is painted when the box
  does not fit whole, and the box is painted into a frame of its own before
  being pasted in so the gaps are blank (see
  [kk's `render_legend`](https://github.com/sile/kk/blob/main/src/render.rs)).
- The legend keeps mamediff's live list: which bindings are applicable to the
  current cursor decides what is shown, and the per-binding label still comes
  from the config file -- only the drawing and the box layout come from `kk`.
  The legend's border is written with plain characters, not box-drawing
  glyphs, so a row string is the same text in the source and on screen.
- `cargo test` passes against `tuinix` 0.8, including the frame-snapshot tests
  that today assert on the rendered frame.

This plan assumes [20261203-plan-replace-orfail-with-a-local-error](../closed/20261203-plan-replace-orfail-with-a-local-error.md)
lands first or in parallel: the new code in this plan returns the local
`Result` and raises errors with `?` and `From`, not with `orfail`'s helpers.

## Steps

- [ ] Inventory what `mame` provides today -- `action::Binding`,
      `BindingConfig`, `BindingContextName`, `command::ExternalCommand`,
      `legend::Legend`, `preview::TextPreview`/`TextPreviewPane`,
      `terminal::UnicodeTerminalFrame`/`char_cols`/`str_cols` -- and write the
      list with the file and line of each use into `## Notes`, so the
      replacement can be ordered by risk rather than by module order.
- [ ] Bump `tuinix` to 0.8 in `Cargo.toml` and fix the mechanical breakages
      (`TerminalSize`/`TerminalPosition`/`TerminalStyle` names,
      `Frame`/`Style`/`Position`/`Size`, the terminal driver and input
      decoder), leaving `mame` in place for the parts not yet replaced, so
      the crate compiles at every step.
- [ ] Replace `canvas.rs`'s `into_frame` with a direct `tuinix::Frame` writer:
      each `FrameLine`'s tokens become styled runs written at the same row and
      column, `Token::cols` uses `tuinix`'s column function, and the
      control-character escaping in `Token::with_style` and the "…" padding
      in `split_prefix_off` keep their behaviour.
- [ ] Move the key-binding config into mamediff: parse `configs/default.jsonc`
      and the user's file with `nojson`, hold `Binding { label, triggers,
      action, context }` and `BindingConfig<Action>` (initial context, setup
      action, `get_bindings`), and keep the `{"env!": ..., "default": ...}`
      form that `default.jsonc` uses for `hide`.
- [ ] Move the trigger matching into mamediff: map `tuinix::Input` to the
      chord strings the config uses (`"q"`, `"C-c"`, `"<ESCAPE>"`,
      `"<UP>"`, `"<TAB>"`, …), and keep the "first matching binding in list
      order" rule that `src/app.rs` relies on.
- [ ] Move `ExternalCommand` (the `execute-command` action's payload) into
      mamediff, keeping its JSON shape in the config file -- the command
      line, its expansion, and its `output()` -- and confirm `sile.jsonc`
      still loads.
- [ ] Replace the preview pane: a mamediff painter that fills a
      `tuinix::Frame` with a titled box of text, used for the "executing"
      frame and the stdout/stderr panes, keeping the current flow in
      `src/app.rs::execute_command` (draw first, run second, reload on
      success, paint both outputs).
- [ ] Rewrite the legend on
      [kk](https://github.com/sile/kk)'s approach: `LegendWidget` produces the
      row strings (mamediff's live, applicability-filtered list) plus the
      bottom border, a `legend_size`/`full_legend_size` pair decides from the
      frame size whether the box fits whole, and `render_legend` paints it
      into a frame of its own and pastes it into the top-right corner. The
      border is plain characters, not box-drawing glyphs.
- [ ] Drop `mame` from `Cargo.toml`, run `cargo build --all-targets` and
      `cargo test` to find leftovers, and add the frame tests that pin the
      legend's corner placement and its nothing-when-it-does-not-fit rule.
- [ ] Run `cargo package --list` and `cargo run` in a scratch Git repository
      as the last check: the startup frame, the legend toggle (`H`), a
      stage/discard round trip, and `execute-command` each behave as before.

## Notes

- The dependency situation is two problems, not one. `mame` is a crate
  mamediff cannot keep (it is a UI framework whose only consumer here is
  mamediff itself), while `tuinix` stays and must be current. Bumping
  `tuinix` under an old `mame` is the risky part: `mame` 0.3 is pinned to
  `tuinix` 0.3, so the bump and the replacement of the `mame` types that the
  bump breaks (`UnicodeTerminalFrame`, the `Terminal*` names, the event API)
  have to land together even though the plan orders them as steps.
- Among the pieces taken from `mame`, the legend and the preview pane are the
  only two that draw a box; the binding config and the trigger matching are
  pure data and parsing. That split is why the config can be moved first
  (it is testable on its own) and the drawing last (it needs the frame API
  settled).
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
- The step most likely to get stuck is the preview pane:
  [kk](https://github.com/sile/kk) has no such
  pane, so there is no model to follow, and the "draw the executing frame
  before running the command" ordering in `src/app.rs` is behaviour that
  must survive the rewrite.
- If the plan turns out too big, the step to cut is the preview pane (step
  7): the `tuinix` bump, the config, the trigger matching, and the legend
  stand on their own, and the command view can be kept on its current
  implementation until its own item replaces it.
