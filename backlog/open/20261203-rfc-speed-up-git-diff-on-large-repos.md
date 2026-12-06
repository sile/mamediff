# RFC: Decide how to make the `git diff` calls cheap enough for large repositories

## Summary

This RFC decides the shape of the fix for `git diff` being slow on large
repositories, not the fix itself: it lays out the levers available -- the `git`
options mamediff does not pass today, the process-per-file path in
`src/git.rs`, and the reload after a mutation -- and argues each one, so that a
later plan can pick from them with the trade-offs already stated.

The contract it changes is the one that says a reload issues three `git`
invocations that do not depend on the repository's contents, plus one per
untracked text file. After this RFC is accepted, that can be narrowed by
options, or the second part can be made to vanish, as long as the tree the
user sees still says which files changed and which chunks of them.

The proposal leans towards the `git`-option route over the structural one:
the diff text keeps being read whole and parsed whole, and the cost is brought
down where it is paid -- in the subprocesses and in the options those
subprocesses receive -- rather than by making the parser lazy.

## Motivation

Opening mamediff in a large repository -- one with tens of thousands of
tracked files -- waits noticeably before the first frame, and every stage,
unstage, and discard waits again, because each one reloads the whole tree.

The cost is paid in three places, all of them on the reload path:

1. `unstaged_and_staged_diffs` runs `git diff --default-prefix` and
   `git diff --cached --default-prefix` over the whole work tree and index,
   reads both outputs whole into a `String`, and parses them whole. Nothing
   about the screen changes this: the parser sees every file and every line,
   expanded or not.
2. Every untracked file costs one more process: the `ls-files --others`
   output is handed to a scoped-thread loop that spawns
   `git diff --no-index /dev/null <path>` per file. A repository with a few
   thousand untracked files -- a build directory that is not in `.gitignore`,
   a vendored tree -- spawns a few thousand `git` processes on top of the
   other two.
3. Neither call passes an option that bounds what `git` does beyond the
   prefix. A repository with `diff.external`, `diff.<driver>.textconv`, or
   `GIT_EXTERNAL_DIFF` set gets an extra process per file; rename detection
   runs by default, so `git` compares every removed file with every added one
   before it prints anything; and `color.diff = always` produces output the
   parser refuses.

The last one is worth stating plainly: today whether mamediff opens in a
repository depends on settings mamediff never looks at and cannot see, and
the way to find out is to open it and read the error.

## Design

The design is a set of independent levers, each one a change to either the
`git` invocation in `src/git.rs` or the reload in `src/widget_diff_tree.rs`,
with the rule that a lever is adopted only if the tree still shows what it
shows today, or the loss is stated where the user meets it. They are listed
cheapest to most invasive; a later plan can take any subset, provided the
subset is stated.

### L1: close the configuration holes

Pass `--no-ext-diff`, `--no-textconv`, and `--no-color` on every `git diff`
call. These are not speed options: they remove the ways a caller's config can
make one `git diff` cost many processes, or produce text the parser cannot
read. They change no output mamediff can currently show, since an external
diff's and a textconv's output is not a unified diff.

This lever is not a trade-off. A `git diff` mamediff cannot read is a
reload that fails, and mamediff already refuses to start on one; narrowing
the call is how it stops depending on configuration it never sees.

`--no-renames` is deliberately not here: turning detection off for the
repositories where it is costly is L3, and turning it off everywhere changes
what the tree shows.

### L2: stop the process-per-untracked-file loop

Today each untracked text file is one `git diff --no-index` process, spawned
from a loop that first reads the file to tell text from binary. Three shapes
are possible, listed in order of preference:

- **L2a**: bound it. The listing stays, and the per-file `--no-index` calls
  are capped (a constant or a value read from configuration; beyond it, the
  files are listed as `added` with no content). The tree still says which
  files are untracked; the content of the excess is not shown until it is
  asked for.
- **L2b**: batch it. git has no `--no-index` over many paths, so this means
  reading the files and building the `FileDiff::New` values in mamediff
  itself, with no subprocess per file. This moves the work off the process
  table.
- **L2c**: leave the listing but drop the content entirely, showing untracked
  files as a name-and-size line only.

L2b is the one that removes the cost rather than capping it, and it is the
one that pairs with a later "stage an untracked file" feature, since that
already needs the content.

### L3: bound rename detection

Pass `--find-renames` only when the repository is small, or pass a limit so
that git gives up detection above a threshold and reports delete plus add
instead. The second is a silent behaviour change: above the threshold a
rename shows as two entries. A threshold that is not git's own is where the
question starts, and it is why this lever is below L2.

### L4: narrow the diff itself

Restrict the diff: `--diff-filter` over a fixed set, or a path limit. This is
the lever that scales with repository size, and it is the one with the most
visible loss, so it is last: the tree would stop showing files that changed.

### L5: avoid the reload after a mutation

`stage`, `unstage`, and `discard` each call `reload()`, which re-reads both
diffs and rebuilds the tree. The reload is what makes the tree true, and it
is also the second full read of the repository in one keystroke.

What replaces it is not obvious, which is why this lever is below L2 rather
than first. Removing the altered node from the local tree is wrong for a
file: a staged file leaves the unstaged side and joins the staged one, and
an altered chunk inside a file leaves that file with one fewer chunk, still
in the same phase, with the counts in its own row changed. Putting either
right without git means editing the file row the chunk is under, and the
tree has a node for a file and a node for a chunk but no way to reach the
file from the chunk it is altering.

Two shapes are worth trying:

- **L5a**: keep the reload but read only the phase that was altered. The
  patch is one file's, applied to the index or to the work tree, so the other
  phase's `git diff` is a second read for no reason. Reading only the altered
  side halves the cost without changing what the tree decides, and the
  unread phase keeps the files the last read gave it.
- **L5b**: rebuild the altered file from the patch that was applied. The
  patch is all or nothing, so it either succeeded and the file's new content
  is known, or it failed and the reload is the answer. Where the file lands
  is still the question L5 asks above, so this is the lever that waits.

Each is a way of arriving at what a reload would have shown, and that is the
standard both are held to: a test that stages a chunk and compares the tree
against a freshly opened one is how it is checked.

L5a is the one whose loss is easy to state and easy to miss. A `git apply`
run by anything but mamediff can have changed the other side too -- a hook, a
filter -- and the tree would keep showing the file it read before. The reload
today cannot miss that, and whatever replaces it has to say whether it cares.

### The levers, ranked

By what is safe to adopt and what it buys, L1 first, L2 next, then L5a. The
rest wait until there is a measurement that asks for them.

L1 is unconditional. L2b is the largest single win, since it removes a
process per untracked file -- thousands of them in the case the report is
about -- and L5a is the smallest change of the set, since it is one branch in
`reload`. L3 and L4 are the ones that change what the tree shows, and they
wait on a size that nobody has measured.

## Alternatives

**Lazy parsing.** Parse a file's diff only when its node is expanded. This is
the obvious answer to "the parser walks everything", and it is rejected: it
splits `Diff` into a parsed part and an unparsed tail, so every consumer of
`Diff` -- `to_patch`, `can_stage_or_discard`, the restoring of expanded state
across a reload -- would have to handle both shapes. The parser's work is CPU
on text git already produced; the cost of making it lazy is a permanent
complexity in the type the rest of the crate is written against.

**Stream the diff text instead of holding it.** Do not keep the git output
as a `String`; feed it to the parser as it arrives. This removes the peak
memory of the whole diff, but not the total bytes read, and the parser still
visits every line. Worth keeping in mind for memory; not what makes the
large-repository case slow.

**Use a library instead of the `git` binary.** A pure-Rust diff and index
reader would avoid the subprocess cost entirely. Rejected on the same grounds
as earlier dependency work: a work-tree and index reader is a large amount of
code and a large surface to keep correct, for a program whose job is to drive
`git`.

**Do nothing and document it.** Tell the user that mamediff is for small
repositories. This is defensible -- the tool is a diff editor, not a
`status` replacement -- and it is the alternative this RFC would be turned
down for. It is included so a reader can choose it knowingly.

## Open questions

- **Which lever is the slow case actually paying for?** Timings of the two
  whole-repository calls, a count of the `--no-index` processes the untracked
  loop spawns, and timings of a staging reload, on a real large repository,
  would decide whether L2 or L5a is worth doing first. L1 is not in the
  question: it costs nothing and it can be done now. The expected answer for
  the other two is L2, but it has not been measured, and nothing here is
  worth arguing about less than the clock.
- **Is a bound on the untracked list a constant or a knob?** mamediff has no
  configuration file since
  [20261203-rfc-simplify-the-config-file-format](../closed/20261203-rfc-simplify-the-config-file-format.md),
  and adding a key back for this is a decision of its own. A constant
  committed in the source answers L2a with no new surface.
- **Is a cheap listing followed by a full read worth it?** The contract this
  RFC changes allows the reload to be split that way, and the idea is the
  obvious next step if L2 and L5a do not make a large repository open fast
  enough. This RFC does not design it, and it is not one of the levers: it is
  a new state in `DiffTreeWidget` rather than a `git` option, and it only
  pays off once the levers above have been measured.
- **What does a bounded untracked list look like when the bound is hit?** L2a
  says the excess is listed without content; whether it says so in the node
  text or in the legend is undecided.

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
