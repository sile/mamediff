use std::ops::Range;

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// A cell buffer that knows which of its rows correspond to which terminal
/// row, so that a widget can be drawn at an offset without clipping itself.
#[derive(Debug)]
pub struct Canvas {
    frame: tuinix::Frame,
    frame_row_offset: usize,
    cursor: tuinix::Position,
}

impl Canvas {
    /// Creates a canvas for a terminal row range starting at
    /// `frame_row_offset` and holding `frame_size` cells.
    ///
    /// The drawing cursor is a row *within the content* the frame is cut from,
    /// not a row of the terminal: a widget drawing a list that starts above the
    /// frame walks its own rows through this cursor and compares them with
    /// [`Self::frame_row_range`] to know where the frame begins. Positions
    /// passed to [`Self::put_char`] and [`Self::draw_at`], by contrast, are
    /// terminal rows; that is what `frame_row_offset` is subtracted from.
    pub fn new(frame_row_offset: usize, frame_size: tuinix::Size) -> Self {
        Self {
            frame: tuinix::Frame::new(frame_size),
            frame_row_offset,
            cursor: tuinix::Position::ORIGIN,
        }
    }

    /// The terminal row range this canvas covers.
    pub fn frame_row_range(&self) -> Range<usize> {
        Range {
            start: self.frame_row_offset,
            end: self.frame_row_offset + self.frame.size().rows,
        }
    }

    /// The size of the buffer this canvas draws into.
    pub fn frame_size(&self) -> tuinix::Size {
        self.frame.size()
    }

    /// The rendered frame, ready to be written to the terminal.
    pub fn frame(&self) -> &tuinix::Frame {
        &self.frame
    }

    /// Whether the cursor has moved past the last row of the frame.
    pub fn is_frame_exceeded(&self) -> bool {
        self.cursor.row >= self.frame_row_range().end
    }

    /// The position the drawing methods write to next.
    pub fn cursor(&self) -> tuinix::Position {
        self.cursor
    }

    /// Moves the drawing cursor to `position`.
    pub fn set_cursor(&mut self, position: tuinix::Position) {
        self.cursor = position;
    }

    /// Draws `token` at the cursor and moves the cursor past its last column.
    pub fn draw(&mut self, token: Token) {
        let cols = token.cols();
        self.draw_at(self.cursor, token);
        self.cursor.col += cols;
    }

    /// Draws `token` at the cursor and then starts a new line.
    pub fn drawln(&mut self, token: Token) {
        self.draw(token);
        self.newline();
    }

    /// Moves the cursor to the first column of the next row.
    pub fn newline(&mut self) {
        self.cursor.row += 1;
        self.cursor.col = 0;
    }

    /// Draws `token` at `position` without moving the drawing cursor.
    pub fn draw_at(&mut self, position: tuinix::Position, token: Token) {
        if !self.frame_row_range().contains(&position.row) {
            return;
        }

        let row = position.row - self.frame_row_offset;
        let mut at = tuinix::Position {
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
    ///
    /// `position` is a terminal row, and so is the position returned: an
    /// untouched or partially clipped character still advances the caller by
    /// its width, so a caller sweeping a row keeps aiming at terminal rows.
    pub fn put_char(&mut self, position: tuinix::Position, c: tuinix::Char) -> tuinix::Position {
        if self.frame_row_range().contains(&position.row) {
            let row = position.row - self.frame_row_offset;
            let _ = self.frame.put_char(
                tuinix::Position {
                    row,
                    col: position.col,
                },
                c,
            );
        }
        position.advance(c.width())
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

/// A run of text drawn in one style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    text: String,
    style: tuinix::Style,
}

impl Token {
    /// Creates a token in the default style.
    pub fn new(text: impl Into<String>) -> Self {
        Self::with_style(text, tuinix::Style::new())
    }

    /// The text this token draws.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The style this token draws with.
    pub fn style(&self) -> tuinix::Style {
        self.style
    }

    /// Creates a token in `style`, escaping control characters so that they
    /// are shown rather than executed by the terminal.
    pub fn with_style(text: impl Into<String>, style: tuinix::Style) -> Self {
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

    /// The number of terminal columns this token occupies.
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
