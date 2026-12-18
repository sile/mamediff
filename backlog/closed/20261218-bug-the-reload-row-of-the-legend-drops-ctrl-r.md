# Bug: the reload row of the legend drops `[C-r]`

## Summary

The legend is the list of keys, and one row of it now lists only one of the two
keys its command is bound to. `R` and `C-r` both reload, and the row they share
reads `(R)eload`, so the control key is in the binding table and shown to
nobody. A reader who does not want to reach for the shift key never finds out
that there is one.

The smallest input is starting the program at all.

## Reproduction

In a repository with any change:

```shell
$ mamediff
```

Read the row under `(q)uit [ESC,C-c]`. It is the reload's, and no part of it
names `C-r`.

## Observed behavior

`src/action.rs` binds the reload to both keys:

```rust
Binding {
    label: Some("(R)eload        "),
    triggers: &[key(tuinix::KeyCode::Char('R')), ctrl('r')],
    action: Action::Reload,
},
```

The `label` is what the legend draws and the `triggers` are what the table
resolves, and here the two disagree: the row is bound to two keys and written
as one.

## Expected behavior

The contract is the one
[20261209-rfc-reload-the-diffs-on-a-key](../closed/20261209-rfc-reload-the-diffs-on-a-key.md)
settles ("the legend has a row, since the reload is not discoverable from any
other row"): the row is the reload's, and it lists both of its triggers. The
RFC writes the row out:

```rust
label: Some("(R)eload        [C-r]"),
```

and says how it is written: `R` marked in the brackets and `C-r` after it, in
the order the `q` row uses, so that the key a reader learns first is the
marked one. `C-r` is lowercase the way every other control key in the table
is (`C-c`, `C-l`, `C-p`, `C-n`, `C-b`, `C-f`).

## Notes

- The RFC's label pads the row to the column the other labels end at and
  puts the chord after the padding, which is longer than the table allows:
  `(R)eload        [C-r]` is 21 columns while every other row is 16, so the
  box would grow five columns and its right edge would stop lining up.
  What the RFC is asking for is the row written the width the other rows are
  -- the row is padded to the column the labels end at, and the chord sits at
  the end of it:

  ```
  (q)uit [ESC,C-c]
  (R)eload   [C-r]
  (r)ecenter [C-l]
  (↑)      [k,C-p]
  (t)oggle   [TAB]
  ```

  `(R)eload` is 8 columns, so the label is padded with three spaces to 11 and
  `[C-r]` closes the row at 16, the same width as `(q)uit [ESC,C-c]`. The box's
  width does not change.
- That `[C-r]` then sits at column 11, next to the `[C-l]` of `(r)ecenter` and
  the `[TAB]` of `(t)oggle`, and not at the 7 and 9 of the rows above it,
  which is the column each of those rows already has: the chords of the
  movement rows are at 9 because the arrows take two columns, and `(q)uit`
  puts its 8-column chord at 7. A row whose label is written to end at 11 and
  whose chord fills 11..16 is the shape the table already has, not a new
  alignment to decide.
- The `every_labelled_row_is_listed` test in `src/widget_legend.rs` cannot
  see this. It builds its expectation from the labels, so it asks whether the
  legend draws what the table says, not whether the table says what the
  triggers are. A check that closes this hole compares the two: a row with
  more than one trigger names each of them.
- The e2e legend tests read the `q` row and the `D` row and never the reload's,
  so nothing goes red. `tests/e2e_reload.rs` presses both keys and checks what
  they do, not what the legend says about them.

## Outcome

Fixed in `bf9ab83`, merged as `164e1d3` (pull request
[#40](https://github.com/sile/mamediff/pull/40)).

The reload row's label is now `(R)eload   [C-r]`: `(R)eload` padded with three
spaces to 11 columns, `[C-r]` closing the row at 16, the width `(q)uit
[ESC,C-c]` already has. The legend's box does not change shape, and the RFC's
label, which put the chord after the padding and was 21 columns, was not
taken.

The hole the notes name is closed from both sides.
`every_trigger_is_named_in_its_label` in `tests/bindings.rs` walks every
binding and fails when a trigger is not written in its row's label -- the label
is what the legend draws and the triggers are what the table resolves, and this
is the first thing that compares them. `the_reload_row_lists_both_of_its_keys`
in `tests/e2e_legend.rs` reads the row off the screen and checks that it names
`C-r` and is the width the `(q)uit` row is.

