# Bug: `C-n` leaves the cursor on a row the tree does not draw

## Summary

`C-n` walks down the tree, and when it steps past the last line of a file it
lands on the next file, whose chunks are still closed. The cursor is then on
that file's node, which is a row the tree draws, while the row it is drawn on
is the one the file's chunks do not fill -- the screen shows no marker at all.

Start with a repository of two changed files, open both of them, put the
cursor on the line of the first file whose chunk holds the last line of the
file, and hold `C-n` until the cursor is on the second file: the cursor is gone
from the screen and only comes back when the second file is opened by hand.

## Reproduction

In a repository with two changed files (`a` and `b`), each with one chunk:

```shell
$ mamediff
```

Open `a` and `b` (`t`), and move the cursor with `C-n` from the first line of
`a`'s chunk to the end of the tree. The cursor passes the last line of `a`'s
chunk and comes to rest on `b`. Nobody has opened `b`'s chunk, and the row the
next `C-n` moves to is the first line of it -- a row that is not drawn.

## Observed behavior

`DiffTreeNode::new_file_diff_node` makes a file's node closed, and its chunks
are created open (`new_chunk_diff_node`). `cursor_down` in
`src/widget_diff_tree.rs` walks to the next sibling of the node the cursor is
on, or the first descendant of the next sibling of an ancestor, and returns it
whatever its `expanded` flag is:

```rust
fn cursor_down(&self, cursor: &Cursor) -> Option<Cursor> {
    let sibling_cursor = cursor.next_sibling();
    if self.is_valid_cursor(&sibling_cursor) {
        return Some(sibling_cursor);
    }

    let mut base_cursor = cursor.clone();
    loop {
        base_cursor = base_cursor.parent()?;

        let mut next_cursor = base_cursor.next_sibling();
        while next_cursor.path.len() < cursor.path.len() {
            next_cursor = next_cursor.first_child();
        }

        if self.is_valid_cursor(&next_cursor) {
            return Some(next_cursor);
        }
    }
}
```

`is_valid_cursor` asks only that the node exists (`self.get_node(cursor).is_ok()`),
not that the tree draws it. `DiffTreeWidget::cursor_down` then calls
`expand_parent()`, which opens the parent of the new cursor and never the node
it landed on:

```rust
if let Some(new_cursor) = self.root_node.cursor_down(&self.cursor) {
    self.cursor = new_cursor;
    self.expand_parent()?;
    Ok(true)
}
```

So the cursor can be on a node whose own `expanded` is false, and `rows`,
`cursor_row`, and the drawing all skip its children while the cursor is on
one of them. The next `C-n` walks from that node into its first chunk, which
is a valid cursor by the same test, and the cursor is on a row that is never
drawn.

## Expected behavior

`DiffTreeWidget::cursor_down` and `cursor_up` are documented as "Moves the
cursor one row down, opening the parent it lands in": the cursor lands on a
row that is drawn, and a row whose parent is closed is opened for it. A node
that owns children but draws none of them is not such a row -- moving onto it
is moving under it. `cursor_down` should open the node it lands on, as
`expand_parent` opens the parent above it, and a row the cursor cannot be seen
on should not be returned by the walk at all.

## Notes

- `cursor_up` has the same hole from the other side: `prev_sibling` and the
  `children.len() - 1` walk in it can come to rest on a closed node's child, so
  the fix belongs in what counts as a cursor a vertical move may return, not in
  the down arm alone.
- `expand_parent` is the wrong thing to grow. It opens the ancestor of the new
  cursor because the cursor's own row is drawn by the parent being open; the
  node the cursor lands on is a different node, and the one whose rows must be
drawn for the next move and the one after it.
- The screen is not wrong when it draws no marker: the cursor is on `b`, whose
  row is drawn, and `b` draws a summary of its closed chunks. What is wrong is
  that the row counting (`rows`, `cursor_row`, `scroll`) and the next move agree
  with a tree that is not the one on screen.
- Nothing in the tests reads the cursor's row off the screen after a `C-n`
  walk. `tests/e2e_legend.rs` reads the `q`, `D`, and reload rows of the
  legend, and `tests/e2e_reload.rs` presses the keys and checks what they do,
  so the tests go green with the cursor where it should not be.

## Outcome

Fixed in `39317cf`, merged as `611e43d` (pull request
[#41](https://github.com/sile/mamediff/pull/41)).

The row the cursor lands on and the row the next move takes are now drawn.
`DiffTreeWidget::cursor_up` and `cursor_down` call `expand_to_draw_cursor`
in place of `expand_parent`: it opens the node the cursor lands on and every
node above it (stopping at the phases, since the root draws nothing), so a
vertical move into a closed file draws the file's row and, for the move after
it, its chunk rows. `expand_parent` is still what `cursor_right` calls, where
only the ancestor drawing the child's row has to be open.

`DiffTreeNode::cursor_down` is stricter about what it returns as well: it skips
an ancestor whose next sibling is missing, and it stops descending at a node
whose first child is missing instead of building a cursor whose `path` is out
of the tree. `cursor_up` is left as it was. Its own walk has the same hole
from the other side -- the `children.len() - 1` descent can land on a child of
a closed node --
and the opening, not the walk, is what closes it now: a node a vertical move
lands on is opened at once, so a child the descent steps into is always a row
the cursor drew.

`expand_if_possible` does not use the opening move. It has to stop early when
opening one more node would make the tree taller than the screen, and the
opening move would have opened a file the loop had not decided to open yet:
that was the failure in `e2e_diff_options::the_configured_diff_does_not_hide_the_changes`
when the opening move went in. `expand_if_possible` now calls
`DiffTreeNode::cursor_down` directly, without opening what it lands on.

Five unit tests pin the move
(`cursor_down_opens_the_file_it_lands_on`,
`the_move_after_landing_on_a_closed_file_is_on_a_row_the_tree_draws`,
`cursor_up_opens_the_closed_file_it_lands_on`,
`cursor_up_opens_the_closed_file_it_descends_into`), and two e2e tests read
the screen under the new rule: a reload that shortens the tree now waits for
the last file to stand open rather than for the staged header to be the last
row, and `e2e_wheel` checks that `j` lands on the next file rather than one
screen row below where the cursor was -- the row change a `j` makes is now
the height of the file it opens, not one.

