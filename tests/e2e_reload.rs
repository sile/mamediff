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
fn a_reload_that_shortens_the_tree_scrolls_the_frame_back_onto_it() {
    // Eighty files, so that the frame has somewhere far down to be scrolled to,
    // and then only the last one left changed beside the program: the reload
    // reads a tree of three rows -- the unstaged header and one open file --
    // where it was looking at row 59 of a tree of eighty.
    use e2e::repo_with_many_unstaged_changes;

    let repo = repo_with_many_unstaged_changes("reload_shortens_tree", 80, 1);
    let mut app = e2e::MamediffHarness::open(&repo, &[]);
    app.wait_for_text("f01.txt");

    // Down to the last file, one key at a time, so that the frame follows the
    // cursor the way a reader's does: one row per key, waiting each time for
    // the mark to have moved, since a key enqueued before the last one has
    // been read is one row of a jump the screen never shows. `l` opens the
    // unstaged header and steps into the first file, and `j` walks the files
    // from there; the cursor starts on the header, whose siblings are the
    // staged one.
    app.send_char('l');
    app.wait_until("the cursor to reach the first file", |h| {
        h.visible_rows()
            .iter()
            .any(|r| r.contains(">|") && r.contains("f01.txt"))
    });
    for i in 2..=80 {
        app.send_char('j');
        app.wait_until(&format!("the cursor to reach f{i:02}.txt"), |h| {
            h.visible_rows()
                .iter()
                .any(|r| r.contains(">|") && r.contains(&format!("f{i:02}.txt")))
        });
    }
    // The last file stands open for the cursor that landed on it, which is
    // what the screen shows: no `…` follows `f80.txt`, and its chunk is drawn
    // under it.
    app.wait_until("the last file to open", |h| {
        h.visible_rows()
            .iter()
            .any(|r| r.contains("f80.txt") && !r.contains('…'))
    });

    // Everything but the last file is reverted, outside the program.
    let status = std::process::Command::new("git")
        .args(["checkout", "--", ".", ":!f80.txt"])
        .current_dir(&repo)
        .status()
        .expect("run git checkout");
    assert!(status.success(), "git checkout failed");

    app.send_char('R');
    app.wait_until("the shortened tree", |h| {
        h.screen_contains("f80.txt") && !h.screen_contains("f79.txt")
    });

    // The frame is a window on the tree: with three rows left, the tree is at
    // the top of the screen and the last unstaged row is drawn.
    assert!(
        app.visible_rows()
            .first()
            .is_some_and(|r| r.contains("Unstaged changes")),
        "the tree should start at the top of the screen:\n{}",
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
