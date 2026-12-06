//! End-to-end tests for a repository with an unresolved conflict, against the
//! real binary behind a PTY.
//!
//! `git diff` describes a conflicted file with a combined diff (`diff --cc`),
//! which mamediff reads as one file row that says it is unreadable. What the
//! tests check is that the program opens at all, that the row says why, and
//! that the files around it keep working.

mod e2e;

use std::time::Duration;

#[test]
fn a_conflicted_tree_opens_and_says_which_file_is_unreadable() {
    let repo = e2e::repo_with_a_conflict("conflict_opens");
    let mut app = e2e::MamediffHarness::open(&repo, &[]);

    // The program drew a frame at all: the message it used to exit with is not
    // on the screen, and the diff the tree describes is.
    app.wait_for_text("Unstaged changes");
    assert!(
        !app.screen_contains("unexpected git diff line"),
        "mamediff should not report a parse error for a conflict:\n{}",
        app.screen_text()
    );

    // The conflicted file is a row that says so.
    app.wait_until("the unreadable row", |h| {
        h.screen_contains("unreadable") && h.screen_contains("conflicted.txt")
    });
    // The reason is named, not the header: the path is long enough that the
    // 80-column row ends before the header does.
    assert!(
        app.screen_contains("unresolved conflicts"),
        "the row should say why it is unreadable:\n{}",
        app.screen_text()
    );

    // And the file next to it is read as usual.
    assert!(
        app.screen_contains("plain.txt"),
        "the files around the conflicted one should still be read:\n{}",
        app.screen_text()
    );

    let status = app.quit();
    assert!(status.success(), "mamediff exited with {status:?}");
}

#[test]
fn an_unreadable_file_cannot_be_staged_but_the_one_below_it_can() {
    let repo = e2e::repo_with_a_conflict("conflict_stage");
    let mut app = e2e::MamediffHarness::open(&repo, &[]);

    // `l` opens the unstaged header on the first file, which is sorted by
    // path: `conflicted.txt` before `plain.txt`.
    app.send_char('l');
    app.wait_until("the cursor to enter the files", |h| {
        h.screen_contains(">|") && h.screen_contains("unreadable")
    });
    app.settle(Duration::from_millis(100));

    // Staging it changes nothing: the patch would have to come from a hunk
    // this file does not have.
    let before = app.screen_text();
    app.send_char('s');
    app.settle(Duration::from_millis(300));
    assert_eq!(
        before,
        app.screen_text(),
        "staging an unreadable file should change nothing"
    );

    // The next file is staged as usual, so the tree around the conflict is
    // not disabled with it.
    app.send_char('j');
    app.wait_until("the cursor to reach the plain file", |h| {
        h.visible_rows()
            .iter()
            .any(|r| r.contains(">|") && r.contains("plain.txt"))
    });
    app.send_char('s');
    // The file leaves the unstaged side and joins the staged one below it,
    // which draws it too; the header's file count is what moved.
    app.wait_until("the plain file to be staged", |h| {
        h.screen_contains("Unstaged changes (1 files)")
            && h.screen_contains("Staged changes (2 files)")
    });

    let status = app.quit();
    assert!(status.success(), "mamediff exited with {status:?}");
}
