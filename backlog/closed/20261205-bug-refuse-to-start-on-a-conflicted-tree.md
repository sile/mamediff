# Bug: mamediff refuses to start when the repository has an unresolved merge

## Summary

Starting mamediff in a repository that is in the middle of a merge, a rebase,
or a cherry-pick of a tag exits with `error: unexpected git diff line: diff
--cc src/app.rs` and draws nothing. The unstaged diff of such a repository
holds a combined diff (`git diff` against more than one parent), and the
parser only knows the `diff --git a/<path> b/<path>` header. A conflicted
working tree is exactly when a reviewer wants to look at what changed, so the
program turns its back on the one state it exists for.

## Reproduction

In a repository with a conflict, start mamediff with no arguments:

```shell
$ git merge other-branch   # leaves src/app.rs conflicted
$ mamediff
error: unexpected git diff line: diff --cc src/app.rs
$ echo $?
1
```

The same happens from a rebase. `git diff` in that state prints

```text
diff --cc src/app.rs
index ccf5989,e1b9b86..0000000
--- a/src/app.rs
+++ b/src/app.rs
@@@ -8,12 -10,14 +8,15 @@@ use crate::
```

where a normal diff prints one `diff --git` header per file and a `-`/`+` pair
per hunk.

## Observed behavior

`FileDiff::parse` accepts two headers, `diff --git a/` and `diff --git "a/`,
and returns on anything else:

```rust
        } else {
            return Err(Error::new(format!("unexpected git diff line: {line}")));
        };
```

`App::new` calls `git::unstaged_and_staged_diffs` behind `?`, so the error
leaves `main` and the process exits before the first frame is drawn. There is
no way to see the parts of the tree that are not conflicted, and no flag to ask
for one.

## Expected behavior

A repository with unresolved conflicts is a repository mamediff can read. The
conflicted file should be shown as a file whose chunks are marked conflicted,
rather than stopping the program. What exactly a combined diff should turn into
-- one chunk per side, a chunk carrying the conflict markers, or a row that
says the file is conflicted -- is a decision this report does not make; the
contract it points at is only that mamediff opens in a repository `git diff`
can describe.

One thing is clear either way: an input the parser cannot represent should not
be the end of the program. A file mamediff cannot read a hunk from is worth a
row that says so, whatever the decision about the combined diff itself turns
out to be.

## Notes

- The combined diff is not the only shape missing. `diff --cc` and `diff
  --combined` (for an octopus merge) both have three `@` in the hunk header and
  one `-`/`+` column per parent, so a parser that learns `--cc` alone leaves
  the next one to fail the same way.
- Whether a conflicted file can be staged or discarded is part of the same
  question: the patch `Diff::to_patch` builds is replayed with `git apply`, and
  a combined diff does not round-trip through it.
- Because the answer changes what mamediff shows for an input it used to
  refuse, the decision about the combined diff is an `rfc`, not a bug fix. The
  half of the report that is a bug -- one unreadable file ending the program --
  can be fixed on its own.

## Outcome

Fixed as far as this report is a bug, and implemented by pull request
[#35](https://github.com/sile/mamediff/pull/35) (merged as `3d5a5b5`, the
change itself in `29b30b8`). A block the parser cannot read is skipped up to
the next file header and shown as one row that says which file it is and why
it cannot be read; the files around it are read as before.

The combined diff stays unread rather than partly read, and the reason is
this report's own: what a combined diff should show is a decision for an RFC,
and this fix does not make it. `FileDiff::Unreadable` carries the path, a
reason, and the header that introduced the block; its `chunks()` is empty, so
it draws one row and no `…` mark -- that mark means a closed node with
children, and this node has none.

`FileDiff::can_alter` is new and answers `false` for the unreadable file.
`DiffTreeNodeContent::can_alter` delegates to it instead of answering `true`
for every file, so stage, discard, and unstage are turned off on that row.
`FileDiff::to_patch` refuses such a file as well, rather than leaving the
refusal to a caller that might not ask.

Two shapes this report did not name were found while it was built, and both
ended the program the same way:

- **`* Unmerged path <path>`**, which is what the staged side prints for a
  conflicted file. It is a row too.
- **`diff --combined`**, the octopus merge's header, which a parser taught
  only `diff --cc` would have left to fail as the first one did.

A third was a mistake of the implementation rather than of the report:
`diff --cc` writes its path without the `a/` prefix, and assuming the prefix
made the row name a file that does not exist. The end-to-end harness caught
it; the unit tests had used a prefixed path they made up.

What this fix leaves to the RFC is the shape of the row itself. It says the
file is unreadable and names the header; it does not show the conflict
markers, and it carries no chunk for stage, discard, or unstage to build a
patch from.

`a_conflicted_tree_opens_and_says_which_file_is_unreadable`
(`tests/e2e_conflict.rs`) opens a repository `git merge` left conflicted and
reads the row off the screen, and
`an_unreadable_file_cannot_be_staged_but_the_one_below_it_can` stages the
plain file beside it, so the tree around the conflict is not disabled with
it.
