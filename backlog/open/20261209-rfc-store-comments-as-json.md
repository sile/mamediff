# RFC: Store review comments as a flat JSON list

## Summary

mamediff keeps the comments a reader writes on a diff in one JSON file: a
top-level array, one entry per comment, each entry naming the file, the line,
and the text. The file is written in full on every change and read once at
startup, and it is the only thing mamediff keeps that is not derived from
`git`.

The format is what this RFC settles, and storage is what it deliberately
leaves: the file's path, and whether it sits inside the repository or outside
it, are pinned to a single constant here and picked by a later item. What the
RFC does decide is that the file's shape does not depend on that answer -- it
is a list of entries and nothing else -- so that picking the path is a change
to one constant and not to the format.

This is the storage half of `20261209-rfc-comment-on-a-line-of-the-diff`,
which draws the comments and decides what the reader presses. That RFC says
what a comment is anchored to; this one says how the anchor is written down
and how the text beside it is kept.

## Motivation

A comment is the one thing mamediff would keep that `git` did not produce.
Everything else the program shows is read from `git` on startup or after a
reload, which is why a reload can throw away every node it has: nothing is
lost that cannot be re-read. A comment cannot be re-read, so it needs a place
of its own with a shape stable enough to be written by one version of
mamediff and read by the next.

There is no candidate format in the program today. The diffs are parsed out
of `git`'s text, and nothing is serialized at all -- mamediff writes no file.
So the format is a decision about what mamediff owns, made once, before there
is anything to be compatible with.

## Design

### The file

One JSON array. Every element is one comment:

```json
[
  {
    "path": "src/app.rs",
    "line": 42,
    "message": "this needs to hold the lock"
  },
  {
    "path": "src/app.rs",
    "line": 42,
    "message": "and not the read lock"
  }
]
```

Three fields, and each one is a decision:

- **`path`** is the file's path as the diff has it -- the same string
  `FileDiff::path()` reports, with the prefixes `--default-prefix` pins. It is
  stored whole rather than relative to the repository root, because the file
  the reader is commenting on is the file the diff names, and the point of
  the field is to find that diff again. A rename is not followed: an entry is
  about the path it was written under, and a comment that should move with a
  rename is a later item.
- **`line`** is the line the comment is on. Which number it is -- the old
  side's, the new side's, or a count within the chunk -- is not settled by
  this RFC, and the field is written so that the answer can be one number:
  a single integer, not a pair. The renderer asks a comment store for the
  comments on a line it is about to draw, so the store is where the number's
  meaning lives and the renderer does not need to know which of the three it
  is.
- **`message`** is the text, in a JSON string, newlines escaped. A
  multi-line comment is one string rather than an array of lines, so a
  reader's paragraph is one thing the way it was typed.

A comment is an entry, not a key of a map, so two comments on one line are
two entries and the order of the array is the order the reader wrote them.
That is also what keeps the file diffing well: an edit to one comment
changes one line of the file rather than rewriting a map's body.

### What is not in it

No author, no timestamp, and no version field. An author is a field the
reader would have to fill in, and a single-machine file has one reader; a
timestamp is a field nobody in this feature reads. Either can be added to an
entry later without changing what an existing entry means, since an unknown
field is ignored by a reader that does not know it -- which is the one thing
the format promises, and why the entries are objects and not tuples.

No repository identifier either. The path is pinned to one constant by the
RFC below, and the answer to "which repository" comes with the path rather
than with the format: a file inside the repository is already scoped to it,
and a file outside it would have to carry the scope in its location.

### Where it lives

A single constant in the source names the file. What that constant holds is
left open, and it is the whole of the open questions below -- the format is
finished once this RFC is accepted and the path is not.

### When it is read and written

The file is read once, at startup, before the first frame. Every change --
adding a comment, editing one, deleting one -- rewrites the whole array and
writes it atomically (a temporary file beside it, then a rename), so a crash
while writing leaves the previous file rather than half of a new one.

A reload does not touch it. A reload re-reads `git`; comments do not come
from `git`, so they are loaded once and kept in memory, and a comment whose
file is no longer in the diff has no row to be drawn on and is not lost --
that is the renderer's question and the other RFC's answer.

A write that fails is reported to the reader and the change is not kept in
memory either, so the screen never shows a comment the file does not have.
Which is to say a comment is saved or it does not exist.

## Alternatives

**JSON Lines, one comment per line.** It is the shape the array already has
for diffing, one object per line, with no closing bracket and no commas to get
right, and an append is one `write` rather than a rewrite of the whole file.
It is rejected because the file is rewritten in full on edit and delete
ever -- an append-only file cannot drop a comment -- so the property JSON
Lines is chosen for is one the feature does not use, and an array is the
shape a reader who opens the file expects to find.

**TOML or a comment-per-section file.** A hand-edited format with sections
keyed by path reads better to a person than a list of objects. It is rejected
because it has no natural way to say "two comments on this line" without
inventing an array of tables, and because escaping a multi-line message in it
is a paragraph of its own -- JSON already has the escaping rules and every
language a reader would write a script in already has a parser.

**The `git` notes.** `git notes` stores text against an object, so a comment
could live with the commit it is about and travel with `git fetch` and
`git push`. It is rejected for this RFC because the object a line comment is
about is a blob that a `git gc` notes ref does not naturally cover, and
because a comment on an unstaged change has no object to attach to at all.
It stays a candidate in the open question about carrying comments between
machines.

**One file per comment.** A directory whose file names are the key and whose
content is the message. It is rejected as the default because a reader can
edit one comment's file without the others being rewritten, which is a
property worth having, but it also makes a comment's file name a key that
has to be encoded (a path with a slash, a line number), and the format stops
being a single file a reader can copy. It is the shape to reach for if two
instances overwrite each other's comments often.

**Reuse `git`'s own format, the patch text.** Write the comment as a diff
hunk with the comment lines added, the way a mailing-list review is sent.
Rejected for the reason the other RFC rejects putting a comment in the diff:
the result is patch-shaped text that is not a patch, and reading it back
would need the diff parser that mamediff already has for something else.

## Open questions

- **What is the path?** The constant is one line and the answer is a whole
  question: inside the repository (a `.mamediff-comments.json` in the work
  tree, visible to `git` and possibly staged by accident) or outside it (a
  cache directory, invisible to the repository but not shared by two
  checkouts of it). The expected answer is outside the work tree, in a cache
  directory keyed by the repository's root, so that a comment is not a file
  a reader stages -- but it is left here, since the question is where the
  file is and not what is in it.
- **What does `line` count?** Deferred, as the Summary says: the field is a
  single integer so that whichever answer is taken is a change to the store
  and not to the file's shape. The expected answer is a line number in the
  file as the diff shows it, which for an added line is the new side's and
  for a removed line the old side's, with the renderer resolving a row to
  that number.
- **What happens to the file when there are no comments?** An empty array,
  a missing file, or a deleted file. The expected answer is that the file is
  removed when the last comment is, so that a repository with no comments
  has nothing extra beside it -- but then two states (missing and empty)
  both mean "no comments" and a reader can leave the empty array behind by
  hand.
- **Should the file be shared between machines?** A reader with the same
  repository on two machines has two files. The expected answer is that it
  is not shared in this feature, and that `git notes` is the shape to look
  at if it ever is -- which is why that alternative was written out rather
  than dropped.
- **Is a schema version needed from the first release?** The format ignores
  unknown fields, which covers adding a field; it does not cover changing
  what `line` counts, which the open question above could still do. The
  expected answer is no version field, since the feature has one writer and
  one reader and both are mamediff, and a version is a promise to keep a
  parser for old files that this is not a good enough reason to make.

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
