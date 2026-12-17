//! End-to-end tests for the key legend, against the real binary behind a PTY.
//!
//! The legend is drawn over the top-right corner of the frame. These tests read
//! the grid back from the terminal emulator and check where the box lands, not
//! how the drawing code arrives at it.

mod e2e;

use e2e::{repo_with_an_unstaged_change, repo_with_many_unstaged_changes};

/// The width of the terminal the harness opens; the legend's right edge is
/// pinned to it minus one column.
const COLS: usize = 80;

/// Returns the column where the legend's right edge is drawn on `row`.
///
/// The border is plain characters: `└` at the start and `─` at the end of the
/// bottom row, `│` at the start of a label row. The right edge is the last
/// non-blank cell, counted in displayed columns rather than bytes.
fn right_edge(rows: &[String], row: usize) -> Option<usize> {
    let chars: Vec<char> = rows.get(row)?.chars().collect();
    chars.iter().rposition(|c| !c.is_whitespace())
}

#[test]
fn the_legend_is_pinned_to_the_top_right_corner() {
    let repo = repo_with_an_unstaged_change("legend_top_right");
    let mut app = e2e::MamediffHarness::open(&repo, &[]);

    let rows = app.visible_rows();
    let bottom = rows
        .iter()
        .position(|r| r.contains("└") && r.contains("(H)ide"))
        .unwrap_or_else(|| panic!("no legend bottom border on screen:\n{}", app.screen_text()));

    // The box hangs from the first row of the frame, not from below the diff:
    // the first row already carries a label and its left border.
    assert!(
        rows[0].contains('│') && rows[0].contains("(q)uit"),
        "expected the legend to start on the first row:\n{}",
        app.screen_text()
    );
    // And it stops at the bottom border rather than running down the screen.
    assert!(
        !(bottom + 1..rows.len()).any(|row| rows[row].contains('│')),
        "the legend should end at its bottom border:\n{}",
        app.screen_text()
    );

    // The box's right edge is the terminal's last column. Only the rows that
    // reach that edge prove it: a label shorter than the box leaves blanks
    // inside the box, which `trim_end` drops.
    let widths: Vec<usize> = (0..=bottom)
        .filter_map(|row| right_edge(&rows, row))
        .collect();
    assert_eq!(
        widths.iter().copied().max(),
        Some(COLS - 1),
        "no legend row reaches the right edge:\n{}",
        app.screen_text()
    );
    assert!(
        widths.iter().all(|w| *w < COLS),
        "a legend row runs past the right edge:\n{}",
        app.screen_text()
    );

    let status = app.quit();
    assert!(status.success(), "mamediff exited with {status:?}");
}

/// A tall diff scrolls the frame down, so the widgets no longer start at the
/// terminal's first row. The legend is pinned to the top of the frame and has
/// to be drawn whole there: an earlier bug left only the border column of the
/// first few rows, with the diff showing through the rest of the box.
#[test]
fn the_legend_stays_whole_after_scrolling() {
    let repo = repo_with_many_unstaged_changes("legend_after_scroll", 80, 3);
    let mut app = e2e::MamediffHarness::open(&repo, &[]);

    // Three notches move the frame down a screenful, so the first row it shows
    // is no longer the first row of the repo; the legend is still pinned to
    // row 0.
    for _ in 0..3 {
        app.scroll_down();
    }
    app.wait_until("the view to scroll away from the first file", |h| {
        !h.screen_contains("modified f01.txt")
    });

    let rows = app.visible_rows();
    let bottom = rows
        .iter()
        .position(|r| r.contains("└") && r.contains("(H)ide"))
        .unwrap_or_else(|| panic!("no legend bottom border on screen:\n{}", app.screen_text()));

    // Every row of the box carries a whole label, not just its left border.
    for (row, text) in rows.iter().enumerate().take(bottom) {
        assert!(
            text.contains('│') && text.matches('│').count() == 1,
            "row {row} should carry the left border and the label:\n{}",
            app.screen_text()
        );
    }
    assert!(
        rows.iter().any(|r| r.contains("(q)uit")),
        "the first label should still be drawn after scrolling:\n{}",
        app.screen_text()
    );
    assert!(
        rows.iter().any(|r| r.contains("(D)iscard")),
        "the last label should still be drawn after scrolling:\n{}",
        app.screen_text()
    );

    // And the box stops at its bottom border rather than running down the
    // screen: the diff rows below it reach no border at all.
    assert!(
        !(bottom + 1..rows.len()).any(|row| rows[row].contains('│')),
        "the legend should end at its bottom border:\n{}",
        app.screen_text()
    );

    let status = app.quit();
    assert!(status.success(), "mamediff exited with {status:?}");
}

#[test]
fn the_reload_row_lists_both_of_its_keys() {
    let repo = repo_with_an_unstaged_change("legend_reload_row");
    let mut app = e2e::MamediffHarness::open(&repo, &[]);

    let rows = app.visible_rows();
    let reload = rows
        .iter()
        .find(|r| r.contains("(R)eload"))
        .unwrap_or_else(|| panic!("no reload row on screen:\n{}", app.screen_text()));
    assert!(
        reload.contains("[C-r]"),
        "the reload row should name C-r as well as R:\n{}",
        app.screen_text()
    );
    // The row is the width the other rows are, so the box does not grow for it.
    let q = rows
        .iter()
        .find(|r| r.contains("(q)uit"))
        .expect("the quit row");
    let reload_cols = reload.chars().count();
    let q_cols = q.chars().count();
    assert_eq!(
        reload_cols,
        q_cols,
        "the reload row should be as wide as the quit row:\n{}",
        app.screen_text()
    );

    let status = app.quit();
    assert!(status.success(), "mamediff exited with {status:?}");
}

#[test]
fn h_hides_the_legend_and_h_brings_it_back() {
    let repo = repo_with_an_unstaged_change("legend_toggle");
    let mut app = e2e::MamediffHarness::open(&repo, &[]);

    app.send_char('H');
    app.wait_for_text("s(H)ow");
    app.wait_until_absent("(H)ide");
    app.wait_until("the label rows to go away", |h| {
        !h.screen_contains("(q)uit")
    });

    app.send_char('H');
    app.wait_for_text("(H)ide");
    app.wait_for_text("(q)uit");

    let status = app.quit();
    assert!(status.success(), "mamediff exited with {status:?}");
}

#[test]
fn hide_legend_starts_with_only_the_way_back() {
    let repo = repo_with_an_unstaged_change("legend_hide_flag");
    let mut app = e2e::MamediffHarness::open(&repo, &["--hide-legend"]);

    app.wait_for_text("s(H)ow");
    app.wait_until_absent("(q)uit");
    app.wait_until_absent("(H)ide");

    let status = app.quit();
    assert!(status.success(), "mamediff exited with {status:?}");
}
