//! Tests for the public cell-buffer API.

use mamediff::canvas::{Canvas, Token, char_cols, str_cols};
use tuinix::{Position, Size, Style};

#[test]
fn char_and_str_widths() {
    assert_eq!(char_cols('a'), 1);
    assert_eq!(str_cols("abc"), 3);
    assert_eq!(char_cols('あ'), 2);
    assert_eq!(str_cols("aあb"), 4);
}

#[test]
fn drawing_writes_text_into_the_frame() {
    let mut canvas = Canvas::new(0, Size { rows: 1, cols: 10 });
    canvas.draw(Token::with_style("ab", Style::new().bold()));
    canvas.draw(Token::new("あc"));
    assert_eq!(canvas.frame_size(), Size { rows: 1, cols: 10 });
    assert_eq!(canvas.cursor(), Position { row: 0, col: 5 });
}

#[test]
fn control_chars_are_escaped() {
    assert_eq!(Token::new("0\n1").text(), "0\\n1");
}

#[test]
fn split_prefix_off_at_a_char_boundary() {
    let mut token = Token::new("abcdef");
    let prefix = token.split_prefix_off(3);
    assert_eq!(prefix.text(), "abc");
    assert_eq!(token.text(), "def");
}

#[test]
fn split_prefix_off_inside_a_wide_char_pads_with_ellipsis() {
    // Cutting one column into `あ` cannot keep either half of it, so the
    // columns that were kept are filled with `…`.
    let mut token = Token::new("あい");
    let prefix = token.split_prefix_off(1);
    assert_eq!(prefix.text(), "…");
    // `…` itself is two columns wide, so the kept part is wider than asked.
    assert_eq!(prefix.cols(), char_cols('…'));
    assert_eq!(token.text(), "い");
}
