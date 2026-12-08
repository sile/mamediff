# RFC: Attach a review comment to a line of the diff

## Summary

mamediff lets a reader write a comment on one line of the diff -- a line of a
chunk, on the old side or the new side -- and draws that comment under the
line it belongs to. A file, a chunk, or a line that has one carries a mark, so
a reader scanning the tree sees where the comments are without opening
anything.

The RFC decides the shape of the feature: that a comment is anchored to a
line and not to a row or an offset, that the line it is on is drawn under it
while it exists, and that writing one is an edit of text in a place that is
outside the diff. It does not decide where the text comes from or where it
goes -- a file, the `git` notes, a sidecar, or an external editor through the
subwindow `20261203-rfc-open-selected-chunks-in-an-external-editor-in-a-subwindow`
proposes -- and it says so in the open questions rather than guessing. What it
does fix is that the feature is not correct only if the comments are stored a
certain way: a comment is a reader's note on a line, and the storage is a
detail behind one type.

## Motivation

Reviewing a diff in a terminal today is reading: mamediff shows the lines, and
the remark a reader wants to make -- "this needs the lock", "why is this
skipped?" -- is written after the tool is left, in a review UI, in a file, or
in a message that quotes the line. The quoting is the part that is worth
keeping: a remark without the line it is about is a remark nobody can act on,
and the line quoted is often not the line that is there by the time the
remark is read.

The second half is what a comment buys that a note kept elsewhere does not.
A reader who is looking at a chunk and sees that a line has a comment under
it is looking at the argument and the line together, which is what the review
is for. `git`'s own tools have the pieces -- `git log -L`, `git blame`, and
the `range-diff` in a mail thread -- but none of them puts a remark next to
the line it is about while the diff is on the screen.

The case that decides the anchor is the reload. A reader writes a comment,
runs `git stash` in another window, reloads, and gets a tree whose rows are
all different rows; a comment anchored to row 20 would now sit under a line it
was never about. The line is what survives: the chunk a line is in can move,
and so can the row, but `@@ -12,7 +12,7 @@` and the seventh line in it name the
same text before and after. That is why the comment is anchored to a line of
a chunk and not to anything the tree draws.

## Design

### What a comment is

One function and one type, and the type is a `String` for now:

```rust
type Comment = String;
```

A list of them keyed by where they are. The key is the thing the RFC decides,
so it is written out: the file's path (as the diff has it), the chunk's index
in the file, and the line's index in the chunk. That is the address of a line
in a `Diff`, and `DiffTreeNode`'s `NodePath` is already that address for the
tree; the two are the same three numbers, so the tree is asked for them rather
than the key being recomputed from the row.

```rust
struct Comments {
    by_line: HashMap<LineKey, Vec<Comment>>,
}
```

A list per line, not one, because two readers can say two things about one
line. The order is the order written.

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

### Where it is written

`c` on a line whose comment a reader wants to add, and the text is typed
wherever the open question says. What is fixed here is the anchor: the cursor
is on a line node (or a chunk, in which case the comment goes on the line the
reader picks), the line's `LineKey` is taken from the cursor before anything
is written, and the comment is stored against that key. Writing a comment
does not touch the diff, and does not reload it.

### The mark

A file, a chunk, or a line that has comments under it draws a mark on its own
row, so that a closed file and a closed chunk still say they have something
below. A `●` in the right margin, on every row on the path to a line with a
comment, is what a reader scans for; the RFC fixes that the mark is on the
path and not only on the line, because the line is not visible in a closed
file and the file is what a reader sees when they scan.

The row the mark is on must not grow the row: the mark is one column at the
right edge of the frame, drawn over the canvas's row rather than pushing its
text, and the frame's width is what it has today.

### What a reload does to a comment

A reload re-reads the diffs and rebuilds every `DiffTreeNode`; the comments,
keyed by `LineKey`, are not rebuilt. A comment whose file is gone from the
diff has no row to be drawn under and is not shown -- not deleted, since
another branch may have the file and a reload that dropped a reader's remark
would be a reload that lost work. A chunk index is the loosest part of the
key: a comment on the third chunk of a file that gained a first chunk now
points at a different text, and the RFC names that as its known weakness
rather than fixing it, since the fix is a positional anchor (a diff hunk
header match, or a `git blame` of the line) and that is a different RFC.

## Alternatives

**Anchor a comment to a row instead of a line.** The row is what the cursor is
on and what the click knows, so it needs no lookup at all. It is rejected
because it is exactly the thing that does not survive a reload: scroll, stage
one chunk, or run `git stash` in another window, and row 20 is a different
line. A comment whose anchor moves under it is a comment that gets read as
wrong.

**Anchor a comment to the line's old-side number only.** A comment is about
the text that was there, so the old side is the natural place. It is rejected
because half of what a reader has in front of them is added lines, which have
no old-side number at all, and because an added line is the one a review is
most often about.

**Put a comment in the diff itself, as a `#` line or a `+` line.** No second
store, no key, no reload problem: the comment is in the text and travels with
it. It is rejected twice over: the diff would no longer be the text `git
apply` accepts, which is what three of mamediff's actions hand to `git`, and a
line a reader wrote would be a line that could be staged, which is the one
thing a comment must never be.

**Show comments in a separate pane, like the legend.** This keeps the tree's
row arithmetic untouched and gives the comments a place of their own. It is
rejected because it is the opposite of the point: a remark in a pane at the
edge of the screen is a remark the reader has to match to a line by reading
both, which is what quoting the line does today.

**Only annotate the whole file, not a line.** A file-level comment has no
chunk index and no line index, so it survives every reload and needs no
weakness named. It is rejected as not the feature: the remark a review makes
is "this line", and a file-level mark would push every one of them to the
file's row.

## Open questions

- **Where is a comment stored?** The RFC names this as the thing left to
  later, so it is the first question the work answers. The candidates are a
  file mamediff owns (under the cache directory the editor RFC would use), a
  `git` note, or a directory of one file per comment so that two instances do
  not write over each other. The expected answer is a single file outside the
  work tree, since a comment is the reader's and not the repository's -- but
  it is not settled here, and the type behind `Comments` is what makes the
  later change small.
- **Where is the text typed?** `c` could open a one-line prompt drawn in the
  legend's place, or an external editor through the subwindow
  `20261203-rfc-open-selected-chunks-in-an-external-editor-in-a-subwindow`
  proposes. The expected answer is the external editor for a comment long
  enough to matter, and a line in mamediff for the one-line remark a review
  usually makes -- which is two paths, and whether to build both at once is
  the question. This is the part that leans on the editor RFC: a subwindow
  with a PTY in it is the only place a multi-line comment can be typed, and
  the three-line prompt is the place the one-line one can.
- **Is `c` free, and what does it conflict with?** `c` is not in the table
  today, and `C-c` is `Quit`. The expected answer is `c` for comment, `C-c`
  staying quit, since the two are told apart by the modifier everywhere else.
- **Does a comment have an author and a time?** A file the reader carries
  between machines has an author; a note to oneself has none. The expected
  answer is to store both and draw neither, so that the format does not
  change when a reader wants them.
- **What does a comment on a line of a closed chunk do when the chunk opens?**
  The line is drawn again and the comments with it, since the key is the same
  address in the same `Diff`. The expected answer is that the chunk's mark is
  what told the reader it was there, and that opening it is what shows them.
- **Should a comment be removable, and by which key?** A mark that cannot be
  cleared is a mark a reader cannot correct. The expected answer is that `c`
  on a line that already has comments edits them, and that removing one is a
  separate key or a separate thing the prompt offers -- undecided, because
  the prompt's shape is itself open.
- **Does a comment survive the line it is on being staged or discarded?** A
  stage replaces the chunk the comment's line is in by a different chunk at
  the same index, or by no chunk at all. The expected answer is that it
  survives as a key that may match a different chunk, which is the weakness
  the anchored-to-a-chunk-index design names and does not fix -- and that
  fixing it is the `git blame`-based anchor the next RFC would need.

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
