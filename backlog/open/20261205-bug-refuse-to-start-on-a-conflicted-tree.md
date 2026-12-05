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
