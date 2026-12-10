//! End-to-end tests for reloading the diffs, against the real binary behind a
//! PTY.
//!
//! What a reload does to the tree is `DiffTreeWidget::reload`'s, and it is
//! already what `stage` and its neighbours end with. What these tests are about
//! is the key: that it re-reads what changed beside the program, and that it
//! leaves the cursor where it was when the node survives.

mod e2e;

use std::path::Path;

use e2e::repo_with_an_unstaged_change;

/// Rewrites `a.txt` in `repo` so that its unstaged diff names `line`.
///
/// The editor the motivation describes is a file written by another program,
/// which is what this is: nothing tells mamediff about it.
fn edit_a_txt(repo: &Path, line: &str) {
    std::fs::write(repo.join("a.txt"), format!("one\ntwo\n{line}\n")).expect("write a file");
}

#[test]
fn r_re_reads_a_change_made_beside_the_program() {
    let repo = repo_with_an_unstaged_change("reload_edit");
    let mut app = e2e::MamediffHarness::open(&repo, &[]);
    app.wait_for_text("+three");

    edit_a_txt(&repo, "four");
    // Nothing reads the file on its own, so the tree still shows the line it
    // was opened with.
    app.settle(std::time::Duration::from_millis(300));
    assert!(
        app.screen_contains("+three") && !app.screen_contains("+four"),
        "the tree should be as old as the program without a reload:\n{}",
        app.screen_text()
    );

    app.send_char('R');
    app.wait_until("the edited line", |h| {
        h.screen_contains("+four") && !h.screen_contains("+three")
    });

    let status = app.quit();
    assert!(status.success(), "mamediff exited with {status:?}");
}

#[test]
fn ctrl_r_reloads_too() {
    let repo = repo_with_an_unstaged_change("reload_ctrl_r");
    let mut app = e2e::MamediffHarness::open(&repo, &[]);
    app.wait_for_text("+three");

    edit_a_txt(&repo, "four");
    app.send_ctrl('r');
    app.wait_until("the edited line", |h| h.screen_contains("+four"));

    let status = app.quit();
    assert!(status.success(), "mamediff exited with {status:?}");
}

#[test]
fn a_reload_keeps_the_cursor_on_its_node() {
    let repo = repo_with_an_unstaged_change("reload_keeps_cursor");
    let mut app = e2e::MamediffHarness::open(&repo, &[]);
    app.wait_for_text("+three");

    // Down to the file, and into its chunk, which is open because that is what
    // `l` does: the cursor is on a node that a reload of an unrelated edit
    // leaves where it is. `TAB` is not what opens it -- opening it and moving
    // into it are the same step, and a chunk that was closed would collapse
    // again on the way out of it.
    app.send_char('l');
    app.wait_until("the cursor to reach the file", |h| {
        h.screen_contains(">| modified a.txt")
    });
    app.send_char('l');
    app.wait_until("the cursor to reach the chunk", |h| {
        h.screen_contains(">| @@")
    });
    let before = app.visible_rows();

    edit_a_txt(&repo, "four");
    app.send_char('R');
    app.wait_until("the edited line", |h| h.screen_contains("+four"));

    let after = app.visible_rows();
    assert!(
        after.iter().any(|r| r.contains(">|") && r.contains("@@")),
        "the cursor should still be on the chunk:\n{}",
        app.screen_text()
    );
    // The chunk is the same chunk, so the rows above it are the same rows.
    assert_eq!(
        before
            .iter()
            .take_while(|r| !r.contains(">|"))
            .collect::<Vec<_>>(),
        after
            .iter()
            .take_while(|r| !r.contains(">|"))
            .collect::<Vec<_>>(),
        "the tree above the cursor should not have moved:\n{}",
        app.screen_text()
    );

    let status = app.quit();
    assert!(status.success(), "mamediff exited with {status:?}");
}

#[test]
fn a_reload_that_fails_ends_the_program_like_a_failed_stage() {
    let repo = repo_with_an_unstaged_change("reload_fails");

    // The index is what `git diff` reads to tell the work tree from the last
    // commit, and a directory where its file should be is a read it cannot
    // make and cannot recover from: `git diff` exits 128 on it. It is moved
    // aside once the program has read the tree it shows, so the read the
    // reload makes is the first one to fail.
    let mut app = e2e::MamediffHarness::open(&repo, &[]);
    app.wait_for_text("+three");
    let index = repo.join(".git/index");
    std::fs::rename(&index, repo.join(".git/index.moved")).expect("move the index");
    std::fs::create_dir(&index).expect("put a directory where the index was");

    app.send_char('R');

    // A reload that fails goes the way `stage` does: the program exits, and the
    // message ends up where every other failed `git` ends, on what the program
    // prints once it has given the screen back.
    let status = app.wait_for_exit();
    assert!(!status.success(), "mamediff should have failed: {status:?}");

    let screen = app.screen_rows().join("\n");
    assert!(
        screen.contains("error: Failed to execute `$ git diff"),
        "the failure should name the command:\n{screen}"
    );
}
