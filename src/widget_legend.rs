use crate::action;
use crate::canvas::{Canvas, char_cols, str_cols};
use crate::widget_diff_tree::DiffTreeWidget;

/// The legend that lists the key bindings, drawn at the bottom of the screen.
#[derive(Debug, Default)]
pub struct LegendWidget {
    /// Whether the legend is put away.
    pub hide: bool,
}

impl LegendWidget {
    /// Draws the legend onto `canvas`, greying out the rows whose action
    /// `tree` rejects.
    pub fn render(&self, canvas: &mut Canvas, tree: &DiffTreeWidget) {
        let (title, items) = self.content(tree);
        render_legend(canvas, title, &items);
    }

    /// Returns the title on the bottom border and the rows above it.
    fn content(&self, tree: &DiffTreeWidget) -> (&'static str, Vec<String>) {
        if self.hide {
            return hidden();
        }
        // The wheel is listed after the keys, and only while there is a row to
        // scroll to: a legend that offers a scroll the wheel cannot make would
        // be a row that does nothing.
        let wheel = action::WHEEL
            .action
            .is_applicable(tree)
            .then_some(&action::WHEEL);
        let rows = action::BINDINGS.iter().chain(wheel);
        let rows = rows
            .filter(|binding| binding.action.is_applicable(tree))
            .filter_map(|binding| binding.label)
            .map(|label| format!(" {label}"))
            .collect();
        ("(H)ide", rows)
    }

    /// Puts the legend away if it is shown, and shows it otherwise.
    pub fn toggle_hide(&mut self) {
        self.hide = !self.hide;
    }
}

/// The title and rows of a legend that is put away.
fn hidden() -> (&'static str, Vec<String>) {
    ("s(H)ow", Vec::new())
}

/// Draws a bordered box against the right edge of the canvas.
///
/// Each item is put on a row with a `│` on its left, and the title sits in the
/// bottom border between spaces. The box is skipped when it would not fit: it
/// needs its own width in columns and strictly fewer rows than the frame, so at
/// least one row of the diff stays visible above it.
fn render_legend(canvas: &mut Canvas, title: &str, items: &[String]) {
    let size = legend_size(title, items);
    let Some(col) = canvas.frame_size().cols.checked_sub(size.cols) else {
        return;
    };
    if size.rows >= canvas.frame_size().rows {
        return;
    }

    // The box hangs from the top-right corner of the frame, over the diff
    // rather than below it: the rows it covers are the top ones, whatever the
    // cursor's row is.
    let origin = tuinix::Position {
        row: canvas.frame_row_range().start,
        col,
    };
    for (row, item) in items.iter().enumerate() {
        let mut at = tuinix::Position {
            row: origin.row + row,
            col,
        };
        at = put_char(canvas, at, '│', tuinix::Style::new());
        for c in item.chars() {
            at = put_char(canvas, at, c, tuinix::Style::new());
        }
    }

    let bottom_row = origin.row + items.len();
    let mut at = tuinix::Position {
        row: bottom_row,
        col,
    };
    at = put_char(canvas, at, '└', tuinix::Style::new());
    let mut border = String::new();
    let border_cols = size.cols - 2;
    let text_cols = str_cols(title);
    if 0 < text_cols && text_cols + 2 <= border_cols {
        let padding = border_cols - text_cols - 2;
        let left_padding = padding / 2;
        let right_padding = padding - left_padding;
        border.extend(std::iter::repeat_n('─', left_padding));
        border.push_str(&format!(" {title} "));
        border.extend(std::iter::repeat_n('─', right_padding));
    } else {
        border.extend(std::iter::repeat_n('─', border_cols));
    }
    for c in border.chars() {
        let _ = put_char(canvas, at, c, tuinix::Style::new());
        at.col += char_cols(c);
    }
    let _ = put_char(canvas, at, '─', tuinix::Style::new());
}

/// Puts `c` in the canvas frame at `at`, advancing by its width.
fn put_char(
    canvas: &mut Canvas,
    at: tuinix::Position,
    c: char,
    style: tuinix::Style,
) -> tuinix::Position {
    let width = char_cols(c);
    if let Some(c) = tuinix::Char::new(c, width, style) {
        canvas.put_char(at, c)
    } else {
        at
    }
}

/// The size of the box that holds `title` and `items`.
fn legend_size(title: &str, items: &[String]) -> tuinix::Size {
    let rows = items.len() + 1; // 1 = the bottom border
    let border_cols = if title.is_empty() {
        2 // 2 = "└─"
    } else {
        str_cols(title) + 4 // 4 = "└ " + " ─"
    };
    let cols = std::iter::once(border_cols)
        .chain(items.iter().map(|x| str_cols(x) + 1)) // 1 = "│"
        .max()
        .expect("infallible");
    tuinix::Size { rows, cols }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiding_drops_the_rows_and_offers_the_way_back() {
        let (title, items) = hidden();
        assert_eq!(title, "s(H)ow");
        assert!(items.is_empty());
    }

    // The labels are read without a tree: `DiffTreeWidget::new` runs
    // `git diff`, which there is no repository here to answer, and another
    // test in this crate changes the working directory for the whole process.
    #[test]
    fn every_labelled_binding_has_a_label() {
        let labels: Vec<&str> = action::BINDINGS
            .iter()
            .chain([&action::WHEEL])
            .filter_map(|binding| binding.label)
            .collect();
        assert_eq!(labels.len(), action::BINDINGS.len());
        assert!(labels.iter().all(|label| !label.is_empty()));
    }

    #[test]
    fn size_of_the_box_with_a_title_and_one_item() {
        let items = vec![" (q)uit".to_string()];
        let size = legend_size("(H)ide", &items);
        assert_eq!(size.rows, 2);
        assert_eq!(
            size.cols,
            std::cmp::max(str_cols("(H)ide") + 4, str_cols(" (q)uit") + 1)
        );
    }

    #[test]
    fn an_empty_title_gets_the_narrowest_box() {
        let size = legend_size("", &[]);
        assert_eq!(size.rows, 1);
        assert_eq!(size.cols, 2);
    }

    #[test]
    fn the_box_is_put_against_the_right_edge() {
        let items = vec![" a".to_string(), " b".to_string()];
        let size = legend_size("T", &items);
        let mut canvas = Canvas::new(0, tuinix::Size { rows: 5, cols: 10 });
        render_legend(&mut canvas, "T", &items);

        let frame = canvas.frame();
        let text = |row: usize| -> String {
            (0..10)
                .map(|col| {
                    let here = tuinix::Position { row, col };
                    frame
                        .chars()
                        .find(|(p, _)| *p == here)
                        .map(|(_, c)| c.value())
                        .unwrap_or(' ')
                })
                .collect()
        };
        assert_eq!(size, tuinix::Size { rows: 3, cols: 5 });
        assert_eq!(text(0), "     │ a  ");
        assert_eq!(text(1), "     │ b  ");
        assert_eq!(text(2), "     └ T ─");
        assert_eq!(text(3).trim(), "");
    }
}
