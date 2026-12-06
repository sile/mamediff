//! End-to-end tests for the `git diff` options mamediff pins, against the real
//! binary behind a PTY.
//!
//! A repository's configuration decides what `git diff` prints, and mamediff
//! reads that output. These tests set the settings that replace the diff with
//! something else and check that the diff on the screen is still the file's
//! own, so that a setting cannot decide whether the program opens.
//!
//! They are one test rather than four because `GIT_EXTERNAL_DIFF` is a
//! process-wide variable, and the test binary runs its tests in threads: a
//! variable one test sets is read by another test's `git`, so the four cases
//! run in one process, one after the other, with the variable set only around
//! the case that needs it.

mod e2e;

use std::path::{Path, PathBuf};

/// Runs `git` in `repo` and returns its standard output, failing the test
/// with the command and its error when it exits non-zero.
fn git(repo: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(args)
        .current_dir(repo)
        .output()
        .unwrap_or_else(|e| panic!("run git {args:?}: {e}"));
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).to_string()
}

/// Writes `script` into `repo`, makes it executable, and returns its path.
fn write_script(repo: &Path, name: &str, script: &str) -> PathBuf {
    let path = repo.join(name);
    std::fs::write(&path, script).expect("write the script");
    let status = std::process::Command::new("chmod")
        .arg("+x")
        .arg(&path)
        .status()
        .expect("run chmod");
    assert!(status.success(), "chmod failed");
    path
}

/// Opens `repo` and checks that the screen shows the unstaged change of
/// `a.txt` the way the file has it.
fn check_the_change_is_shown(repo: &Path, what: &str) {
    let mut app = e2e::MamediffHarness::open(repo, &[]);
    app.wait_until("the unstaged change", |h| {
        h.screen_contains("a.txt") && h.screen_contains("+three")
    });
    assert!(
        !app.screen_contains("unexpected git diff line"),
        "{what} should not end the program before the first frame:\n{}",
        app.screen_text()
    );
    let status = app.quit();
    assert!(status.success(), "mamediff exited with {status:?}");
}

#[test]
fn the_configured_diff_does_not_hide_the_changes() {
    let repo = e2e::repo_with_an_unstaged_change("external_diff");
    let ext = write_script(&repo, "ext.sh", "#!/bin/sh\necho 'a line of my own'\n");
    let shell = ext.display().to_string();
    git(&repo, &["config", "diff.external", &shell]);

    // The setting is in force: `git diff` prints the script's one line rather
    // than the diff of the file.
    assert_eq!(git(&repo, &["diff"]).trim(), "a line of my own");

    check_the_change_is_shown(&repo, "a diff.external setting");

    let repo = e2e::repo_with_an_unstaged_change("textconv");
    // The driver turns the file upper case, so the diff against the converted
    // text is one mamediff would show happily and wrongly: the line it shows
    // is not the line in the file. A driver that prints the file as it is
    // cannot tell whether the option reached `git`.
    let sh = write_script(&repo, "sh.sh", "#!/bin/sh\ncat \"$1\" | tr a-z A-Z\n");
    let shell = sh.display().to_string();
    git(&repo, &["config", "diff.mine.textconv", &shell]);
    git(&repo, &["config", "diff.mine.cachetextconv", "false"]);
    // An attribute file in the repository rather than a global one, so the
    // setup is over when the directory is.
    std::fs::write(repo.join(".gitattributes"), "a.txt diff=mine\n").expect("write the attributes");

    // The driver is in force: `git diff` shows the file's lines converted,
    // which is what `--no-textconv` has to keep off.
    let raw = git(&repo, &["diff"]);
    assert!(
        raw.contains("+THREE"),
        "the textconv driver should have converted the diff, got:\n{raw}"
    );

    check_the_change_is_shown(&repo, "a textconv driver");

    let repo = e2e::repo_with_an_unstaged_change("color_diff");
    git(&repo, &["config", "color.diff", "always"]);

    // The setting is in force: the output is wrapped in escapes, whichever
    // `color.ui` the machine happens to have. The repository's config is what
    // has to be reached whatever else is set, so the check sets the global
    // one rather than trusting it to be unset.
    assert!(
        git(&repo, &["-c", "color.ui=always", "diff"]).contains('\u{1b}'),
        "color.diff=always should have colored the diff"
    );

    check_the_change_is_shown(&repo, "a color.diff setting");

    let repo = e2e::repo_with_an_unstaged_change("git_external_diff");
    let ext = write_script(&repo, "ext.sh", "#!/bin/sh\necho 'a line of my own'\n");
    // SAFETY: this is the only test in the binary, and the variable is set and
    // removed around the case that needs it.
    unsafe {
        std::env::set_var("GIT_EXTERNAL_DIFF", &ext);
    }
    assert_eq!(git(&repo, &["diff"]).trim(), "a line of my own");
    check_the_change_is_shown(&repo, "a GIT_EXTERNAL_DIFF setting");
    // SAFETY: as above; the child is gone by the time this runs.
    unsafe {
        std::env::remove_var("GIT_EXTERNAL_DIFF");
    }
}
