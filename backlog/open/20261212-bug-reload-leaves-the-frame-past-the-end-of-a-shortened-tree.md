# Bug: a reload can scroll the frame past the end of the tree it just shortened

## Summary

After `R` or `C-r`, the screen can go blank: the tree is still there, and
still has rows, but none of them is drawn because the frame starts below the
last one. The next key pressed scrolls it back, which is why it looks like a
redraw rather than a state.

The reload itself is fine. What is missing is the one adjustment every other
path makes: `Action::Reload` calls `scroll_if_need()`, and that only moves the
frame when the *cursor* is outside it. When a reload shortens the tree, the
cursor is walked up to a node that survives -- `DiffTreeWidget::reload` does
that itself -- and that node is off the screen in exactly the same way, but if
the cursor ends inside the frame the frame is never moved, and if it ends
*above* the frame, `scroll_if_need` puts it back into the frame while leaving
`frame_row_start` where it was, past the tree's last row.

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
cursor's row back into it. It never asks whether `frame_row_start` is a row
the tree has. `App::scroll` does bound it, with
`.min(rows.saturating_sub(frame_rows))`, and so does `handle_resize` by
starting from the cursor -- but a reload changes `tree.rows()` without going
through either.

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

- The same gap is why the reload arm calls `scroll_if_need` at all: it was
  added for the cursor, on the assumption that a shortened tree always moves
  the cursor out of the frame. It does not; `reload` walks the cursor to the
  nearest surviving node, which is often a file near the top, and
  `scroll_if_need` then recenters on it without bounding the start.
- Clamping only the reload arm would fix `R` and leave the same hole in
  `stage` and `discard`, which shorten the tree the same way and call
  `scroll_if_need` the same way. The bound belongs in `scroll_if_need`, or in
  a helper both it and `scroll` use, and not in one caller.
- `scroll_if_need` computing `frame_row_end` before any bound is also what
  makes the empty case look like a scroll rather than a clamp: with a tree of
  two rows and `frame_row_start` of 59, the range `59..83` does not contain
  the cursor at row 0, so the cursor is recentered and the frame is set to
  `0`, which is right by accident. A tree of three rows leaves
  `frame_row_start` at 59 with the cursor at row 1, inside a frame that holds
  rows 59..83 -- the state this report is about.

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

Say what actually happened, and name the change that fixed it; link the
commit or pull request when there is one.

To refer to another item, link it:
[20261114-bug-empty-input](../closed/20261114-bug-empty-input.md). Link only an item
that is already closed: never link one that is still open, not even as
background. The rule is about this section and not the file: a closed item
may not cite an open one, while an open item may cite either, so a section
above this one may link an open item. Run `nokori explain references` for the
paths and the rule.

When the fix differs from what the sections above expected, say so here rather
than editing them: those sections record what was thought while the bug was
open, and rewriting them erases the very difference that is worth knowing.

Once this section is written, treat the file as closed: do not
edit any part of it again, and append nothing later. If something turns up
later -- most of all, if this turns out not to have been a bug -- leave the
file as it is and open a new item (an RFC or another bug) that cites this one
and acts on it.

Delete this comment in the same edit that writes the section, and commit both
together with the move. -->
