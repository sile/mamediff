# RFC: Decide how to make the `git diff` calls cheap enough for large repositories

## Summary

This RFC decides the shape of the fix for `git diff` being slow on large
repositories, not the fix itself: it lays out every lever available -- the
`git` options mamediff does not pass today, the process-per-file paths in
`src/git.rs`, and the caller's configuration that changes how expensive a
`git diff` is -- and argues each one, so that a later plan can pick from them
with the trade-offs already stated.

The contract it changes is the one that says a reload issues at most three
`git` invocations over the whole repository. After this RFC is accepted, the
reload path is allowed to be narrowed by options, bounded by a limit, or
split into a cheap listing plus a later full read, as long as the tree the
user sees still says which files changed and which chunks of them.

The proposal leans towards the `git`-option route over the structural one:
the diff text keeps being read whole and parsed whole, and the cost is brought
down where it is paid -- in the subprocesses and in the options those
subprocesses receive -- rather than by making the parser lazy.

## Motivation

Opening mamediff in a large repository -- one with tens of thousands of
tracked files -- waits noticeably before the first frame, and every stage,
unstage, and discard waits again, because each one reloads the whole tree.

The cost is paid in three places, all of them on the reload path in
`src/git.rs`:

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
3. Neither call passes an option that bounds what `git` does. A repository
   with `diff.external`, `diff.<driver>.textconv`, or `GIT_EXTERNAL_DIFF` set
   gets an extra process per file; rename detection runs by default; and a
   `color.diff = always` produces output the parser has to refuse or misread.

The last one is worth stating plainly: today how fast mamediff is in a
repository depends on settings mamediff never looks at and cannot see.

## Design

The design is a set of independent levers, each one a change to the `git`
invocation in `src/git.rs`, with the rule that a lever is adopted only if the
tree still shows what it shows today, or the loss is stated in the config and
in the README. They are listed cheapest to most invasive; a later plan can
take any subset, provided the subset is stated.

### L1: close the configuration holes

Pass `--no-ext-diff`, `--no-textconv`, and `--no-color` on every `git diff`
call. These are not speed options: they remove the ways a caller's config can
make one `git diff` cost many processes, or produce text the parser cannot
read. They change no output mamediff can currently show, since an external
diff's and a textconv's output is not a unified diff.

`--no-renames` is deliberately not here: it is a visible behaviour change and
is L3.

### L2: stop the process-per-untracked-file loop

Today each untracked file is one `git diff --no-index` process. Three shapes
are possible, listed in order of preference:

- **L2a**: bound it. The listing stays, and the per-file `--no-index` calls
  are capped (a config value such as `untracked.max_files`; beyond it, the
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
rename shows as two entries. That belongs in the config as an explicit
setting, defaulting to git's own default, with the README stating what the
change looks like.

### L4: narrow the diff itself

Let the config choose a reduced reload: `--diff-filter` over a fixed set, or
a path limit. This is the lever that scales with repository size, and it is
the one with the most visible loss.

### L5: avoid the reload after a mutation

`stage`, `unstage`, and `discard` each call `reload()`, which re-reads both
diffs. Instead, the node that was altered can be removed from the local tree
after a successful `git apply`, without asking git again. This is clearly
correct for the common case, and the reload can be kept for the failure path.

L5 changes no output and scales with nothing, so it is the lever with the best
ratio; it is listed last only because it is the one that touches
`DiffTreeWidget` rather than `git.rs`.

### How the levers combine

L1 is unconditional. L5 is independent. L2, L3, and L4 are the size-dependent
ones and are where a config knob is justified. The RFC does not decide the
subset; `Open questions` names what would.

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

**`--diff-filter` unconditionally.** Restrict the diff to modified and added
files and never show deletes or renames. This is the simplest large win and
what a reader will think of, but it silently drops entries the tree is
supposed to show, so it belongs behind a config, which is L4.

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

- **Which lever is the slow case actually paying for?** Timings of the three
  calls in `unstaged_and_staged_diffs`, and a count of the `--no-index`
  processes the untracked loop spawns, on a real large repository would decide
  whether L2, L3, or L4 is worth doing first. The expected answer is L2 and
  L5, but it has not been measured.
- **Does the JSONC config take new keys, or does mamediff read `git config`?**
  The config file is the user-facing place today, but a rename limit and a
  diff filter are properties of the repository, not of key bindings. Reading
  `mamediff.*` from `git config` keeps per-repository settings where the
  repository is; extending the JSONC keeps one file. Neither is clearly
  better.
- **What does a bounded untracked list look like when the bound is hit?** L2a
  says the excess is listed without content; whether it says so in the node
  text or in the legend is undecided.
- **Is L5 correct after a stage of one chunk?** `git apply` is all or nothing
  per invocation, but removing one node shifts the indices of its siblings.
  The expected answer is yes, and the chunk shift is what a test should pin.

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
