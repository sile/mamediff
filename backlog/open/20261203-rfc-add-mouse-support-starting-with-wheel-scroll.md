# RFC: Turn mouse reporting on in mamediff and let the wheel scroll the diff tree

## Summary

mamediff turns mouse reporting on and maps the wheel to the diff tree's
scroll, and nothing else: a wheel notch moves the view by a fixed number of
rows without moving the cursor or changing what is expanded, and every other
mouse event -- press, release, drag, motion -- is dropped where it is
received. The first goal is a scroll a pointer can drive; clicks, selection,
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

It also does not decide how mamediff gets onto tuinix 0.8, which it assumes;
the move is
[20261203-plan-move-to-tuinix-08-and-drop-mame](20261203-plan-move-to-tuinix-08-and-drop-mame.md),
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

[20261203-plan-move-to-tuinix-08-and-drop-mame](20261203-plan-move-to-tuinix-08-and-drop-mame.md)
has to land first: until the move, `App` is built on `tuinix::Terminal`,
which has no method that enables the mode, and 0.8 is the version the move
targets. This RFC is written against 0.8 and does not repeat the move.
On 0.8, `App` enables mouse reporting when it is constructed and the terminal
is left reporting it for the life of the process. On tuinix 0.8 -- the version
this RFC assumes, since the move off mame and tuinix 0.3 is the item that
this one is built on -- `TerminalDriver::enable_mouse_reporting()` writes the
mode the decoder expects (`1000`, `1002`, `1006`), and the driver turns it
back off on drop. On 0.3 the same call exists and sets the same modes, so
the step is the same call in the same place; what changes is which type owns
it, not what is written to the terminal.

Enabling it unconditionally is a change to every user, so it is a one-line
step in the config file that runs before the first frame: an `init-mouse`
action, or the `enable_mouse_reporting()` call made from the existing
`--cursor` argument, so that a user who needs their terminal's own mouse
handling back (a `Cmd+click` to open a URL, tmux's copy mode) can turn the
mode off from the command line, without a new config format. The RFC leaves
the choice of the two to the plan; what it fixes is that the mode is on by
default and that turning it off is a command-line flag, not a hidden setting.

### The scroll action

Add `Action::ScrollUp` and `Action::ScrollDown`, with a `step` payload: how
many rows one notch moves the view. They are not `MoveUp` and `MoveDown`
under a different name. `MoveUp`/`MoveDown` move the cursor and then move the
view only if the cursor left it; a wheel notch that moved the cursor would
make the wheel a slow `j`, and would change what `s` and `D` act on as a
side effect of scrolling. `ScrollUp`/`ScrollDown` move the view and leave
the cursor where it is, so the cursor can be off screen, and the scroll is
clamped to the tree: a scroll past the top or the bottom does nothing rather
than moving the cursor back into view.

`App` keeps the view in `frame_row_start`; the scroll is
`frame_row_start = min(max(frame_row_start + step, 0), rows.saturating_sub(1))`,
where `rows` is `tree.rows()`, the number of rows the tree draws. The rows
themselves are unchanged, so nothing about the diff's parsed form or its
expanded nodes is touched: a scroll is not a reload.

### Decoding the wheel

tuinix decodes a wheel notch as a `MouseInput` whose button is one of the
wheel cases, checked before the button cases, so the mapping is one `match`
arm in `App::handle_event`: a wheel up is `ScrollUp`, a wheel down is
`ScrollDown`, with the step from the config's `setup` (default: three rows,
the pager default). Every other `MouseInput` -- press, release, drag, and
motion -- falls through to a branch that returns `Ok(())` without rendering
and without an error, so the added mode costs nothing on a click and
`<ESCAPE>` still means quit.

This is deliberately a match arm and not a binding: putting the wheel in
`configs/default.jsonc` would mean teaching the binding format a second kind
of trigger, which is a much larger change than this one, and a user cannot
want an unbindable wheel more than they want a wheel.

### The legend

Add one legend entry, without a chord, showing that the wheel scrolls. Under
this RFC's predecessor, the legend is a list of rows supplied by the widget,
not one fixed string, so this is one more row in the list mamediff builds,
and it disappears together with the other rows when the legend is hidden.
Its being a separate row and not part of an existing one is what keeps the
"show only what applies" rule: the scroll rows apply only when the tree is
longer than the screen.

## Alternatives

**Bind the wheel as `MoveUp`/`MoveDown`.** This is the smallest change --
no new action, no new payload, one more trigger -- and it is the one a reader
who has used `vim` with a mouse will expect. It is rejected because the
wheel then moves the cursor, so a scroll decides which chunk `s` stages.
Scrolling is looking; it should not be able to change what the next command
acts on.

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

- **Does the mode break the terminal's own mouse handling badly enough to be
  off by default?** Enabling `1000`/`1002` takes the wheel away from the
  terminal's scrollback and from tmux's copy mode. The expected answer is
  that it is on by default, with the flag to turn it off, because the
  alternative -- a feature most users never find -- is worse; a user survey
  would settle it, not an experiment.
- **How many rows is one notch?** Three is the pager default and the number
  the plan should start with; whether it should be configurable, and through
  which of the two config paths named under `How the levers combine` in the
  git-diff RFC, is undecided.
- **What scrolls when the legend is shown?** The legend and the preview
  occupy the right and the bottom of the frame; a wheel anywhere in the
  window scrolls the tree, including when the pointer is over the legend.
  Region-local scrolling is the click RFC's problem, since it needs the
  hit-testing that clause deliberately leaves out.
- **Does `frame_row_start` survive a reload?** `reload()` keeps the expanded
  nodes; it does not today restore the view, and after a scroll the cursor
  can be off screen, so a reload that clamps the view to the cursor would
  undo the scroll. The expected answer is that the view is left alone, and
  that the next `MoveUp`/`MoveDown` scrolls it back to the cursor through the
  existing `scroll_if_need`.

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
