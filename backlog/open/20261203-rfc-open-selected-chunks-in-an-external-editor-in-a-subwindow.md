# RFC: Open the selected hunks in an external editor, hosted in a subwindow

## Summary

mamediff opens a user-chosen editor on the hunks the user selected, in a
subwindow drawn inside its own screen, using `termnix` to give the editor a
pseudo-terminal. The editor is a real editor -- `vim`, `hx`, `nano`, whatever
the user configures -- attached to a PTY of the subwindow's size, and the
hunks are handed to it as a file on disk, not as text on a command line.

What it changes is the contract that mamediff only drives `git` and only
shows what `git` produced. After this RFC, mamediff also owns a child process
attached to a terminal, a temporary file, and the job of taking the editor's
edits back into a patch that `git apply` accepts.

Which hunks are opened, which command runs, and what the subwindow looks like
are left to the plan that implements it; this RFC fixes the shape: a file in
a directory mamediff owns, a session whose size is the subwindow's, an event
loop that can watch more than one fd, and a diff of the edited file against
the original as the thing that comes back.

## Motivation

A hunk that needs more than a line staged is a wall in mamediff. The tree can
stage a chunk and discard it, and it cannot change it: a typo inside a hunk
has to be fixed in the work tree first, in another window, and the stage
retried. `git add -p` has the same wall -- it stages or rejects, it does not
edit -- and the tool people reach for instead is `git add -e`, which opens the
index in `$EDITOR` and applies whatever diff comes back.

That is the workflow this RFC brings in. A user who wants to fix one line
before staging it should not have to leave mamediff, run a command, and come
back -- and they should not have to remember which of `-p` and `-e` they are
in. On a terminal that is a subwindow: the editor's screen inside mamediff's
screen, keys going to the editor while it is open, and the full mamediff
screen restored when it closes.

## Design

### The file

The selected hunks are written to a file as a unified diff -- the same text
`Diff::to_patch()` produces today, since that text already goes through `git
apply`. The file lives in a directory mamediff creates and owns, not in the
work tree and not in the system temp directory, so a repository with a
`*.patch` entry in `.gitignore` and a machine running two instances do not
leave anything behind in either place. The editor receives the path as its
only argument; the command is a single configured executable, not a shell
word list, so a path with a space in it is not a quoting problem.

### The subwindow

`termnix::Session` is spawned for the editor at the subwindow's size. The
subwindow is drawn where the preview pane is drawn today -- the lower part of
the screen, mamediff's tree above it -- and its size is what the PTY is
resized to: `Session::resize()` follows a host resize, so the editor relayouts
the way it would in a real window.

The editor's screen is projected into a `tuinix::Frame` the way the
`examples/tuinix.rs` projection does it: cells copied row by row, wide cells
carried with their width, continuation cells skipped, and the cursor taken
from `TerminalState::cursor()` when the terminal shows it. The projection is
then `put_frame`d into the host frame at the subwindow's origin, so the editor
paints over whatever the tree had there rather than showing through.

### The event loop

Today `App::run` blocks in the terminal's own event call, and a session that
is not pumped while that call blocks is a session that freezes. `termnix` is
built for the opposite shape: the caller owns the only poll loop, registers
`Session::fd()` with `Session::interests()`, and calls `Session::pump_io()`
when it is ready. So this feature is not a widget bolted onto the render
path; it is a second fd the loop has to watch, and the loop has to stop being
the one thing `tuinix` owns and become a poll over the host input fd, the
resize-signal fd, and the session's fd.

That is the structural change this RFC proposes, and it is why the editor
subwindow is its own proposal rather than a detail of a pane. mamediff ends
up with a loop in which the host input is forwarded to the session while it
is open, the session's events are drained every round so its queue cannot
grow, and mamediff's bindings are suspended until the editor exits.

### What comes back

The edited file is read and diffed against the file as it was written, and
that diff -- not the editor's buffer -- is the patch. Diffing what came back
against what went out is what makes the feature safe: an editor that rewrites
the file with different line endings, or a user who deletes everything and
writes something unrelated, produces a diff of exactly what changed, and an
unchanged buffer produces an empty diff and no patch at all.

### The editor lifecycle

The session's exit status is what ends the subwindow: on a clean exit the
rest of the feature runs, and on a non-zero one the subwindow closes and the
tree is left as it was. The child is shut down with `Session::shutdown()`
rather than dropped, so a quit that leaves a child alive cannot leave it
holding the PTY.

## Alternatives

**Pass the hunks as the editor's stdin and collect its stdout, as
`git add -e` does.** This is what `git add -e` actually does: the index goes
in, the edited index comes out, no temporary file exists at any point. It is
rejected because the file is the only thing an editor is guaranteed to be
able to save: many editors write to a file, and treating stdout as an
edited file is a second, less-tested path in every one of them.

**Keep the editor in the terminal's alternate screen and restore mamediff
when it exits, without a subwindow.** This is what `git commit` does, and it
is the smallest possible version of the feature: one more process attached to
the host terminal, no frame layout, no size negotiation. It is rejected
because it is the shape this component cannot take -- mamediff's screen is
replaced, not nested, and a subwindow inside mamediff is the reason the
feature lives here rather than as a git command the user runs.

**Open the file in the user's editor from another terminal, and let them
come back.** No PTY, no subwindow, no `termnix`: write the patch to a file,
print its path, and wait. It is rejected as not being the feature: the point
is staying in mamediff while editing.

**Embed an editor library (a small built-in line editor or a TUI).** This
avoids the PTY entirely, but it also makes "the external editor" not mean
the user's editor, which is the whole reason to shell out.

## Open questions

- **Does mamediff need a loop it owns, or can `tuinix` poll a second fd?**
  If the terminal type grows a poll that takes extra fds, the loop stays
  where it is and only the session is registered with it. The expected
  answer is that it does not today, so this RFC assumes an owned poll loop,
  but that assumption is what would decide how big the change is.
- **Which hunks are opened?** The cursor's node only, or every chunk under
  the cursor when it sits on a file? Opening every chunk of a file is what
  `git add -e` does to the index; opening one chunk is what the tree makes
  natural. The expected answer is the chunk the cursor is on, or all chunks
  when the cursor is on a file node.
- **What is the command?** A config key with the editor executable, read
  from the same JSONC as the bindings, or `$EDITOR`/`$VISUAL` with the config
  overriding it. The expected answer is the config key with `$EDITOR` as its
  default, since that variable is what every other tool reads.
- **Where does the returned patch go, index or work tree?** `add -e` writes
  the index; a hunk that was not yet staged has no reason to be in the index.
  The expected answer is that the patch lands wherever the chunk it came
  from already lives.
- **What does a crash while the editor is open leave behind?** The temporary
  file is mamediff's, so it can be removed on drop; a hard kill cannot run a
  destructor. The expected answer is a file under the user's cache directory,
  keyed by repository, cleaned when a new one is made.
- **Does the subwindow take every key, or are some mamediff's?** While the
  editor is open, a key is the editor's -- including Ctrl-C. The expected
  answer is that everything goes to the session and mamediff's bindings are
  suspended until it exits.
- **Is the subwindow a rectangle, or does it scroll?** The editor's grid can
  be taller than the window it is given, and `termnix` keeps scrollback that
  your caller has to trim. The expected answer is a fixed-size rectangle
  whose size the editor is told, and no scrolling: the editor draws to its
  own size, so there is nothing to scroll.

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
