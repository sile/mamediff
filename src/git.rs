use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    str::FromStr,
};

use crate::{
    diff::{ContentDiff, Diff, FileDiff, Mode},
    error::{Error, Result},
};

/// The options every `git diff` call passes, so that nothing the
/// repository's configuration says can change the text this crate reads.
///
/// `diff.external` and `GIT_EXTERNAL_DIFF` replace the diff with a program's
/// own output, a textconv driver replaces the file with a conversion of it,
/// and `color.diff` wraps the lines in escapes: none of the three is a diff
/// [`crate::diff`] can read, and each one used to end the program or draw an
/// unreadable row. `GIT_EXTERNAL_DIFF` is also removed from the environment
/// of every `git` call, which the option alone does not do: the variable
/// would otherwise still be read by the diagnostic a failed command prints.
/// `--default-prefix`, which the calls beside these pass, is there for the
/// same reason, so that `diff.noprefix` cannot change the paths either.
const DIFF_OPTIONS: [&str; 3] = ["--no-ext-diff", "--no-textconv", "--no-color"];

/// Whether `git` runs here and the current directory is inside a
/// repository.
///
/// On success the current directory is moved to the repository root, so this
/// doubles as the first step of starting up.
pub fn is_available() -> bool {
    // Check if `git` is accessible and we are within a Git directory.
    let Ok(root_dir) = call(&["rev-parse", "--show-toplevel"], true) else {
        return false;
    };
    std::env::set_current_dir(root_dir.trim()).is_ok()
}

/// Applies `diff` to the index, moving its changes from the unstaged side
/// to the staged side.
pub fn stage(diff: &Diff) -> Result<()> {
    let patch = diff.to_patch()?;
    call_with_input(&["apply", "--cached"], &patch)?;
    Ok(())
}

/// Applies `diff` backwards to the index, moving its changes from the
/// staged side to the unstaged side.
pub fn unstage(diff: &Diff) -> Result<()> {
    let patch = diff.to_patch()?;
    call_with_input(&["apply", "--cached", "--reverse"], &patch)?;
    Ok(())
}

/// Applies `diff` backwards to the working tree, throwing the changes
/// away.
pub fn discard(diff: &Diff) -> Result<()> {
    let patch = diff.to_patch()?;
    call_with_input(&["apply", "--reverse"], &patch)?;
    Ok(())
}

/// Reads the unstaged and the staged diffs, in that order.
///
/// Untracked files are appended to the unstaged diff as [`FileDiff::New`],
/// because `git diff` does not show them on its own.
pub fn unstaged_and_staged_diffs() -> Result<(Diff, Diff)> {
    let (mut unstaged_diff, staged_diff, untracked_files) = std::thread::scope(|s| {
        let unstaged_diff_handle = s.spawn(|| {
            let output = call(&diff_options(&["diff", "--default-prefix"]), true)?;
            Diff::from_str(&output)
        });
        let staged_diff_handle = s.spawn(|| {
            let output = call(
                &diff_options(&["diff", "--cached", "--default-prefix"]),
                true,
            )?;
            Diff::from_str(&output)
        });
        let untracked_files_handle = s.spawn(|| {
            let output = call(&["ls-files", "--others", "--exclude-standard"], true)?;
            output
                .lines()
                .map(parse_maybe_escaped_path)
                .collect::<Result<Vec<_>>>()
        });

        let unstaged_diff = unstaged_diff_handle
            .join()
            .unwrap_or_else(|e| std::panic::resume_unwind(e))?;
        let staged_diff = staged_diff_handle
            .join()
            .unwrap_or_else(|e| std::panic::resume_unwind(e))?;
        let untracked_files = untracked_files_handle
            .join()
            .unwrap_or_else(|e| std::panic::resume_unwind(e))?;

        Ok::<_, Error>((unstaged_diff, staged_diff, untracked_files))
    })?;

    std::thread::scope(|s| {
        let mut handles = Vec::new();
        for path in &untracked_files {
            handles.push(s.spawn(move || {
                let content = std::fs::read(path).ok();
                if content.is_some_and(|c| std::str::from_utf8(&c).is_ok()) {
                    let diff = new_file_diff(path, false)?;
                    FileDiff::from_str(&diff)
                } else {
                    Ok(FileDiff::New {
                        path: PathBuf::from(path),
                        hash: "0000000".to_string(), // dummy
                        mode: Mode(0),               // dummy
                        content: ContentDiff::Binary,
                    })
                }
            }));
        }

        let mut diffs = handles
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect::<Result<Vec<_>>>()?;

        diffs.append(&mut unstaged_diff.files);
        unstaged_diff.files = diffs;

        Ok::<_, Error>(())
    })?;

    Ok((unstaged_diff, staged_diff))
}

/// The binary patch for `path`, read from the unstaged side if it has one
/// and from the staged side otherwise.
pub fn binary_file_diff<P: AsRef<Path>>(path: P) -> Result<String> {
    let path = &path.as_ref().display().to_string();
    let diff = call(
        &diff_options(&["diff", "--binary", "--default-prefix", "--", path]),
        true,
    )?;
    if diff.is_empty() {
        call(
            &diff_options(&[
                "diff",
                "--binary",
                "--cached",
                "--default-prefix",
                "--",
                path,
            ]),
            true,
        )
    } else {
        Ok(diff)
    }
}

/// A diff that adds `path` as a new file, as if it were staged.
pub fn new_file_diff<P: AsRef<Path>>(path: P, binary: bool) -> Result<String> {
    // This command exits with code 1 even upon success.
    // Therefore, specify `check_status=false` here.
    let path = &path.as_ref().display().to_string();
    if binary {
        call(
            &diff_options(&[
                "diff",
                "--no-index",
                "--binary",
                "--default-prefix",
                "/dev/null",
                path,
            ]),
            false,
        )
    } else {
        call(
            &diff_options(&["diff", "--no-index", "--default-prefix", "/dev/null", path]),
            false,
        )
    }
}

/// `args` with [`DIFF_OPTIONS`] after the first one, which is the
/// subcommand the options belong to.
///
/// Every `git diff` call goes through here rather than writing the options
/// out, so that a call added later cannot pass without them.
fn diff_options<'a>(args: &[&'a str]) -> Vec<&'a str> {
    let (subcommand, rest) = args.split_first().expect("a git subcommand");
    let mut with_options = Vec::with_capacity(args.len() + DIFF_OPTIONS.len());
    with_options.push(*subcommand);
    with_options.extend(DIFF_OPTIONS);
    with_options.extend(rest);
    with_options
}

fn call(args: &[&str], check_status: bool) -> Result<String> {
    let output = Command::new("git")
        .args(args)
        .env_remove("GIT_EXTERNAL_DIFF")
        .output()
        .map_err(|e| Error::spawn("git", args, &e))?;

    if !(check_status || output.stderr.is_empty()) {
        return Err(Error::execute("git", args, None, &output));
    }
    if check_status && !output.status.success() {
        return Err(Error::execute("git", args, None, &output));
    }

    Ok(String::from_utf8(output.stdout)?)
}

fn call_with_input(args: &[&str], input: &str) -> Result<String> {
    let mut child = Command::new("git")
        .args(args)
        .env_remove("GIT_EXTERNAL_DIFF")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error::spawn("git", args, &e))?;

    let Some(mut stdin) = child.stdin.take() else {
        return Err(Error::new("failed to open the stdin of `git apply`"));
    };
    stdin.write_all(input.as_bytes())?;
    std::mem::drop(stdin);

    let output = child
        .wait_with_output()
        .map_err(|e| Error::spawn("git", args, &e))?;

    if !output.status.success() {
        Error::dump_input(Path::new("."), input);
        return Err(Error::execute("git", args, Some(input), &output));
    }

    Ok(String::from_utf8(output.stdout)?)
}

/// Decodes a path that `git` wrote with the quoting it uses for paths with
/// non-printable bytes, of which `\NNN` octal escapes are the part that
/// matters here.
pub fn parse_escaped_path(s: &str) -> Result<PathBuf> {
    let mut bytes = Vec::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            bytes.push(c as u8);
            continue;
        }

        let Some(c) = chars.next() else {
            return Err(Error::new(format!("invalid escaped path {s:?}")));
        };
        if !c.is_ascii_digit() {
            bytes.push(c as u8);
            continue;
        }

        let mut num = String::with_capacity(3);
        num.push(c);
        for _ in 0..2 {
            let Some(c) = chars.next() else {
                return Err(Error::new(format!("invalid escaped path {s:?}")));
            };
            num.push(c);
        }

        let b = u8::from_str_radix(&num, 8)
            .map_err(|e| Error::new(format!("invalid number {num:?}: error={e}, input={s}")))?;
        bytes.push(b);
    }
    let path = String::from_utf8(bytes)?;
    Ok(PathBuf::from(&path))
}

fn parse_maybe_escaped_path(s: &str) -> Result<PathBuf> {
    if !s.starts_with('"') {
        return Ok(PathBuf::from(s));
    }

    parse_escaped_path(s.trim_matches('"'))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh directory made by `mktemp -d`.
    ///
    /// mamediff is Unix-only, so shelling out to `mktemp` is enough to get a
    /// directory nobody else uses, and it is removed by the caller.
    fn scratch_dir() -> PathBuf {
        let output = std::process::Command::new("mktemp")
            .arg("-d")
            .output()
            .expect("`mktemp` is needed to run this test");
        assert!(output.status.success(), "`mktemp -d` failed");
        PathBuf::from(
            String::from_utf8(output.stdout)
                .expect("a UTF-8 path")
                .trim(),
        )
    }

    #[test]
    fn git_new() -> Result<()> {
        let dir = scratch_dir();
        std::env::set_current_dir(&dir)?;

        // `dir` is not a Git directory yet.
        assert!(!is_available());

        // Directly create a `Git` instance to bypass the check.
        call(&["init"], true)?;

        // Now, `dir` is a Git directory.
        assert!(is_available());

        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn parse_maybe_escaped_path_works() -> Result<()> {
        assert_eq!(
            parse_maybe_escaped_path("foo.txt")?,
            PathBuf::from("foo.txt")
        );
        assert_eq!(
            parse_maybe_escaped_path(r#""\343\201\202\343\201\204\343\201\206.txt""#)?,
            PathBuf::from("あいう.txt")
        );
        assert_eq!(
            parse_maybe_escaped_path(r#""\343\201\202\\t\343\201\204a\343\201\206.txt""#)?,
            PathBuf::from("あ\\tいaう.txt")
        );
        Ok(())
    }
}
