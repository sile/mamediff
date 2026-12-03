use std::ops::Range;

use tuinix::{Frame, Position, Size, Style};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

#[derive(Debug)]
pub struct Canvas {
    frame: Frame,
    frame_row_offset: usize,
    cursor: Position,
}

impl Canvas {
    pub fn new(frame_row_offset: usize, frame_size: Size) -> Self {
        Self {
            frame: Frame::new(frame_size),
            frame_row_offset,
            cursor: Position::ORIGIN,
        }
    }

    pub fn frame_row_range(&self) -> Range<usize> {
        Range {
            start: self.frame_row_offset,
            end: self.frame_row_offset + self.frame.size().rows,
        }
    }

    pub fn frame_size(&self) -> Size {
        self.frame.size()
    }

    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    pub fn is_frame_exceeded(&self) -> bool {
        self.cursor.row >= self.frame_row_range().end
    }

    pub fn cursor(&self) -> Position {
        self.cursor
    }

    pub fn set_cursor(&mut self, position: Position) {
        self.cursor = position;
    }

    pub fn draw(&mut self, token: Token) {
        let cols = token.cols();
        self.draw_at(self.cursor, token);
        self.cursor.col += cols;
    }

    pub fn drawln(&mut self, token: Token) {
        self.draw(token);
        self.newline();
    }

    pub fn newline(&mut self) {
        self.cursor.row += 1;
        self.cursor.col = 0;
    }

    pub fn draw_at(&mut self, position: Position, token: Token) {
        if !self.frame_row_range().contains(&position.row) {
            return;
        }

        let row = position.row - self.frame_row_offset;
        let mut at = Position {
            row,
            col: position.col,
        };
        for c in token.text.chars() {
            let width = char_cols(c);
            if let Some(c) = tuinix::Char::new(c, width, token.style) {
                at = self.frame.put_char(at, c);
            }
        }
    }

    /// Puts `c` at `position` in the frame, ignoring rows outside the frame.
    pub fn put_char(&mut self, position: Position, c: tuinix::Char) -> Position {
        if !self.frame_row_range().contains(&position.row) {
            return position.advance(c.width());
        }
        let row = position.row - self.frame_row_offset;
        self.frame.put_char(
            Position {
                row,
                col: position.col,
            },
            c,
        )
    }
}

/// The number of terminal columns `c` occupies.
///
/// Zero-width characters are reported as one column: `tuinix::Char` refuses a
/// width of zero, and drawing a combining character on its own as nothing would
/// hide it from the text that follows.
pub fn char_cols(c: char) -> usize {
    c.width().unwrap_or(0).max(1)
}

/// The number of terminal columns `s` occupies.
pub fn str_cols(s: &str) -> usize {
    s.width()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    text: String,
    style: Style,
}

impl Token {
    pub fn new(text: impl Into<String>) -> Self {
        Self::with_style(text, Style::new())
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn style(&self) -> Style {
        self.style
    }

    pub fn with_style(text: impl Into<String>, style: Style) -> Self {
        let mut text = text.into();
        if text.chars().any(|c| c.is_control()) {
            let mut escaped_text = String::new();
            for c in text.chars() {
                if c.is_control() {
                    escaped_text.extend(c.escape_default());
                } else {
                    escaped_text.push(c);
                }
            }
            text = escaped_text;
        }
        Self { text, style }
    }

    pub fn cols(&self) -> usize {
        str_cols(&self.text)
    }

    /// Splits `self` at `col` columns, returning the part before the cut and
    /// leaving the rest in `self`.
    ///
    /// A column that falls inside a wide character cannot be cut there, so the
    /// returned part is filled with `…` up to `col` instead and is wider than
    /// `col` columns by the width of that character.
    pub fn split_prefix_off(&mut self, col: usize) -> Self {
        let mut acc_cols = 0;
        for (i, c) in self.text.char_indices() {
            if acc_cols == col {
                let suffix = self.text.split_off(i);
                return std::mem::replace(self, Self::with_style(suffix, self.style));
            }

            let next_acc_cols = acc_cols + char_cols(c);
            if next_acc_cols > col {
                // Not a char boundary.
                let suffix = self.text.split_off(i + c.len_utf8());
                let suffix = Self::with_style(suffix, self.style);
                let _ = self.text.pop();
                for _ in acc_cols..col {
                    self.text.push('…');
                }
                return std::mem::replace(self, suffix);
            }
            acc_cols = next_acc_cols;
        }

        std::mem::replace(self, Self::with_style(String::new(), self.style))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
