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
