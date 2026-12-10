# RFC: Re-read the diffs on a key press

## Summary

mamediff gains one key that re-reads both diffs from `git` and redraws the
tree, keeping the cursor on the node it was on when that node still exists.
The tree already does exactly this: `DiffTreeWidget::reload` clones the tree,
runs `git::unstaged_and_staged_diffs()`, rebuilds the nodes, restores the
open nodes, and walks the cursor to its nearest surviving relative. Today it
is only reached as the tail of `stage`, `discard`, and `unstage`, so the
reader can make it happen only by changing something first.

The feature is therefore the key, not the reload. What this RFC decides is
that the command gets one, which key it is, and that a reload that fails
leaves what is on screen alone. It answers `R` and `C-r` -- the letter a
reader reaches for and the control key a reader who does not want the shift
reaches for next, both of which are free because `r` is `Recenter`. Whether
`r` stays `Recenter` is a separate decision this RFC keeps open rather than
settles.

## Motivation

mamediff reads the repository once, at startup: `DiffTreeWidget::new` calls
`reload`, and after that the tree is only as fresh as the last key that
changed the index or the work tree. Every other change to the repository is
invisible until the program is restarted, and the edits mamediff is most
likely to race are the ones made right next to it.

The case is a second terminal. A reader has mamediff open on the left and a
shell on the right, edits a file in the editor the shell started, saves, and
switches back. The tree still shows the file as it was when mamediff
started -- the old line count, the old lines, and if the file was untracked
when mamediff started, no row for it at all. Restarting mamediff throws away
the cursor row, the expanded nodes and the scroll position, and the reader
who was three files down has to walk back. Doing it a few times an hour is
worse than not doing it: a stale tree that is cheap to refresh is one a
reader keeps current, and a stale tree that costs a restart is one they stop
trusting.

The second case is `git` itself, run beside mamediff: a `git stash`, a `git
checkout`, a `git commit --amend`. All of them change both sides at once, and
none of them is a stage or a discard, so mamediff today has no key that reads
the result.

The reload being already written is what makes the feature small: there is
no second reading path to keep in step with `stage`'s, because it is the same
one.

## Design

### The action

One variant, `Action::Reload`, and one row in `BINDINGS` beside the tree's
owner-side rows:

```rust
Binding {
    label: Some("(R)eload        [C-r]"),
    triggers: &[key(tuinix::KeyCode::Char('R')), ctrl('r')],
    action: Action::Reload,
},
```

The label is padded to the column the other labels end at, the way
`(s)tage`, `(D)iscard`, and `(u)nstage` are, so the legend stays a column.
`R` is uppercase for the same reason `H` is: the lowercase letter is taken,
and the case is what the label puts in brackets.

`C-r` is the second trigger, and it is written the way every other control
key in the table is (`C-c`, `C-l`, `C-p`, `C-n`, `C-b`, `C-f`): lowercase,
because the letter is the one the reader presses and control is what changes
its meaning, not shift. No other row claims `C-r`, so the two triggers cannot
disagree about what a press means.

The two share a row rather than taking one each because the legend is a row
per command and has only so many: a reload is one command with two ways to
call it, the way `q` has `ESC` and `C-c`. The label puts the brackets on `R`
and the control key after it, which is the order the `q` row also uses: the
key a reader learns first is the one that is marked.

`is_applicable` returns `true` unconditionally. Every other action is judged
by whether the cursor gives it something to act on, and a reload is not about
the cursor: it is worth running from the root, from a file, from a chunk, and
while both diffs are empty -- the empty case is exactly the one where the
reader has just `git add`ed everything in another window and wants to see it.
A greyed-out reload would be a key that is greyed out in the state it is most
wanted in.

### What it does

`App::handle_action`'s arm calls `self.tree.reload()` and nothing else: no
`scroll_if_need`, because a reload does not move the cursor of its own
accord, and no reset of `frame_row_start` or `prev_frame`, because the frame
is the same size as it was and only its rows changed. The redraw is the one
`handle_input` already does after every bound action.

`reload` is what keeps this from being a scroll bug. It walks the cursor to
its nearest surviving node when the one it was on is gone, so a reader on a
chunk of a file that someone else just staged lands on the file, a reader on
an untracked file that someone else just deleted lands on its parent, and a
reader whose whole tree emptied lands on the root. The expansion state is
restored by path, so the files the reader had open stay open. None of this is
new; the RFC is careful about it because it is what the key must not
regress.

### What a failure does

`reload` returns `Result<()>` and `git` can fail: a lock file another `git`
holds, a repository that is momentarily inconsistent, a failing command.
`App::run` returns the error and the `?` in `handle_action` would end the
program with the terminal restored, which for a refresh key is the wrong
answer: a tree that could not be re-read is still a tree the reader can read
and stage from, and the reason the key's reload failed is often a `git`
process that will be gone in a second.

So the reload arm catches the error, keeps the tree as it is, and hands the
message to the legend's bottom border, which is where the program already
has a place to say something without taking the screen: the border above it
already carries `(H)ide` or `s(H)ow`. The message replaces that title until
the next reload succeeds or another key is pressed. This is the one part of
the RFC that touches a widget, and it is small: the legend's title is not a
constant, so it becomes a field on `LegendWidget` set by the action.

The alternative -- `?` and exit -- is not hypothetical: it is what the three
stage-family arms do today, and they are maybe right to, since a stage whose
follow-up read failed did something and then lost track of it. A refresh
failed to do anything at all, which is the difference that decides this.

### What it does not do

It does not watch the repository or poll: a reload happens on a key and on
nothing else. A `git` in another window still needs the key, and a file
watcher is a library, a thread, and a story about what to do when the file
it was watching is gone -- a different RFC.

It does not touch the working directory, and it does not re-run
`git::is_available()`. mamediff is in the repository root from startup, and a
key that re-derived that on every press could move a running program into a
repository it was not started in.

It does not change what is read: it is `unstaged_and_staged_diffs()` again,
with the same options, so a reload and a restart produce the same tree.

## Alternatives

**Reload on every key press.** The tree is re-read before any action is
taken, so the state an action sees is never older than the last key. It is
rejected because it makes every `j` and `k` two `git diff` calls -- the
startup cost paid per keystroke -- and because it makes the cursor's meaning
unstable: a row that was moved under the action by a reload in another window
would be acted on at its new position, and `s` would stage something the
reader did not mean.

**Reload after every stage, discard, and unstage only, as today.** This is
the status quo and it costs no key. It is rejected because it is the reader
who decides when the state is stale, and the reader knows about edits
mamediff did not make. The key is the same reload moved to where the reader
is.

**Restart mamediff to refresh.** This is what readers do now, and it gives
the correct tree every time. It is rejected because it loses the cursor, the
scroll, and the expanded nodes -- the three things the reader has arranged in
the minutes before wanting a refresh -- and because it is a shell command,
which means leaving the screen to get back to it.

**A file watcher instead of a key.** `notify`-style watching re-reads when
the repository changes, with no key to press and nothing for the reader to
remember. It is rejected for this RFC and not on its merits: it is a new
dependency, a background thread feeding the poll loop, and a debounce, all of
which are bigger than the reload they would trigger. If it lands later, it
should be able to call the same key's handler.

**Overload `r`.** `r` is `Recenter` and recenter is one of the few keys
mamediff shares with `less` and `vim` -- both bind reload to a key of its own
and recenter to nothing, so there is no precedent to copy one way or the
other. Making `r` reload and moving recenter somewhere else would break the
habit of every reader who uses it, for a key that is one letter away. `C-r`
takes the reader who wanted no shift without touching `r`, which is why the
two rows of the design are enough. Whether `r` should still be the recenter
is the open question below, not the design.

## Open questions

- **Is `r` still `Recenter`?** The user this RFC is written for asks to
  avoid `r` if possible, and says so as a preference rather than a rule. The
  expected answer is yes for now: recenter is a key the reader has already
  learned, a reload that moves the view would be a recenter under another
  name, and with `R` and `C-r` both bound there is nothing left that `r`
  has to carry.
- **Should the failure message last until the next key, or until the next
  reload?** A message that lasts until any key is pressed is one the reader
  can miss by pressing the key after the one that failed. The expected
  answer is until the next reload, so the reader sees why the tree did not
  change -- but then it is a line that is only cleared by a key the reader
  may not press again.
- **Does the legend need a row for a reload at all?** A reload is a key that
  returns the program to where it started, and a legend has room for the
  rows a reader cannot discover alone. The expected answer is yes: it is a
  command with a scope (it reloads both sides, and it is what runs after a
  `git stash` in another window) that no other row suggests.
- **Should a reload keep the cursor's row position rather than its node?**
  `reload` keeps the node, which is right when a file grows a chunk and
  wrong when a file above the cursor is added: the reader who was on row 20
  is then on row 26. The expected answer is to keep the node -- it is what
  the tree does, it is what `stage` does, and a reload that moved the screen
  under a reader who was reading it would be worse than a row that shifted.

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
