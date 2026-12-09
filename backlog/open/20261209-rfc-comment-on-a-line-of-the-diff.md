# RFC: Show a review comment under the line it is on

## Summary

mamediff draws a reader's comment on a diff under the line it is about, and
gives the file, chunk, and line above it a mark so a reader scanning a closed
tree can see where the comments are. `c` on a line writes one.

This is the UI half of the feature. What a comment is stored in -- the file,
the format, the fields -- is `20261209-rfc-store-comments-as-json`, and the
one thing this RFC takes from it is the anchor: an entry names a path and a
line, so a comment is found by asking the store for the comments on the line
about to be drawn. The RFC decides the drawing, the marks, the key, and what
a comment does when the tree under it is rebuilt; it decides nothing about
what the file looks like.

## Motivation

Reviewing a diff in a terminal today is reading: mamediff shows the lines, and
the remark a reader wants to make -- "this needs the lock", "why is this
skipped?" -- is written after the tool is left, in a review UI, in a file, or
in a message that quotes the line. The quoting is the part that is worth
keeping: a remark without the line it is about is a remark nobody can act on,
and the line quoted is often not the line that is there by the time the
remark is read.

What is missing is the second half: a reader who is looking at a chunk does
not see that a line in it has a remark about it. `git`'s own tools have the
pieces -- `git log -L`, `git blame`, the `range-diff` in a mail thread -- but
none of them puts a remark next to the line it is about while the diff is on
the screen.

The case that decides the drawing is the reload. A reader writes a comment,
runs `git stash` in another window, reloads, and gets a tree whose rows are
all different rows. A comment drawn from a row would sit under a line it was
never about; a comment looked up by path and line is found again in whatever
chunk that line is now in, or not drawn because the line is gone. That is why
this RFC draws from a lookup and never from a position in the tree.

## Design

### Where it is drawn

A comment is drawn in the tree, as extra rows under the line it is on: one row
per comment, indented past the line's level, in a style that is not the
line's. The block between two lines of a chunk is what the reader sees as a
margin note, and it is drawn only when the chunk is open; a closed chunk draws
its lines no more than it does today, so a chunk with comments on it shows its
comments when a reader opens it to read them.

The rows a comment adds are rows the tree must count. `rows()` and
`cursor_row()` are what `frame_row_start` and `scroll` are computed from, so a
comment row that is drawn but not counted makes the cursor land on the wrong
row under a click -- the bug the click RFC found -- and a comment row that is
counted but not drawn leaves a gap. The change is to `DiffTreeNodeContent`'s
trait: a node's rows are its children's rows plus the rows its own comments
add, and the trait grows one method that answers how many. Nothing else about
the tree moves.

A comment row is not a node. The cursor walks nodes, so it steps over a
comment's rows the way it steps over nothing today: `cursor_down` from the
line above a comment lands on the next line, not on the comment. A comment is
read, not selected.

### The mark

A file, a chunk, or a line that has comments under it draws a mark on its own
row, so that a closed file and a closed chunk still say they have something
below. A `●` in the right margin, on every row on the path to a line with a
comment, is what a reader scans for; the mark is on the path and not only on
the line, because the line is not visible in a closed file and the file is
what a reader sees when they scan.

The row the mark is on must not grow the row: the mark is one column at the
right edge of the frame, drawn over the canvas's row rather than pushing its
text, and the frame's width is what it has today. The legend is drawn after
the tree over the same corner, so a mark under the legend is not seen -- the
same thing that is already true of the right-hand columns of a long diff line.

### Writing one

`c` on a line node writes a comment on that line. On a chunk or a file it
does nothing and the legend greys it out, the way `(s)tage` is greyed out
where there is nothing to stage: a comment is about a line, and a reader who
is on a chunk has not picked one. The cursor must be on a line row for `c` to
apply, which is `LineDiff` and not `ChunkDiff` or `FileDiff`.

The text is typed wherever the open question settles, and the `LineKey` is
taken from the cursor before anything is written. Writing does not touch the
diff and does not reload it.

### What a rebuilt tree does to a comment

A reload re-reads `git` and rebuilds every node; a comment is not rebuilt, it
is read from the store. A line the reader had a comment on that is no longer
in the diff has no row to be drawn under and is not drawn, and is not deleted
-- the file may be back in a branch the reader switches to next. A line that
moved to a different chunk is found by the same lookup and drawn in the new
chunk, which is what the anchor is for. Which number the lookup uses is the
store's question, so a change to it is a change there and not here.

## Alternatives

**Anchor a comment to a row instead of a line.** The row is what the cursor is
on and what the click knows, so it needs no lookup at all. It is rejected
because it is exactly the thing that does not survive a reload: scroll, stage
one chunk, or run `git stash` in another window, and row 20 is a different
line. A comment whose anchor moves under it is a comment that gets read as
wrong.

**Show comments in a separate pane, like the legend.** This keeps the tree's
row arithmetic untouched and gives the comments a place of their own. It is
rejected because it is the opposite of the point: a remark in a pane at the
edge of the screen is a remark the reader has to match to a line by reading
both, which is what quoting the line does today.

**Put the comment in the diff itself, as a `#` line or a `+` line.** No second
store, no key, no reload problem: the comment is in the text and travels with
it. It is rejected twice over: the diff would no longer be the text `git
apply` accepts, which is what three of mamediff's actions hand to `git`, and a
line a reader wrote would be a line that could be staged, which is the one
thing a comment must never be.

**Select a comment like a node, so it can be edited and deleted where it is
shown.** One cursor over lines and comments both. It is rejected for now
because it makes every move, every click, and the row arithmetic account for
a kind of row that is not part of the diff, and because editing a comment is
a thing the key that wrote it can do -- `c` on the line, which is also where
the reader already is when they want to change it.

**Only annotate the whole file, not a line.** A file-level comment has no
line to resolve and survives every reload untouched. It is rejected as not
the feature: the remark a review makes is "this line", and a file-level mark
would push every one of them to the file's row.

## Open questions

- **Where is the text typed?** `c` could open a one-line prompt drawn in the
  legend's place, or an external editor through the subwindow
  `20261203-rfc-open-selected-chunks-in-an-external-editor-in-a-subwindow`
  proposes. The expected answer is the external editor for a comment long
  enough to matter, and a line in mamediff for the one-line remark a review
  usually makes -- which is two paths, and whether to build both at once is
  the question. This is where the feature leans on the editor RFC: a
  subwindow with a PTY in it is the only place a multi-line comment can be
  typed, and a prompt is the place the one-line one can.
- **Is `c` free, and what does it conflict with?** `c` is not in the table
  today, and `C-c` is `Quit`. The expected answer is `c` for comment, `C-c`
  staying quit, since the two are told apart by the modifier everywhere else.
- **How is a long comment wrapped?** A message with a newline in it is
  several rows, and a message with no newline in it is one row wider than the
  frame. The expected answer is that a comment row is clipped at the frame's
  right edge like a long diff line, and that the editor the answer above
  picks is where a reader puts their own newlines -- but a one-line prompt
  would leave a reader with no way to wrap at all.
- **Does a comment have an author and a time, and are they drawn?** The store
  decides whether they are kept; the expected answer for drawing is that
  neither is, since the reader wrote it and knows when.
- **Should a comment be removable, and by which key?** A mark that cannot be
  cleared is a mark a reader cannot correct. The expected answer is that `c`
  on a line that already has comments edits them, and that removing one is a
  separate key or a separate thing the prompt offers -- undecided, because
  the prompt's shape is itself open.
- **Does the mark appear on a comment's own row?** The expected answer is no:
  the line's row carries it, and the row a comment is drawn on is the
  comment.

## Outcome

<!-- NOKORI_TODO: the one section written later, when `nokori close` moves
this file. It stays empty while the RFC is open, this comment and all, and
the comment is deleted in the same edit that writes the section -- which is
the close, since `close` refuses a file whose outcome is still empty.

The sections above are written before the item moves: by the time `nokori
close` moves this file, they are written and their comments are gone.

Those sections may be rewritten as long as the item is open, as often as the
understanding changes. What they may not become is a description of work
already done.

Say whether the RFC was accepted or rejected, and why. When it is accepted,
name the change that implements it, or the item that does, if the work happens
somewhere else.

To refer to another item, link it:
[20261114-bug-empty-input](../closed/20261114-bug-empty-input.md). Link only an item
that is already closed: never link one that is still open, not even as
background. The rule is about this section and not the file: a closed item
may not cite an open one, while an open item may cite either, so a section
above this one may link an open item. Run `nokori explain references` for the
paths and the rule.

An accepted RFC can still be overturned later. Say so in the later item and
cite this one; do not edit this file afterwards to follow it.

Once this section is written, treat the file as closed: do not
edit any part of it again, and append nothing later. If something turns up
later, leave the file as it is and open a new item that cites this one and
acts on it.

Delete this comment in the same edit that writes the section, and commit both
together with the move. -->
