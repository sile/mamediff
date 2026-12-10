# Bug: a click is dropped once the screen has scrolled, and near the end of a short tree

## Summary

`App::click` decides whether a click is on a row of the diff by comparing a
terminal row against a range of tree rows. The two are counted from different
origins, so the test passes only while the frame has not scrolled, and it also
stops passing before the tree's own last row is reached once the tree is
shorter than the screen. A click that the test rejects returns before the
cursor moves, so the program looks like it ignored the click.

The smallest input is a diff of one file long enough to fill the screen, the
cursor on the file's last line, and a click on any other row: the click does
nothing. A terminal 36 rows tall shows it at once, and so does any terminal
once a wheel notch has scrolled the view.

## Reproduction

In a repository with one modified file whose diff is long enough to fill the
screen, in a terminal 36 rows tall:

```shell
$ git init . && cp ~/src/long.rs a.rs
$ git add . && git commit -m init
$ printf '\n// one more line\n' >> a.rs
$ mamediff
```

Press `j` until the cursor is on the last line of the file's chunk -- which
puts the last rows of the diff at the bottom of the screen -- and left click
the row of the file's header. The cursor stays where it was. The same click
on the same row works before the cursor is walked down there.

## Observed behavior

`App::click` starts with two tests, and both are comparing the wrong pair of
numbers:

```rust
let frame = Canvas::new(self.frame_row_start, self.terminal.size());
if !frame.frame_row_range().contains(&position.row) {
    return Ok(false);
}

let row = position.row + self.frame_row_start;
if row >= self.tree.rows() {
    return Ok(false);
}
```

`Canvas::frame_row_range()` is a range of *tree* rows -- it is
`frame_row_start .. frame_row_start + rows`, the rows the widget walks as
content rows -- while `position.row` is a *terminal* row, 0-indexed from the
top of the screen. The first test therefore asks whether a terminal row falls
inside a range of tree rows, which is only the same range while
`frame_row_start` is `0`: once the view has scrolled, the bottom
`frame_row_start` rows of the screen are rejected before the second test can
turn them into anything.

The second test then compares a tree row against `rows()`, which is the
tree's height, not the screen's. That is the right number for the row it was
just converted into -- a tree row past the tree's last row is not a row the
tree draws -- but the code in front of it was written as if the range being
tested were the screen's, so the two tests read as one test written twice.

The comment above the two tests explains the conversion correctly -- "the
tree row under the pointer is the terminal row it landed on plus the row the
frame starts at" -- so the arithmetic that follows the comment is right and
the guard in front of it is what is wrong.

## Expected behavior

The contract is the one
[20261205-rfc-move-the-cursor-to-the-row-under-a-click](../closed/20261205-rfc-move-the-cursor-to-the-row-under-a-click.md)
settled: a left press on a row the tree draws moves the cursor to that row,
and a left press on the row the cursor is already on toggles it. A press that
does not land on a row the tree draws -- a blank row below the tree, a position
the terminal does not have -- still does nothing.

That means two tests, in this order:

1. **Is the position on the screen?** `position.row < self.terminal.size().rows`.
   A position outside the screen is not a row of anything; a terminal that
   resized under a queued event can report one.
2. **Is the tree row it names one the tree draws?** `position.row +
   self.frame_row_start < self.tree.rows()`, which is the conversion the code
   already makes, tested against the number it belongs to.

A screen row is 0-indexed and so is a tree row, and the two must not be mixed:
row `0` of the screen is a row of the tree as long as the tree has one, and
row `rows() - 1` of the tree is on the screen only while the frame holds it.
Neither test needs `Canvas`.

The frame's offset is then added exactly once, as it is today. A canvas built
here only to ask for a range that is not the one being tested is how the two
got confused, so the tests are made against the numbers themselves.

A click on the legend's corner is still a click on the tree's row underneath
it, which is what the closed RFC decided ("the whole row the tree draws is the
target, with only the legend's corner excluded" -- excluded from the
*drawing*, not from the target). Nothing about the wheel changes.

## Notes

The fix is small and the risk is in the tests, not in the arithmetic: once
the guard is `position.row < rows`, a click anywhere on the screen with the
frame scrolled will move the cursor, which is the behavior wanted and is
worth an end-to-end case so it does not regress again -- the previous RFC's
own test, `a_click_names_the_row_it_covers_after_the_frame_scroll`,
checks the conversion but not this guard, which is why the bug survived it.

The row a click names is worth a pure function of its own -- the position,
the terminal's size, the frame's offset and the tree's height -- so its cases
can be tested without a terminal. The end-to-end case is then the one that
needs the binary: a click on the top row of the screen after three notches,
which is tree row 9 and was dropped before the fix.

The second half of the fix is the one that is easy to get wrong twice. Once
the height test no longer drops the screen's lower rows, the *tree's* end is
the only thing left to stop a click on a blank row, and it does stop it as
long as it is compared as `>=` against `rows()` and not `>`. A tree shorter
than the screen is the case that exercises it, and the repository in
`a_click_below_the_tree_changes_nothing` is exactly that, so its click on a
row of the tree before the one below it is what proves the two are told
apart.

### Where the guard came from

The guard is not a mistake made once in `App::click`; it is a line that
survived a move and a fix, and that history is why the closed RFC is right
about the bug it found and wrong about the one it left.

- `7966a5a` ("Update canvas test and fix bugs") wrote
  `if !self.frame_row_range().contains(&position.col)` in what became
  `Canvas::draw_at`: a copy of the row test with `col` in it, so it compared a
  column against a range of rows and let a row through.
- `aeb9237` (the move to tuinix 0.8) renamed the call and made it
  `contains(&position.row)` -- the right field, the wrong framework: a
  terminal row tested against a range of tree rows. `draw_at` subtracts
  `frame_row_offset` immediately after, which is where the terminal row turns
  into a frame row; the guard sits on the other side of that conversion.
- `44cf52e` copied the guard into `App::click`, along with
  `position.row - frame_row_start`, which is the same confusion with the sign
  it would have had if the position were a tree row.
- `8b350b4` fixed the sign -- `44cf52e`'s subtraction became an addition -- and
  wrote `a_click_names_the_row_it_covers_after_the_frame_scroll`. The guard
  was not touched, because the commit and the RFC's `## Outcome` tell the
  story of a *conversion* that faced the wrong way: inside that story the
  guard reads as "is it on screen?", which is a sound step to take before a
  conversion. That it tests against a different unit's range is a second,
  independent defect, so a green test on the conversion closed the item.

### What `Canvas` has to do with it

The same line is still in `Canvas::draw_at` and `Canvas::put_char`, and both
are right there, but for a reason that does not make `App::click`'s copy
right. Every caller draws through the *drawing cursor*, and `Canvas::new`
documents that cursor as a row of the content, not of the terminal: `render_if_need` adds a skipped node's height to
it, so on a scrolled frame the cursor starts at `frame_row_start` and only
rises from there. Testing that row against `frame_row_range()` is therefore
testing a tree row against a tree row, and it is correct. `draw_at`
subtracting `frame_row_offset` is what puts the content row on the terminal.

A click is the one position that does *not* come from the drawing cursor: it
arrives from the terminal, so it is a terminal row, and it is the only caller
that needs a terminal's height. That is the distinction the bug is made of,
and it is worth saying in the fix's comment, because the guard's shape reads
as reusable and is not.

### The test the previous RFC should have written

`a_click_names_the_row_it_covers_after_the_frame_scroll` scrolls one notch
(`frame_row_start` becomes 3 on the 80-file tree) and clicks screen row 10,
which is tree row 13: inside `3..27`, so the guard admits it. Every row the
test can pick is admitted -- which is the defect it should have caught, made
into the shape of the test. The rows the guard rejects are the top
`frame_row_start` rows of the screen and the rows past the tree's end, so the
regression case is a click on **screen row 0 or 1 after a scroll**, and a
second one on a tree shorter than the screen with `frame_row_start` in the
middle of the screen.

The `frame_row_start` the fix depends on is the one the *drawing* used, and
it is only up to date for the frame on screen because `render` is the last
thing every input handler does. A click that arrives after a reload that
moved the tree's height -- `stage`, `discard`, `unstage` -- is handled after
that render, so this holds today; nothing here changes that, but a render
that stops being unconditional would reopen it.

## Outcome

Fixed by [pull request #37](https://github.com/sile/mamediff/pull/37), merged
as `941d8a8`; the branch's own commit is `6e6aa3f`.

`App::click` asks `click_target`, a free function of the position, the
terminal's size, the frame's offset and the tree's height: it rejects a row
the terminal does not have, converts the rest into a tree row, and rejects a
row past the tree's last. The tests are the two the fix calls for, against
the numbers they are about, and the comment above says why the guard `Canvas`
keeps is a test of a tree row and this one is not. The cases are unit tests
of `click_target` because a canvas is only reachable through a terminal.

End to end, `a_click_on_the_top_row_after_a_scroll_moves_the_cursor` clicks
screen row 0 after three notches, which is tree row 9: one of the rows the old
guard refused. `a_click_below_the_tree_changes_nothing` now clicks a row of
the tree before the blank row below it, so it shows the two are told apart and
not only that the blank row is refused. The new tests were run against the
code before the fix and fail there.

The first `a_click_on_the_top_row_after_a_scroll_moves_the_cursor` scrolled
with `Ctrl-f`, which is the page-down binding and not a notch, so the view
moved further than the test counted. The wheel is what a reader uses to
scroll a few rows, and the helper in `tests/e2e/mod.rs` sends a notch.
