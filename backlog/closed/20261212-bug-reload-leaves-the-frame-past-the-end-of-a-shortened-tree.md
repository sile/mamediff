# Bug: a reload can scroll the frame past the end of the tree it just shortened

## Summary

After `R` or `C-r`, the screen can go blank: the tree is still there, and
still has rows, but none of them is drawn because the frame starts below the
last one. The next key pressed scrolls it back, which is why it looks like a
redraw rather than a state.

The reload itself is fine, and so is the cursor. What is stale is
`frame_row_start`: after the reload it can be a row the shortened tree no
longer has, and then the frame is a window on nothing. `Action::Reload` does
call `scroll_if_need()` -- but that is a check on the *cursor*, "is it inside
the frame?", and a stale start can still contain a valid cursor. In the
reproduction the frame starts at 59 and holds rows 59..83; the cursor lands on
tree row 1, which is outside that range, so `scroll_if_need` does run. It sets
the start to `cursor_row.saturating_sub(terminal_rows / 2)`, and with a
terminal of about 36 rows and a cursor of 1 that subtraction saturates to `0`
-- a start that is inside the tree only because it happens to be zero.

So there are two ways out of a shortened tree and only one of them was
thought about. When the cursor ends *below* a frame start that happens to
contain it (tree of 60 rows, start 59, cursor 59), `scroll_if_need` does
nothing at all, and the frame start stays 59 until a scroll bounds it. When it
ends *above*, `scroll_if_need` recenters on the cursor, and the recenter is
right only by accident: its `saturating_sub` hides the stale start instead of
clamping it, and it would leave the start past the tree's end for any cursor
whose row is less than half the screen away from the old start.

The smallest input is a tree taller than the screen, the frame scrolled near
the bottom, and a reload that empties or shortens it: the whole tree is then
drawn above row 0 of the screen, so nothing of it is visible.

## Reproduction

In a repository with eighty modified files, in an 80x24 terminal:

```shell
$ mamediff
```

Press `l` and then `j` until the last file (`f80.txt`) is on the screen, so
the frame starts around tree row 59. In another window, drop the changes:

```shell
$ git checkout -- .
$ printf 'f80 line1\nf80 line2\nf80 appended\n' > f80.txt
```

So that `f80.txt` is the only file left changed. Press `R` in mamediff.

## Observed behavior

No row of the tree is drawn. The screen is blank below the legend, and the
next `j` or `k` draws the tree again, from the top. The unstaged header and
`f80.txt` are both there and both above the first row of the screen.

`App::scroll_if_need` is:

```rust
fn scroll_if_need(&mut self) {
    let cursor_row = self.tree.cursor_row();
    let terminal_rows = self.terminal.size().rows;
    let frame_row_end = self.frame_row_start + terminal_rows;

    if !(self.frame_row_start..frame_row_end).contains(&cursor_row) {
        self.frame_row_start = cursor_row.saturating_sub(terminal_rows / 2);
    }
}
```

It asks whether the cursor is in the frame and, when it is not, puts the
cursor's row back into it -- by replacing the start, not by bounding it. It
never asks whether `frame_row_start` is a row the tree has, and a cursor
inside a stale frame is the case it does not handle at all. `App::scroll`
does bound it, with `.min(rows.saturating_sub(frame_rows))`, and so does
`handle_resize` by starting from the cursor -- but a reload changes
`tree.rows()` without going through either.

## Expected behavior

The frame is a window on the tree, not a number carried across changes to it:
`Canvas::new` takes `frame_row_start` and draws tree row `n` at terminal row
`n - frame_row_start`, and `App::scroll` is written so that the frame never
starts past `rows - frame_rows`, which is the start that leaves the last row
of the tree on the last row of the screen. A reload that leaves the frame
somewhere the tree is not breaks that invariant, and the fix is to restore it:
after any action that can change `tree.rows()`, the frame is clamped to the
new tree, and the cursor is inside it.

## Notes

- The frame start is the thing that goes stale, not the cursor: the
  reproduction's cursor is on a node that exists, at row 1 of a tree that
  exists, and both are right. Only `frame_row_start` still names row 59 of a
  tree of three rows, because nothing that reload calls compares it to the
  new `tree.rows()`.
- Clamping only the reload arm would fix `R` and leave the same hole in
  `stage` and `discard`, which shorten the tree the same way and call
  `scroll_if_need` the same way. The bound belongs in `scroll_if_need`, or in
  a helper both it and `scroll` use, and not in one caller.
- The recenter `cursor_row.saturating_sub(terminal_rows / 2)` is why this
  looks intermittent rather than always broken. With a cursor on row 0 or 1
  and a terminal around 36 rows it evaluates to `0`, so a tree that keeps no
  file the cursor was on, or one near the top, lands on a start that is
  correct by accident, and the report of the blank screen looks like it
  depends on the shape of what is left. It does not: it is the one case where
  the saturation does not rescue the start.
- The fix belongs where the start is already seen to be wrong: a bound of
  `frame_row_start` against the new `tree.rows()`, the same one `scroll`
  applies. A reload wants that bound whether or not the cursor needed moving,
  which is why the reload arm calling `scroll_if_need` after `reload` is not
  enough on its own.

## Outcome

Fixed in `980a5dd`, merged as `15816c9` (pull request
[#39](https://github.com/sile/mamediff/pull/39)).

The bound a scroll already applied to its start is now its own function,
`bound_frame_start`, and `scroll_if_need` applies it after it has put the
cursor back into the frame: a reload, a `stage` and a `discard` all end there,
and all of them can follow a tree that shrank, so the bound went into that one
function rather than into the reload arm. `scroll` calls the same function, so
where a frame may start is written once.

Both shapes in the summary are gone with that one bound, and the difference
this section has to record is in how the report was understood, not in what
was done. The first reading was that `scroll_if_need` had been skipped -- that
a shortened tree moves the cursor out of the frame, so the cursor's check
would have caught it and something must have gone wrong before it. It does not
move the cursor out. The cursor the reload leaves is a valid node, and a frame
drawn past the end of the tree is often a frame that still contains it; the
blank screen came from the start never being compared with the new tree, at
all.

The reproduction this file first offered was also not the one the test uses.
A tree of two rows was said to look fixed because the recenter saturates to
`0`, which it does, but the tree that reproduced the report -- three rows,
cursor on the row above the staged header -- took its blank screen from the
same stale start with no help from the saturation. So the saturation was a
reason the bug looked intermittent, not a way out of it, and the fix does not
rely on it: the frame is now the start a tree of that size allows, whatever
the cursor's row is.

A unit test pins the bound (past the end, taller than the screen, already
inside it, and an empty tree), and an end-to-end test scrolls a tree of eighty
files to its end, reverts all but one of them beside the program, presses `R`,
and checks that the three rows that are left start at the top of the screen.
The end-to-end test fails without the change.
