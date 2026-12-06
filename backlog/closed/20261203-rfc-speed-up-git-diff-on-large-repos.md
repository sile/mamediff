# RFC: Decide how to make the `git diff` calls cheap enough for large repositories

## Summary

This RFC decides how to make mamediff open quickly in a large repository, and
it is **rejected in its entirety**. The three levers it would have weighed -- a
bound on the process mamediff spawns per untracked file, a bound on rename
detection, and a narrowing of the diff itself -- each change what the tree
shows, and the size of the gain none of them was measured. A change to the
tree's output has to be worth more than that before it is made, so all three
are deferred until a measurement asks for one, and this RFC is closed rather
than kept open for it.

One option was briefly part of this work and is not: `--no-ext-diff`,
`--no-textconv`, and `--no-color` on every call. It is not a speed-up when it
is argued honestly -- what it fixes is a repository mamediff cannot read, which
is
`20261206-bug-mamediff-fails-on-a-repository-with-an-external-diff-or-textconv`
-- so it is cut out of this RFC rather than carried by it.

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
2. Every untracked text file costs one more process: the `ls-files --others`
   output is handed to a scoped-thread loop that spawns
   `git diff --no-index /dev/null <path>` per file. A repository with a few
   thousand untracked files -- a build directory that is not in `.gitignore`,
   a vendored tree -- spawns a few thousand `git` processes on top of the
   other two.
3. Neither call passes an option that bounds what `git` does beyond the
   prefix, so rename detection runs by default and compares every removed
   file with every added one before anything is printed.

Which of the three is the slow one on a real repository is the question this
RFC cannot answer, and that is the reason it is rejected: every lever below is
a change to what the tree shows, and none of them is worth that until somebody
has timed the reload and can say which part of it is the wait.

## Design

Three levers, each a change to either a `git` invocation in `src/git.rs` or the
reload in `src/widget_diff_tree.rs`. A lever is adoptable only if the tree
still shows what it shows today, or the loss is stated where the user meets
it -- and the three below are the ones that fail that second test today.

### L2: bound the process-per-untracked-file loop

Today each untracked text file is one `git diff --no-index` process, spawned
from a loop that first reads the file to tell text from binary. Three shapes
were possible:

- **L2a**: bound it. The listing stays, and the per-file `--no-index` calls
  are capped by a constant in the source; beyond it, the files are listed as
  `added` with no content.
- **L2b**: batch it. git has no `--no-index` over many paths, so this means
  reading the files and building the `FileDiff::New` values in mamediff
  itself, with no subprocess per file.
- **L2c**: leave the listing but drop the content entirely, showing untracked
  files as a name-and-size line only.

L2b removes the cost rather than capping it, and pairs with a later "stage an
untracked file" feature, since that needs the content as well. It is also the
largest change of the three, and the one that most wants a measurement first.

### L3: bound rename detection

Pass `--find-renames` only when the repository is small, or pass a limit so
that git gives up detection above a threshold and reports delete plus add
instead. The second is a silent behaviour change: above the threshold a
rename shows as two entries.

### L4: narrow the diff itself

Restrict the diff: `--diff-filter` over a fixed set, or a path limit. This is
the lever that scales with repository size and the one with the most visible
loss, so it is last in any order: the tree would stop showing files that
changed.

### What the levers are ranked by

By what they cost in what the tree shows, L2b first, then L2a, then L3, then
L4. None of them is adopted here, because the ranking is not the question.

L3 and L4 change what the tree shows outright. L2a and L2c keep the listing
but stop showing the content of a file the user did not ask for, which is a
smaller loss, and L2b has no loss at all -- so L2b is the lever that would be
taken first if the measurement says the untracked loop is the wait. That is
where this RFC stops: it can rank them, and it cannot say which one is worth
it without a clock.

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
`status` replacement -- and it is closest to what this RFC ends up deciding.
The difference is that the levers are not refused for ever, only until the
measurement exists.

## Open questions

- **Which lever is the slow case actually paying for?** Timings of the two
  whole-repository calls, a count of the `--no-index` processes the untracked
  loop spawns, and timings of a staging reload, on a real large repository,
  would decide whether L2 or the reload is worth doing first. This is the
  question the rejection leaves open, and it is the first step of whatever
  item comes next: the measurement, before the design.
- **What is left of the reload after the fact?** The reload after a mutation --
  re-reading both diffs after a stage, an unstage, or a discard -- was a
  fifth lever in an earlier draft and is not in this one. It is the second
  full read of the repository in one keystroke, and it is the one lever that
  changes no `git` option. Whether it is a lever at all depends on the same
  measurement, and it is named here so the next item does not have to find it
  again.
- **Is a cheap listing followed by a full read worth it?** The idea is the
  obvious next step if no lever above makes a large repository open fast
  enough. It is a new state in `DiffTreeWidget` rather than a `git` option, and
  it pays off only after the levers above have been measured.

## Outcome

Rejected. None of the three levers is adopted, and none of them is ruled out
for good: each changes what the tree shows -- rename detection reported as a
delete plus an add, files dropped by a `--diff-filter`, the content of an
untracked file not shown -- and the size of the gain was never measured. The
effects are not in doubt, the benefit is, and a change to what the tree shows
needs both.

The rejection also cut this RFC down. The option it had ranked first,
`--no-ext-diff`, `--no-textconv`, and `--no-color` on every `git diff` call,
is not a speed-up and is not this RFC's to decide: what it fixes is a
repository that cannot be read at all, which is a bug of its own,
`20261206-bug-mamediff-fails-on-a-repository-with-an-external-diff-or-textconv`.
The two answers were tangled in one file -- leave out the external diff through
an option rather than keep it for speed -- and separating them is what left a
speed-up RFC that is only about speed, and a bug report that is only about what
mamediff can read.

The lever the RFC does not carry is the reload after a mutation. It was
written down as L5 in earlier drafts and it changes no `git` option, so it is
not a `git diff` call being made cheap; it is named in the open questions so
the next item starts from it rather than from nothing.

What comes next is a measurement rather than a design: timings of the two
whole-repository calls, a count of the `--no-index` processes the untracked
loop spawns, and a timing of a staging reload on a real large repository. The
item that holds it is written when there is a repository to run it on, and it
cites this one for the levers it does not need to argue again.
