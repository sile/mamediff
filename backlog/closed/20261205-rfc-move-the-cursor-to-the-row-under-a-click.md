# RFC: Move the cursor to the row a click lands on, and toggle it if the cursor is already there

## Summary

A left click on a row of the diff tree moves the cursor to that row; a left
click on the row the cursor is already on does what `TAB` does and toggles
it. Nothing else about a click changes anything: a click outside the frame,
a click on the legend, and every other mouse event -- release, drag, motion,
the right and middle buttons -- are dropped where they are received.

The wheel already turned mouse reporting on
([20261203-rfc-add-mouse-support-starting-with-wheel-scroll](../closed/20261203-rfc-add-mouse-support-starting-with-wheel-scroll.md)),
so the reports are arriving and only the press is being ignored. This RFC
decides what the one event worth acting on does.

## Motivation

The wheel scrolls the view, but pointing at a file is still a matter of
finding it with `j` or `C-n`: to open the file four rows down the screen, the
reader presses a key four times and then presses `TAB`. Every other program
in the terminal that draws a tree lets the pointer choose the row, and a
reader who has just scrolled with the wheel has their hand on the mouse that
is already there.

The second half is what the click buys that a plain "select" does not: on a
file the reader is already on, a click opens it, which is the one thing a
reader does with a file almost as often as reading it. Taken together the two
halves are the usual "double-click opens" without the double-click: the
first click selects, the second toggles, and a reader who wanted a row merely
selected can click once and stop.

## Design

One new arm of the `Mouse` input in `App`, beside the two wheel arms:

```rust
MouseInputKind::Press(MouseButton::Left) => self.click(mouse.position)?,
```

`App::click` turns the terminal position into a tree row and acts on it:

1. **Is the click in the frame?** `Canvas::frame_row_range()` and the frame's
   left edge are the test. A position outside them returns without drawing,
   so a click on the legend -- which hangs over the frame's top-right corner,
   not below it -- or on a border is not a click on a row.
2. **Which row is it?** The tree row is `mouse.position.row` minus the first
   row of the frame. That is the offset `Canvas::new` is handed when the tree
   is drawn: the canvas walks the tree's rows as content rows and subtracts
   `frame_row_offset` to land on the terminal, so the subtraction is made
   once, against the same number, rather than in each widget.
3. **Is the cursor already there?** `DiffTreeWidget::cursor_row()` is the
   cursor's tree row; equal to the row under the click means `toggle()`.
4. **Otherwise move there.** A cursor that the click puts on a row in the
   middle of a chunk is put back on the row that starts that level, with the
   `cursor_to_level_start` the wheel already uses: the cursor is a node, and a
   node is one of the rows that starts a level, never a line inside one.

Nothing is added to the binding table: a click is not a key, for the reason
the wheel is not (the legend lists the keys, and the wheel row was removed
when it turned out the legend has no place for one). The toggle is the
`ToggleExpand` action's own code path, so `can_toggle` still decides whether
it does anything -- a click on a file that has no chunks to open, or on the
root, is as inert as `TAB` there.

A click that moves the cursor redraws the same way a `MoveDown` does; a click
that toggles goes through `handle_action(Action::ToggleExpand)`, so the
reload and the redraw it carries are the ones a key press gets.

Out of scope, and left to a later item: the right button, clicks that drag, a
click on a chunk's line, and scrolling a region other than the tree.

## Alternatives

**A click always toggles.** It is one rule instead of two and it is what a
tree widget often does. It is rejected because it makes a click unable to
select: to open the fifth file the reader would have to click the row to the
left of it, which is a click that toggles something they did not mean.

**A click only moves the cursor, and a double click toggles.** This is the
file manager's convention and it separates selecting from acting cleanly. It
is rejected because it needs a timer and a click count to tell the two apart,
and a timer is state the event loop does not have: the second half of a
single click would arrive after an arbitrary delay, and every click would
have to wait to know whether it was one. The "already there" test needs
nothing but the cursor's row.

**Arrow keys to column zero, like the tree row test.** Using the position's
column to decide whether the press is on the level indicator rather than on
the text would let the same row mean "expand" at one column and "select" at
another. It is rejected as a rule that is hard to discover and that the
reader has to be told; the "already there" rule is visible from the screen,
because the cursor is drawn on the row.

## Open questions

- **Does a click on the cursor's row while it is on a chunk toggle the
  chunk?** The expected answer is yes: the chunk is a node the cursor can be
  on, and toggling it does what `TAB` does. The chunk's own rows are several
  tree rows, and all of them put the cursor on the chunk, so a click on any
  line of a chunk toggles it on the second click -- which is the behavior
  wanted, since a chunk is read as one block.
- **Does a click on a file that a stage just collapsed still land on the
  file?** The click acts on the rows as drawn at the moment of the press, so
  yes; what the row means after the reload is the same question a key press
  has after `s`, and is answered the same way.
- **Should a click on the scrollbar-free right edge of a row select too?**
  Yes: the whole row the tree draws is the click's target, and the frame's
  right edge is the diff's, so only the legend's corner is excluded.

## Outcome

Accepted, and implemented by pull request
[#34](https://github.com/sile/mamediff/pull/34): `App::click` is one more arm
of the `Mouse` input, and a press on the row the cursor is on goes through
`handle_action(Action::ToggleExpand)` so `can_toggle` still decides it.

The design's second step was wrong while it was built. **The tree row under a
click is not the terminal row minus the frame's first row.** The canvas draws
tree row `n` at terminal row `n - frame_row_start`, so the row under the
pointer is the terminal row *plus* `frame_row_start`; the subtraction as
written made a click land on a row a frame's height too near the top, which
only shows once the frame has scrolled. It was fixed in `8b350b4`, with
`a_click_names_the_row_it_covers_after_the_frame_scroll` scrolling a notch and
clicking terminal row 10.

The open questions above were settled as expected: a click on any line of a
chunk puts the cursor on the chunk and the second click toggles it, a click
acts on the rows as drawn at the moment of the press, and the whole row the
tree draws is the target, with only the legend's corner excluded.
