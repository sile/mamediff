# Plan: Replace `orfail` with a local error type

## Goal

`orfail` is gone from `Cargo.toml` and from `src/`: every function that today
returns `orfail::Result<T>` returns `Result<T, mamediff::Error>`, the crate
defines that one `Error` and a short `Result` alias, and no `or_fail()`,
`or_fail_with()`, or `orfail::Failure` is left anywhere below `src/`.

The replacement is the plain `Result` and the `?` operator, with conversions
written as `From` impls -- **no** extension trait standing in for `OrFail`.
What `or_fail()` did at each site becomes one of: `?` with a `From` impl, `?`
after `map_err`, or an explicit `ok_or_else`/`match` where the message has to
be built from values only that site has.

Concretely, when this plan is finished:

- `Cargo.toml` lists no `orfail` and `Cargo.lock` has dropped it.
- `src/error.rs` holds the `Error` type and the `Result` alias; `src/lib.rs`
  has `pub mod error;`.
- `src/` has no trait, macro, or free function whose only job is "turn
  `None`/`Err` into `Error`"; every conversion is a `From` impl, a `map_err`
  closure at the call site, or an `ok_or_else`.
- `cargo build` and `cargo test` pass with the same behaviour as before: every
  failure message that reached the user (the `git` command failures, the
  "unexpected diff line" parse errors, the "invalid cursor" checks) still
  reads the same.
- `src/main.rs` still prints a `git` failure and exits non-zero, because
  `noargs::Result<()>` cannot carry `mamediff::Error` and the conversion is
  written down at the one place that needs it.
- `tests/` exercises at least one `Error` display string, so the messages are
  part of the tested contract.

## Steps

- [x] Read `orfail`'s surface as mamediff actually uses it -- `orfail::Result`,
      `orfail::Failure`, `or_fail()` on `Option` and `Result`, `or_fail_with(f)`
      on both, and `Failure` as the iterator item type in `src/diff.rs` and
      `src/git.rs` -- and list every call site with the values it needs to
      build its message in `## Notes`, before touching any code. That list is
      what says which sites are a bare `?`, which are a `map_err`, and which
      need `ok_or_else`.
- [x] Add `src/error.rs` with `pub type Result<T> = std::result::Result<T, Error>;`
      and an `Error` that owns a message plus, for a failed child process, the
      command line and stderr; implement `std::fmt::Display` and
      `std::error::Error`, and the `From` impls the `?` sites need
      (`std::io::Error`, `std::num::ParseIntError`, `std::str::Utf8Error`,
      `std::string::FromUtf8Error`).
- [x] Give `Error` the constructors its message shapes need -- at least one
      taking a context string and one taking the argv and stderr of a failed
      command -- so a call site passes the values it already has and nothing
      else. These are ordinary constructors, not a trait.
- [x] Convert `src/diff.rs` (the largest user: parse errors in
      `Diff`/`FileDiff`/`ChunkDiff` and the `Iterator::Item = Result<_, _>`
      impls), writing each former `or_fail()` as `?`, `map_err`, or, where the
      message names the offending line, `ok_or_else`/`map_err` with that line
      captured. Check that `cargo test` on the diff parser still passes with
      the messages unchanged.
- [x] Convert `src/git.rs`, including the join of the scoped threads, whose
      handles currently collapse to an `orfail::Result` vector; make the
      message of a failed `git apply --cached` still name the command and its
      stderr.
- [x] Convert `src/app.rs`, `src/canvas.rs`, and `src/widget_diff_tree.rs`, and
      change `src/main.rs`'s `App::new`/`App::run` calls so a `mamediff::Error`
      is turned into the `noargs` error path (or printed and `exit(1)`) at the
      one place that leaves the library.
- [x] Drop `orfail` from `Cargo.toml`, run `cargo build --all-targets` to find
      leftovers, and add the `tests/` cases for the `Error` display strings
      and, where practical, `tests/git.rs` for the failing-command message.
- [x] Grep `src/` for a trait, macro, or function that only exists to shorten
      these conversions and remove it: the plan is finished only once every
      `?` site that needs a custom message is written out at that site.

## Notes

- `orfail` did two things at once: it was the library's error type, and it
  shortened "turn this `Option`/`Err` into that error". Only the first is
  kept. The second becomes `From` where there is one obvious mapping (an
  `io::Error` is the same failure wherever it appears) and `map_err` or
  `ok_or_else` where the message depends on the call site, which is where
  `or_fail_with` was already being used.
- The conversion is mechanical but not trivial: `or_fail()` on an `Option`
  has no `From` to lean on, so each becomes `ok_or_else`, which is also where
  "invalid cursor" gets its message back; and `or_fail()` on a `Result` whose
  error type is not one of the `From` impls becomes `?` plus a `From`, or a
  `map_err`.
- `src/git.rs` holds the one error that carries structure rather than prose
  (the command line and its stderr). That is why `Error`'s command
  constructor takes the argv and stderr rather than a finished string: the
  formatting stays in one place while the call sites keep only the values
  only they have.
- The one place likely to get stuck is `src/git.rs`'s
  `std::thread::scope(...)` blocks, where the closure returns
  `orfail::Result<_>` and the joined handles are collected into
  `orfail::Result<Vec<_>>`. Rewriting that is mechanical once the alias
  exists, but the tests around `unstaged_and_staged_diffs` are the ones to
  run first after the change.
- If the plan turns out too big, the step to cut is the `tests/` addition
  (last part of step 7): the conversion and the `Cargo.toml` drop stand on
  their own, and the message tests can move to their own item.

## Outcome

Done in `3435e7d` (with the branch's commits `a2160e2`, `6b34a11`,
`d25f620`, `ee3f159`, and `5334e10`). `orfail` is gone from `Cargo.toml` and
`Cargo.lock`, `src/error.rs` holds the `Error` and the `Result` alias, and
`tests/error_display.rs` pins the command-failure and plain-message text.

The shape changed along the way. `Error` is a struct around a string rather
than an enum: no caller matches on it, since every error ends at `main`, and
the variants only grew the code that built them. The constructors take
`&str` and `&io::Error`, and `new` takes anything that displays. The one
place that had to change the user-visible text is `Error::dump_input`, which
is now a free-standing function taking the input, called before the error is
built rather than from it.
- `Option::or_fail()` on a value already matched as present -- the header-line
  parsers -- is not a failure at all, and became `expect` or the `take_line`
  helper, which reports a truncated diff once instead of per parser.
- The CI linter job now runs on stable only; `d25f620` also removed a
  needless borrow of a closure that the beta clippy flagged.
