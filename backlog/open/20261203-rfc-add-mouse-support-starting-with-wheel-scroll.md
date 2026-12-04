# RFC: Turn mouse reporting on in mamediff and let the wheel scroll the diff tree

## Summary

mamediff turns mouse reporting on and maps the wheel to the diff tree's
scroll, and nothing else: a wheel notch moves the view by a fixed number of
rows and leaves the cursor and the expanded nodes alone unless the cursor
would be left off screen, in which case it is put back on the row at the
edge of the frame that starts its level; every other mouse event -- press,
release, drag, motion -- is dropped where it is received. The first goal is a scroll a pointer can drive; clicks, selection,
and region scrolling are deliberately out of scope, so that the first mouse
support does not have to decide how a screen position maps back to a node.

What it changes is the contract that the only way to move through the diff
is a key binding. After this RFC, the wheel is a second way to scroll, it
works while the tree is being read, and it is listed in the legend. The key
bindings keep working exactly as they do today, since a wheel is not a
binding and an unbound-key press that arrives while the wheel is enabled must
still reach the bindings as before.

This RFC does not decide anything about clicks. That is left to a later item
and is named in `Alternatives` only as what this one leaves out.

It also does not decide how mamediff gets onto the newer `tuinix`, which it
assumes; the move is
[20261203-plan-move-to-tuinix-08-and-drop-mame](../closed/20261203-plan-move-to-tuinix-08-and-drop-mame.md),
and this RFC's first step is that item's last one.

## Motivation

A diff of a few thousand lines is read with the wheel on any other viewer --
`less`, `delta`, `git diff` in a pager -- and in mamediff the wheel does
nothing at all. The tree keeps following the cursor, so reading means
holding `j` or `C-n`: one key press per line, and `q`/`r`/`j` reach the
bindings only because the terminal never told mamediff a mouse existed. The
cheapest scroll in the terminal is the one the user already has their hand
on, and today it is the one that does nothing.

Nothing needs to be built to receive it. tuinix already decodes the SGR
mouse reports into `Input::Mouse(MouseInput)` and already has the call that
asks the terminal to send them, `TerminalDriver::enable_mouse_reporting()`;
mamediff simply never makes that call, so the terminal stays in the mode
where a wheel motion is consumed locally as terminal scrollback and an
unrecognized escape at worst. Enabling it is one call, and the wheel is then
already arriving as a parsed event.

## Design

The design is a mode switch and one new action, in that order.

### Enabling the mode

[20261203-plan-move-to-tuinix-08-and-drop-mame](../closed/20261203-plan-move-to-tuinix-08-and-drop-mame.md)
has to land first: until the move, `App` is built on `tuinix::Terminal`,
which has no method that enables the mode, and the move is what puts the
driver under mamediff's own loop. This RFC is written against the `tuinix`
release the move targets and does not repeat the move.
Once the move has landed, `App` enables mouse reporting when it is
constructed and the terminal is left reporting it for the life of the
process: `TerminalDriver::enable_mouse_reporting()` writes the mode the
decoder expects (`1000`, `1002`, `1006`), and the driver turns it back off
on drop.

It is on always, with nothing to turn it off. A flag for a user who needs
their terminal's own mouse handling back (a `Cmd+click` to open a URL, tmux's
copy mode) was considered and dropped: the wheel is the only thing mamediff
reads, so a click is left to the terminal whether the mode is on or not, and
an off switch is a switch most users never find and the rest never need.
The mode is what mamediff is, not a setting.

### The scroll action

Add `Action::ScrollUp` and `Action::ScrollDown`, with a `step` payload: how
many rows one notch moves the view. They are not `MoveUp` and `MoveDown`
under a different name. `MoveUp`/`MoveDown` move the cursor one row and then
move the view only if the cursor left it; a notch that moved the cursor by
one row would make the wheel a slow `j`. A notch moves the view by `step`
rows and leaves the cursor on its row, whatever that row is: a two-row chunk
and a forty-row chunk take the wheel the same distance, because the wheel
is a reading aid and not a tree walk.

What it may not leave behind is a cursor off screen. A cursor outside the
frame is a cursor the user cannot see while `s`, `D`, `u` and `t` still act
on it, so once the view has moved, a cursor the frame no longer contains is
moved back into it, to the row at the edge nearest where it went out: below
the frame it goes to the topmost row, above it to the bottom row. That row
is then walked to the start of its level -- up, past the lines and chunks
and files that are not the first row of what they belong to, to the first
row of the innermost node that starts the frame. Scrolling down past a
file's last line therefore lands the cursor on the first row of the next
file, not halfway down it: the cursor only crosses levels when the edge of
the frame cuts through one.

`App` keeps the view in `frame_row_start`; the scroll is
`frame_row_start = min(max(frame_row_start + step, 0), rows.saturating_sub(1))`,
where `rows` is `tree.rows()`, the number of rows the tree draws, followed by
the clamp of the cursor to the frame when it fell outside it. The rows
themselves are unchanged, so nothing about the diff's parsed form or its
expanded nodes is touched: a scroll is not a reload. `j`/`k` and `recenter`
are left exactly as they are; moving the cursor is still what moves it in
the ordinary case, and the wheel is the one thing that moves the view
first.

### Decoding the wheel

tuinix decodes a wheel notch as a `MouseInput` whose button is one of the
wheel cases, checked before the button cases, so the mapping is one `match`
arm in `App::handle_event`: a wheel up is `ScrollUp`, a wheel down is
`ScrollDown`, with a step of three rows, the pager default. The step is not
a setting, because there is no config file to hold it. Every other
`MouseInput` -- press, release, drag, and motion -- falls through to a branch
that returns `Ok(())` without rendering and without an error, so the added
mode costs nothing on a click and `<ESCAPE>` still means quit.

This is deliberately a match arm and not a binding: a wheel is not a key,
and the binding table is a table of keys, so a wheel row would teach it a
second kind of trigger for no user's benefit.

### The legend

Add one legend entry, without a chord, showing that the wheel scrolls. The
legend is the binding table read as rows,
[20261203-rfc-simplify-the-config-file-format](../closed/20261203-rfc-simplify-the-config-file-format.md)
having made it one table rather than a widget fed from a file. The scroll is
a `match` arm and not a row of that table, so this is one more row mamediff
lists beside the table, not a row inside it. It is drawn where the binding
rows are, and disappears together with them when the legend is hidden.
Its being a separate row and not part of an existing one is what keeps the
"show only what applies" rule: the scroll rows apply only when the tree is
longer than the screen.

## Alternatives

**Bind the wheel as `MoveUp`/`MoveDown`.** This is the smallest change --
no new action, no new payload, one more trigger -- and it is the one a reader
who has used `vim` with a mouse will expect. It is rejected because the
wheel then moves the cursor a row per notch, so a scroll decides which chunk
`s` stages, and two notches cover a different amount of the diff depending
on how long the rows under the pointer happen to be.

**Leave the cursor where it is, even off screen.** This is the purest form
of "scrolling is looking", and it is rejected because a cursor the frame
does not show is a chunk `s` will edit without the user seeing it. The rule
this RFC settles on -- the view moves first, and the cursor follows only
when it has to -- keeps `s` acting on something visible without making the
wheel a tree walk.

**Leave mouse reporting off and add faster key scrolls (`C-d`, `C-u`, `g`,
`G`).** This is defensible, and it is what a tool that wants to stay inside
the keyboard would do. It is rejected because the problem is not that
the keyboard is too slow to reach a line, it is that the hand on the mouse
expects a wheel to work in a diff viewer; the keys can be added anyway and
this RFC does not argue against them.

**Enable mouse reporting and implement clicks at the same time.** A click on
a tree row, mapped back to the node under it, is the natural next step and
would make this a "mouse support" RFC in the broad sense. It is rejected as
out of scope: mapping a screen row back to a node needs the render to record
which node each row came from, which is a change to `Canvas` and
`DiffTreeWidget` that has nothing to do with scrolling and would delay it.

**Use the urxvt (`1015`) and X10 (`9`) mouse sequences as well.** tuinix
enables both encodings today. That is a property of the driver, not of this
decision; the RFC pins only that the decoder's `Mouse` input is the thing
being mapped.

## Open questions

- **Does the mode break the terminal's own mouse handling badly enough to
  want an off switch?** Enabling `1000`/`1002` takes the wheel away from the
  terminal's scrollback and from tmux's copy mode. The expected answer is
  that it does not: the wheel is what mamediff is asking for, and a user who
  wants the terminal's scrollback back quits. A survey would settle it, not
  an experiment.
- **How many rows is one notch?** Three is the pager default and the number
  the plan should start with. It stays a constant: there is no config file
  after
  [20261203-rfc-simplify-the-config-file-format](../closed/20261203-rfc-simplify-the-config-file-format.md),
  and the step is not worth a flag of its own.
- **What scrolls when the legend is shown?** The legend and the preview
  occupy the right and the bottom of the frame; a wheel anywhere in the
  window scrolls the tree, including when the pointer is over the legend.
  Region-local scrolling is the click RFC's problem, since it needs the
  hit-testing that clause deliberately leaves out.
- **Does `frame_row_start` survive a reload?** `reload()` keeps the expanded
  nodes; it does not today restore the view. The expected answer is that the
  view is left alone, so a stage does not move it. The cursor is inside the
  frame whenever the view moves, so after a reload it keeps the screen row it
  had, and the next `MoveUp`/`MoveDown` scrolls the view to it as before.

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
