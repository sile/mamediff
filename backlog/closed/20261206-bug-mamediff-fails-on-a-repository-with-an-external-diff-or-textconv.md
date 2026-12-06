# Bug: mamediff cannot read a repository that sets `diff.external`, a textconv driver, or `color.diff`

## Summary

mamediff runs `git diff` and parses the answer, so the settings that decide
what `git diff` prints are settings it has to agree with. It passes none of
the options that pin them down. A repository whose config sets
`diff.external` or `GIT_EXTERNAL_DIFF`, an attribute file that sets a
textconv driver on a file, or a `color.diff = always` all replace the unified
diff with something else, and the program either fails before the first frame
or draws `Unreadable` rows where it used to draw the change.

The smallest input is a repository with one modified text file and
`diff.external` pointing at a program that prints anything but a diff.

The fix is the `--no-ext-diff`, `--no-textconv`, and `--no-color` options on
every `git diff` call, which is what
[20261203-rfc-speed-up-git-diff-on-large-repos](../closed/20261203-rfc-speed-up-git-diff-on-large-repos.md)
settled as a bug rather than as a speed-up, and as a step in
`20261203-plan-release-0-6-0`.

## Reproduction

In a repository with one committed file, a change to it, and an external diff
that prints a line of its own:

```shell
$ git init . && printf 'one\ntwo\n' > a.txt
$ git add . && git commit -m init
$ printf 'one\nTWO\n' > a.txt
$ printf '#!/bin/sh\necho "a line of my own"\nexit 0\n' > ext.sh && chmod +x ext.sh
$ git config diff.external "$PWD/ext.sh"
$ git diff
a line of my own
$ mamediff
```

The same happens with `GIT_EXTERNAL_DIFF` exported, with a `.gitattributes` of
`*.txt diff=mine` and `diff.mine.textconv` set to a program, and with
`git config color.diff always` -- the last one printing the same diff wrapped
in escapes that the parser does not strip.

## Observed behavior

With an output that has no line the parser knows, `FileDiff::parse` returns on
its first line:

```rust
        } else {
            return Err(Error::new(format!("unexpected git diff line: {line}")));
        };
```

`App::new` calls `git::unstaged_and_staged_diffs` behind `?`, so the error
leaves `main` and the process exits with status 1 before anything is drawn.

The `color.diff` case ends in that branch too, on the first escape sequence,
with a message nobody can act on from what it says.

A textconv driver whose output happens to start with a `diff ` line is the
worse case: [`FileDiff::Unreadable`] takes it, so the program opens and draws
rows that say the file cannot be read, for a file that has nothing wrong with
it.

## Expected behavior

The contract is that the output of `git diff` is the diff mamediff parses:
[`crate::diff`] is a parser of `git diff` output, and the only thing mamediff
asks of `git` is for that output. It does not ask, and cannot know, that the
user's configuration also decides what the output is.

mamediff should read what is in the tree, whatever is set. The rest of the
options it already pins for the same reason -- `--default-prefix`, so a
`diff.noprefix` setting cannot change the paths it reads -- so the rule is not
new here, only incomplete.

## Notes

The options are `--no-ext-diff`, `--no-textconv`, and `--no-color`. They go
on the two calls in `unstaged_and_staged_diffs`, the two in
`binary_file_diff`, and the two in `new_file_diff`; the last two are
`--no-index` calls and still consult the attributes, so textconv reaches them
too.

No behavior mamediff can show today is lost by these options. An external
diff's output is its own format, and a textconv's is a diff of a conversion
of the file, so neither is something mamediff can present as a change.

This is the half of the speed-up RFC that costs nothing; the rest -- the
process per untracked file, rename detection, the reload -- is out of that RFC
and waits on a measurement, and none of it is part of this fix, which changes
no output mamediff reads correctly today.

## Outcome

Fixed by pull request [#36](https://github.com/sile/mamediff/pull/36) (merged
as `574fb00`, the change itself in `387d4eb` and `42592df`). `git::DIFF_OPTIONS`
holds `--no-ext-diff`, `--no-textconv`, and `--no-color`, and a `diff_options`
helper inserts them after the subcommand; every one of the six calls this
report names goes through it, so a call added later cannot pass without them.

A fourth setting the report did not name was found while it was built:
`GIT_EXTERNAL_DIFF` is read by `git` even when `--no-ext-diff` is passed, so the
option covers the diff and the variable covers the environment. The variable is
now removed from every `git` call (`42592df`), not from mamediff's own
environment at startup, which is where the first commit of the branch had put
it: the commands are the only place that reads it, and dropping it there keeps
`main` from mutating the environment it was launched in.

`tests/e2e_diff_options.rs` opens a repository behind a PTY with each of the
four settings in force and checks the screen shows `+three`, the line the file
has. The textconv case converts the file to upper case rather than printing it
as it is, so a driver that was never consulted cannot pass for one that was.
The four cases are one test because `GIT_EXTERNAL_DIFF` is process-wide and the
test binary runs its tests in threads; a variable set by one case would be read
by another's `git`.

What this fix does not cover is a `git diff` that fails: the diagnostic prints
`git`'s stderr, which the variable would have rewritten, and no test reaches
that path because the scratch directories under the target tree are inside the
repository running the tests. The option and the variable are pinned all the
same; only the test is missing.
