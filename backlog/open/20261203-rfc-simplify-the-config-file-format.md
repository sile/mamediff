# RFC: Replace the key-binding config file with command-line flags

## Summary

mamediff stops shipping a configuration file. The behaviors that are
configuration today -- where the file holding the legend's show/hide state is
recorded, whether the legend starts hidden, whether the binding just pressed
is highlighted in it, and the `execute-command` actions `sile.jsonc` holds --
become command-line flags, and key bindings become code rather than data: the
set mamediff ships is the set it has, the same way `kk` has a fixed table.

What it changes is the contract that a user can rearrange mamediff from a file.
After this RFC, `-c`/`MAMEDIFF_CONFIG_FILE`, `configs/default.jsonc`, and the
JSONC parser and binding model mamediff has to carry for them are gone, and
what a user can still choose is what the command line names. The keys keep
working as they do today, with the same triggers, the same labels, and the same
"first matching binding wins" rule; what stops being possible is adding a
binding of one's own or editing a label in place.

The move off `mame` --
[20261203-plan-move-to-tuinix-08-and-drop-mame](20261203-plan-move-to-tuinix-08-and-drop-mame.md)
-- appears to have to move the binding config into mamediff first. This RFC
argues that the file should not be moved anywhere, so the move plan loses that
step rather than inheriting it.

## Motivation

The config file is not free, and the price is paid in the shape of the program.
`BindingConfig<Action>`, `Binding`, `BindingContextName`, the trigger strings
(`"C-c"`, `"<ESCAPE>"`, `"<UP>"`, …) and the matcher that turns a
`tuinix::Input` into one, the `{"env!": ..., "default": ...}` form `hide` uses,
and the `nojson` parsing of all of it exist so that a JSONC file can say what
`src/action.rs` already says. Moving off `mame` means porting every one of
them; deleting the file means deleting them instead, and `mamediff`'s
`[dependencies]` shrinks with them.

Telling is what the two shipped files disagree about. `default.jsonc` and
`sile.jsonc` bind the same actions to nearly the same triggers, but the
labels differ (`(↑)      [k,C-p]` against `(↑)`), the triggers differ (`s` and
`t` are dropped in one, `C-c` in the other), and the legend's `h`/`H` toggle
is written with two different cases. Neither is a configuration a user
asked for; they are one person's taste kept in two copies, and nothing in
either file needs to be a file.

`sile.jsonc` also shows what the file is actually used for: not rebinding, but
adding commands. `(C)ommit` is a `fish -c` line running `daberu` and
`git commit -F -`, and `(P)ush` is `git push origin $(...)`. Neither is
general-purpose configuration -- they are one author's workflow, and they are
in the shipped config only because the format is the only place a command can
be put. A `--` prefix command line does the same job in the invocation, where
the rest of one person's taste already lives.

## Design

The design is a fixed binding table in code and a small set of flags.

### Bindings in code

`Action` keeps its variants; the bindings move into the source as a constant
table, in legend order, of `(label, triggers, action)`, shaped like `kk`'s
[`EDIT_LEGEND`](https://github.com/sile/kk/blob/main/src/binding.rs) and
`resolve_edit`: one `match` over the `tuinix::KeyInput` that returns the
`Action`, and one list of legend rows. Each row is the whole row as the user
reads it -- the chord and the label -- so the legend is drawn from the same
table that dispatches, and the two cannot drift.

Applicability stays: a binding can still be filtered out of the legend by the
cursor's position (`Stage`, `Discard`, `Unstage`, `MoveUp`, `MoveDown`,
`Recenter`, `ToggleExpand`), because that rule is about the diff rather than
about the configuration. `Action::is_applicable` is unchanged.

### Flags

Every setting that was a file entry becomes a `noargs` flag, with the same
name it had in the file:

- `--hide-legend` (`MAMEDIFF_HIDE_LEGEND`), which is today
  `setup.action.hide` in `default.jsonc` and `KK_HIDE_LEGEND` in `kk`'s
  style; when present the legend starts hidden and `hide` is the whole of it,
  so the `labels`/`highlight_active_binding` entries stop being read.
- `--highlight-active-binding`, which is today
  `setup.action.highlight_active_binding` and is on in `sile.jsonc` only.
- `--prefix <CHORD> <COMMAND>`, repeatable, which adds an `ExecuteCommand`
  binding: for each one, the chord (in the same `"C-c"`/`"<UP>"` spelling the
  table uses) and a shell command line are added to the table, and the label
  is the chord followed by the command's first word, so a user can see the
  binding in the legend without writing a label. Where the label does not fit
  is a rendering question the legend's own box rules settle.

What the flags are not is a way to name a binding's label or its context. The
context is `@main` throughout the shipped files, and a flag that made a second
context reachable would be a config file with different syntax.

The `--prefix` command runs through the same `execute-command` path as today
(the executing frame first, then the command, then the stdout/stderr panes,
and a reload when it succeeds), which is the only behavior the flag needs to
preserve.

### What goes

`-c`/`--config` and `MAMEDIFF_CONFIG_FILE`, `configs/*.jsonc`, the
`nojson`-based parsing in `src/action.rs`, and, once the move off `mame`
lands, `BindingConfig`, `Binding`, and `BindingContextName`. `src/app.rs`
holds the binding table directly and `handle_event` reads it instead of
`self.config.get_bindings(&self.context)`, so the `context` field and the
`next_context` switch go with the file that made them worth having.

## Alternatives

**Keep the file and keep moving it into mamediff.** This is the status quo
with the `mame` types replaced by local ones -- the path
[20261203-plan-move-to-tuinix-08-and-drop-mame](20261203-plan-move-to-tuinix-08-and-drop-mame.md)
currently takes, and it puts the same parsing and matching code under a name
mamediff owns. It is rejected because the code is not worth owning: the two
files that use it are the author's taste, the format has no way to express a
command without a file, and every future change to `Action` would have to
keep the format's spelling and the code's enum in step.

**Keep the file for bindings, and add only a flag for the commands.** This is
the smaller change: `sile.jsonc`'s two commands move to the command line, and
the bindings and legend settings stay in the file. It is rejected because it
keeps the whole cost being paid -- the parser, the trigger matcher, the
context name, the `{"env!": ...}` form -- to keep the one part that is least
worth keeping, since the label is data that happens to live next to a
binding rather than something a user needs to choose.

**Read `$EDITOR`-style environment variables instead of flags.** It is
cheaper than a file and has a following, but each setting becomes two names
that can disagree, and the flags already have an environment form where a
setting wants one (`MAMEDIFF_HIDE_LEGEND`, matching `kk`'s `KK_HIDE_LEGEND`).

**Keep the file and treat it as stable once written.** This is the status quo,
and its cost is not in mamediff's users but in mamediff's code: the parser and
matcher are mamediff's to carry, test, and port off `mame`. Rejected for the
same reason as the first alternative.

## Open questions

- **Does `--prefix` earn its keep, or should the commands be hard-coded too?**
  `sile.jsonc`'s `(C)ommit` and `(P)ush` are one person's workflow, and
  hard-coding them would put a `daberu` dependency in mamediff. The expected
  answer is that the flag stays, because a command that runs inside the TUI is
  the one setting that cannot be spelled by a key mamediff already ships.
- **Which labels win when the two files disagree?** The plan has to pick one:
  `default.jsonc`'s `(↑)      [k,C-p]` (the chord in the label) or
  `sile.jsonc`'s `(↑)` (the chord in the legend's own column). The expected
  answer is `default.jsonc`'s, since it is the file a first-time user meets.
  The triggers of the two files also differ (`s`, `t`, `C-c`), and the same
  choice has to be made for them.
- **What does `--prefix` do when its chord is already bound?** `kk` makes an
  unbound key inert and reports it; mamediff today takes the first match. The
  expected answer is that a flag's binding is looked up after the built-in
  table, so a flag cannot shadow a shipped key, and a chord that collides is
  reported on startup rather than silently losing.
- **Does the migration need to keep reading an existing `MAMEDIFF_CONFIG_FILE`
  for a release?** A user with a config file today loses it on upgrade with no
  warning. The expected answer is that the file is dropped at once, with the
  release notes naming the flags that replace it, because a compatibility path
  is a parser kept alive for the release, which is the thing this RFC removes.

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
