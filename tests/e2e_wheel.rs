//! End-to-end tests for the wheel, against the real binary behind a PTY.
//!
//! These drive the same bytes a terminal sends once mamediff has asked for
//! mouse reporting, so they cover the whole path: the mode is turned on, the
//! decoder parses the report, and the scroll moves the view.

mod e2e;

use std::time::Duration;

/// The harness opens an 80x24 terminal, and opening the tree stops as soon as
/// it fills the frame. A file whose chunk stayed closed draws one row, so a
/// repository with many files is the way to a tree much taller than the frame:
/// this one draws about eighty rows.
const FILE_COUNT: usize = 80;
const LINES_PER_FILE: usize = 2;

fn tall_repo(name: &str) -> std::path::PathBuf {
    e2e::repo_with_many_unstaged_changes(name, FILE_COUNT, LINES_PER_FILE)
}

/// Walks the cursor down until it is on the row naming `file`.
///
/// A key is sent, then the harness waits for the marker to be on a new row, so
/// the tree has drawn every move before the next one is sent. Waiting for a
/// row that is low in the tree instead would pass on the first key if the
/// cursor had got there some other way.
///
/// The cursor starts on the unstaged header and its siblings are the other
/// headers, so `j` alone never reaches a file: `l` opens the header and steps
/// into the first file, and `j` walks the files from there.
fn walk_cursor_to(app: &mut e2e::MamediffHarness, file: &str) {
    for (i, key) in std::iter::once('l')
        .chain(std::iter::repeat_n('j', 40))
        .enumerate()
    {
        let rows = app.visible_rows();
        let cursor = cursor_row(&rows).expect("a cursor row");
        if rows[cursor].contains(file) {
            return;
        }
        assert!(
            i < 40,
            "the cursor never reached {file}\n{}",
            app.screen_text()
        );
        app.send_char(key);
        app.wait_until("the cursor to move", |h| {
            cursor_row(&h.visible_rows()) != Some(cursor)
        });
    }
    panic!("the cursor never reached {file}\n{}", app.screen_text());
}

/// The tree's part of a row, without the legend column beside it.
///
/// Every row draws the legend, and the legend differs from row to row, so two
/// rows that hold the same tree row still differ after the divider.
fn tree_text(row: &str) -> &str {
    row.split('\u{2502}').next().unwrap_or(row)
}

/// The index of the row that carries the cursor marker.
///
/// The marker is a `-` in the first column and a `>|` at the cursor's depth,
/// so the two are only adjacent on the first level; a deeper row has its
/// indent between them. `>|` is drawn on no other row.
fn cursor_row(rows: &[String]) -> Option<usize> {
    rows.iter().position(|r| r.contains(">|"))
}

#[test]
fn a_wheel_notch_moves_the_view_and_leaves_the_cursor_where_it_was() {
    let repo = tall_repo("wheel_scroll_keeps_cursor");
    let mut app = e2e::MamediffHarness::open(&repo, &[]);

    // The cursor starts on the unstaged header, the first row of the tree, so a
    // notch down would push it out of the frame and the scroll would put it
    // back. Walk it a few rows in first: what this test is about is a cursor
    // the frame holds on to.
    walk_cursor_to(&mut app, "f05");

    let before = app.visible_rows();
    let cursor_before = cursor_row(&before).expect("a cursor row");
    let top_before = before[0].clone();

    app.scroll_down();
    app.wait_until("the top row to change", |h| {
        h.visible_rows()[0] != top_before
    });
    let after = app.visible_rows();
    let cursor_after = cursor_row(&after).expect("a cursor row");
    // The cursor keeps its row in the tree, so it rides up the frame by the
    // three rows the view moved, and the row under it is now drawn three rows
    // higher. It is still the same row of the diff, and it is still in frame.
    assert_eq!(
        cursor_after,
        cursor_before - 3,
        "the cursor should ride up by the three rows the view moved:\n{}",
        app.screen_text()
    );
    assert_eq!(
        tree_text(&before[cursor_before]),
        tree_text(&after[cursor_after]),
        "the cursor should stay on the row it was on:\n{}",
        app.screen_text()
    );
    // And what moved is the view: the row that was three below the top of the
    // frame is the top of the frame now.
    assert_eq!(
        tree_text(&after[0]),
        tree_text(&before[3]),
        "the view should have moved by three rows, not the cursor:\n{}",
        app.screen_text()
    );

    let status = app.quit();
    assert!(status.success(), "mamediff exited with {status:?}");
}

#[test]
fn scrolling_past_the_cursor_puts_it_back_on_the_edge_row() {
    let repo = tall_repo("wheel_scroll_clamps_cursor");
    let mut app = e2e::MamediffHarness::open(&repo, &[]);

    // The cursor starts on the unstaged header. Four notches is twelve rows,
    // which is half the frame: the header has left the top of it, so the
    // cursor has to have been put back.
    for _ in 0..4 {
        app.scroll_down();
    }
    app.wait_until("the header to leave the frame", |h| {
        !h.visible_rows()[0].contains("Unstaged changes")
    });
    app.settle(Duration::from_millis(100));

    let rows = app.visible_rows();
    let cursor = cursor_row(&rows).expect("a cursor row");
    assert_eq!(
        cursor,
        0,
        "the cursor should be on the top row:\n{}",
        app.screen_text()
    );
    // The row it landed on starts a level: a file, never a line of a chunk that
    // the top of the frame cut open.
    assert!(
        rows[0].contains("modified f") && rows[0].contains("chunks"),
        "the cursor should be on the first row of a file:\n{}",
        app.screen_text()
    );

    let status = app.quit();
    assert!(status.success(), "mamediff exited with {status:?}");
}

#[test]
fn a_click_puts_the_cursor_on_the_row_under_it() {
    let repo = tall_repo("click_select");
    let mut app = e2e::MamediffHarness::open(&repo, &[]);

    // Row 5 of the screen is the fifth file: the unstaged header is row 1, so
    // the files start at row 2.
    // The label alone: the first columns carry the marker that tells the
    // cursor from a plain row, and that column is what the click moves.
    let label = |row: &str| tree_text(row).split("modified").nth(1).map(str::to_string);
    let target = label(&app.visible_rows()[5]).expect("a file on row 5");
    assert!(
        !target.is_empty(),
        "row 5 should be a file:\n{}",
        app.screen_text()
    );

    app.click(5, 5);
    app.wait_until("the cursor to move to the clicked row", |h| {
        cursor_row(&h.visible_rows()) == Some(5)
    });
    // The row kept its label: what moved is the marker in its first column.
    assert_eq!(
        label(&app.visible_rows()[5]).as_deref(),
        Some(target.as_str()),
        "the cursor should be on the row the click landed on, unchanged:\n{}",
        app.screen_text()
    );

    let status = app.quit();
    assert!(status.success(), "mamediff exited with {status:?}");
}

#[test]
fn a_second_click_on_the_cursor_row_opens_the_file() {
    let repo = tall_repo("click_toggle");
    let mut app = e2e::MamediffHarness::open(&repo, &[]);

    app.click(5, 5);
    app.wait_until("the cursor to move to the clicked row", |h| {
        cursor_row(&h.visible_rows()) == Some(5)
    });

    // The second click is the `TAB` on the file the cursor now sits on: its
    // chunk opens, so the row below it changes from the next file to a chunk.
    let before = app.visible_rows();
    app.click(5, 5);
    app.wait_until("the file to open", |h| h.visible_rows()[6] != before[6]);
    assert!(
        cursor_row(&app.visible_rows()) == Some(5),
        "opening the file should leave the cursor on it:\n{}",
        app.screen_text()
    );

    let status = app.quit();
    assert!(status.success(), "mamediff exited with {status:?}");
}

#[test]
fn a_click_names_the_row_it_covers_after_the_frame_scrolls() {
    let repo = tall_repo("click_scrolled");
    let mut app = e2e::MamediffHarness::open(&repo, &[]);

    // One notch moves the view three rows, so row 10 of the screen is tree row
    // 13 and no longer tree row 10: a click that forgot the view would land
    // three rows too near the top. The frame starts at terminal row 3, so row
    // 10 is well inside it, and the row is picked from the screen.
    app.scroll_down();
    app.wait_until("the top row to change", |h| {
        !h.screen_contains("Unstaged changes")
    });
    let rows = app.visible_rows();
    let target = rows[10].clone();
    assert!(
        !target.contains("f01"),
        "the frame should have scrolled past the first files:\n{}",
        app.screen_text()
    );
    // The row the test is about is the one on screen, whatever tree row it is.
    app.wait_until("the view to settle", |h| h.visible_rows()[10] == target);

    app.click(10, 5);
    app.wait_until("the cursor to move to the clicked row", |h| {
        cursor_row(&h.visible_rows()) == Some(10)
    });
    // The label alone: the first column carries the marker the click moves.
    let clicked = app.visible_rows()[10].clone();
    assert_eq!(
        tree_text(&clicked).split("modified").nth(1),
        tree_text(&target).split("modified").nth(1),
        "the click should land on the row it covered, not an earlier one:\n{}",
        app.screen_text()
    );

    let status = app.quit();
    assert!(status.success(), "mamediff exited with {status:?}");
}

#[test]
fn a_click_on_the_top_row_after_a_scroll_moves_the_cursor() {
    let repo = tall_repo("click_after_scroll_top");
    let mut app = e2e::MamediffHarness::open(&repo, &[]);

    // Three notches is nine rows, which walks the view off the header, and
    // `j` then puts the cursor on the next file of the tree: the click below
    // is on the top row of the screen, which is well inside the tree, so the
    // cursor has somewhere to go down from.
    for _ in 0..3 {
        app.scroll_down();
    }
    app.wait_until("the header to leave the frame", |h| {
        !h.screen_contains("Unstaged changes")
    });
    for _ in 0..9 {
        app.send_char('j');
    }
    app.wait_until("the cursor to leave the top row", |h| {
        cursor_row(&h.visible_rows()).is_some_and(|r| r != 0)
    });

    // The cursor is dropped only if the test that asks whether the click is
    // on screen compares its terminal row with a range of tree rows, which
    // starts at 9.
    app.click(0, 5);
    app.wait_until("the cursor to move to the clicked row", |h| {
        cursor_row(&h.visible_rows()) == Some(0)
    });

    let status = app.quit();
    assert!(status.success(), "mamediff exited with {status:?}");
}

#[test]
fn a_click_below_the_tree_changes_nothing() {
    let repo = e2e::repo_with_an_unstaged_change("click_below");
    let mut app = e2e::MamediffHarness::open(&repo, &[]);

    // The repository fits in the frame, so the bottom row is a blank one
    // rather than a row of the tree. The tree fills the first seven rows, so
    // row 5 is its last row of text and the cursor moves there; it is the
    // click below that is dropped.
    app.click(5, 5);
    app.wait_until("the cursor to move to the clicked row", |h| {
        cursor_row(&h.visible_rows()) == Some(5)
    });
    let before = app.screen_text();
    app.click(23, 5);
    app.settle(Duration::from_millis(300));
    assert_eq!(
        before,
        app.screen_text(),
        "a click below the tree should change nothing"
    );

    let status = app.quit();
    assert!(status.success(), "mamediff exited with {status:?}");
}

#[test]
fn the_wheel_does_not_become_the_cursor_keys() {
    let repo = tall_repo("wheel_keys");
    let mut app = e2e::MamediffHarness::open(&repo, &[]);

    // The wheel moves the view; `j` still moves the cursor and then the view
    // only far enough to show it. A notch that turned into a `j` would put the
    // cursor on the row below it, so the two must not be the same thing.
    // Walk the cursor off the first row, so the notch does not have to put it
    // back and leave the cursor where it is for that reason instead.
    walk_cursor_to(&mut app, "f05");
    app.settle(Duration::from_millis(100));

    let before = app.visible_rows();
    let cursor_before = cursor_row(&before).expect("a cursor row");
    app.scroll_down();
    app.wait_until("the top row to change", |h| {
        h.visible_rows()[0] != before[0]
    });

    // A notch leaves the cursor on its row of the tree, so it rides up the
    // frame: three rows, not the one a key moves it.
    let scrolled = app.visible_rows();
    let cursor_scrolled = cursor_row(&scrolled).expect("a cursor row");
    assert_eq!(
        cursor_scrolled,
        cursor_before - 3,
        "a notch should move the view three rows, not the cursor:\n{}",
        app.screen_text()
    );

    // A key is still a key: `j` moves the cursor to the next node of the tree
    // -- the next file, here -- and the view not at all, since that row is
    // still well inside the frame. The file the cursor lands on opens for it,
    // so its chunk is drawn under the cursor and the row of the cursor is the
    // file's own row, not the one below it.
    app.send_char('j');
    app.wait_until("the cursor to move", |h| {
        let rows = h.visible_rows();
        let cursor = cursor_row(&rows).expect("a cursor row");
        tree_text(&rows[cursor]) != tree_text(&scrolled[cursor_scrolled])
    });

    let rows = app.visible_rows();
    assert_eq!(
        tree_text(&rows[0]),
        tree_text(&scrolled[0]),
        "`j` should not scroll the view:\n{}",
        app.screen_text()
    );
    let cursor = cursor_row(&rows).expect("a cursor row");
    assert!(
        tree_text(&rows[cursor]).contains("f06.txt"),
        "`j` should move the cursor to the next file, not a notch's three rows:\n{}",
        app.screen_text()
    );
    let status = app.quit();
    assert!(status.success(), "mamediff exited with {status:?}");
}
