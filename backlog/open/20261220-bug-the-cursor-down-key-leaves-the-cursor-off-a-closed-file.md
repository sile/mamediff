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

