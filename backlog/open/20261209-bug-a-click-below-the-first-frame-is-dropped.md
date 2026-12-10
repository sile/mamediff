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

The frame's offset is then added exactly once, as it is today, and neither
test needs `Canvas`: the first is the terminal's height and the second is the
tree's, and a canvas built here only to ask for a range that is not the one
being tested is how the two got confused.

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

The `frame_row_start` the fix depends on is the one the *drawing* used, and
it is only up to date for the frame on screen because `render` is the last
thing every input handler does. A click that arrives after a reload that
moved the tree's height -- `stage`, `discard`, `unstage` -- is handled after
that render, so this holds today; nothing here changes that, but a render
that stops being unconditional would reopen it.

## Outcome

<!-- NOKORI_TODO: the one section written later, when `nokori close` moves
this file. It stays empty while the bug is open, this comment and all, and
the comment is deleted in the same edit that writes the section -- which is
the close, since `close` refuses a file whose outcome is still empty.

The sections above are written before the item moves: by the time `nokori
close` moves this file, they are written and their comments are gone.

Those sections may be rewritten as long as the item is open, as often as the
understanding changes. What they may not become is a description of work
already done.

Say what fixed it -- the commit, the pull request, or the item that did the
work if it happened somewhere else -- and anything the fix learned that the
report did not say.

To refer to another item, link it:
[20261114-bug-empty-input](../closed/20261114-bug-empty-input.md). Link only an item
that is already closed: never link one that is still open, not even as
background. The rule is about this section and not the file: a closed item
may not cite an open one, while an open item may cite either, so a section
above this one may link an open item. Run `nokori explain references` for the
paths and the rule.

Once this section is written, treat the file as closed: do not
edit any part of it again, and append nothing later. If something turns up
later, leave the file as it is and open a new item that cites this one and
acts on it.

Delete this comment in the same edit that writes the section, and commit both
together with the move. -->
