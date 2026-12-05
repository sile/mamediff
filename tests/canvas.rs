//! Tests for the public cell-buffer API.

#[test]
fn char_and_str_widths() {
    assert_eq!(mamediff::canvas::char_cols('a'), 1);
    assert_eq!(mamediff::canvas::str_cols("abc"), 3);
    assert_eq!(mamediff::canvas::char_cols('あ'), 2);
    assert_eq!(mamediff::canvas::str_cols("aあb"), 4);
}

#[test]
fn drawing_writes_text_into_the_frame() {
    let mut canvas = mamediff::canvas::Canvas::new(0, tuinix::Size { rows: 1, cols: 10 });
    canvas.draw(mamediff::canvas::Token::with_style(
        "ab",
        tuinix::Style::new().bold(),
    ));
    canvas.draw(mamediff::canvas::Token::new("あc"));
    assert_eq!(canvas.frame_size(), tuinix::Size { rows: 1, cols: 10 });
    assert_eq!(canvas.cursor(), tuinix::Position { row: 0, col: 5 });
}

#[test]
fn the_cursor_counts_rows_within_the_content_not_terminal_rows() {
    // A widget walks its own rows through the cursor and compares them with
    // `frame_row_range()`; the offset only applies to the positions it writes
    // through `put_char`, so the cursor starts at row 0 whatever the offset.
    let canvas = mamediff::canvas::Canvas::new(5, tuinix::Size { rows: 3, cols: 10 });
    assert_eq!(canvas.cursor(), tuinix::Position { row: 0, col: 0 });
    assert_eq!(canvas.frame_row_range(), 5..8);
}

#[test]
fn put_char_returns_a_terminal_row() {
    // The position returned is the one the caller keeps aiming at on the next
    // write, so it has to be in the same coordinates as the position passed
    // in. Returning the frame-relative row here made a sweep that started
    // below the top of the screen jump back to the frame's first row, and each
    // later character overwrote the first.
    let mut canvas = mamediff::canvas::Canvas::new(5, tuinix::Size { rows: 3, cols: 10 });
    let at = tuinix::Position { row: 6, col: 2 };
    let ch = tuinix::Char::new('a', 1, tuinix::Style::new()).expect("valid char");
    let next = canvas.put_char(at, ch);
    assert_eq!(next, tuinix::Position { row: 6, col: 3 });
}

#[test]
fn control_chars_are_escaped() {
    assert_eq!(mamediff::canvas::Token::new("0\n1").text(), "0\\n1");
}

#[test]
fn split_prefix_off_at_a_char_boundary() {
    let mut token = mamediff::canvas::Token::new("abcdef");
    let prefix = token.split_prefix_off(3);
    assert_eq!(prefix.text(), "abc");
    assert_eq!(token.text(), "def");
}

#[test]
fn split_prefix_off_inside_a_wide_char_pads_with_ellipsis() {
    // Cutting one column into `あ` cannot keep either half of it, so the
    // columns that were kept are filled with `…`.
    let mut token = mamediff::canvas::Token::new("あい");
    let prefix = token.split_prefix_off(1);
    assert_eq!(prefix.text(), "…");
    // `…` itself is two columns wide, so the kept part is wider than asked.
    assert_eq!(prefix.cols(), mamediff::canvas::char_cols('…'));
    assert_eq!(token.text(), "い");
}
