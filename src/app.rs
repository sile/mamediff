use std::io::{Read, Write};

use crate::{
    action::{self, Action},
    canvas::Canvas,
    error::Result,
    widget_diff_tree::DiffTreeWidget,
    widget_legend::LegendWidget,
};

/// How many rows one wheel notch moves the view, the pager default.
const SCROLL_STEP: isize = 3;

/// The running application: the terminal it drives and the state it draws.
#[derive(Debug)]
pub struct App {
    terminal: tuinix::TerminalDriver,
    input: tuinix::InputDecoder,
    prev_frame: Option<tuinix::Frame>,
    exit: bool,
    frame_row_start: usize,
    tree: DiffTreeWidget,
    legend: LegendWidget,
}

impl App {
    /// Opens the terminal and loads the diffs of the repository in the current
    /// directory. `hide_legend` starts the legend hidden.
    pub fn new(hide_legend: bool) -> Result<Self> {
        let mut terminal = tuinix::TerminalDriver::new()?;
        // A terminal that will not report the mouse is still a terminal the
        // diff can be read in, so a refusal only takes the wheel away.
        let _ = terminal.enable_mouse_reporting();
        let tree = DiffTreeWidget::new(terminal.size())?;
        Ok(Self {
            terminal,
            input: tuinix::InputDecoder::new(),
            prev_frame: None,
            exit: false,
            frame_row_start: 0,
            tree,
            legend: LegendWidget { hide: hide_legend },
        })
    }

    /// Draws the first frame and then handles input until the user quits.
    pub fn run(mut self) -> Result<()> {
        self.render()?;

        while !self.exit {
            // Waiting on both descriptors at once is what keeps `read` from
            // blocking: the input descriptor is non-blocking, so it has to be
            // known readable before it is read, and a resize that arrives while
            // the loop waits there is reported on the other one.
            let mut fds = [
                libc::pollfd {
                    fd: self.terminal.input_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: self.terminal.resize_signal_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                },
            ];
            let n = poll(&mut fds);
            if n < 0 {
                let e = std::io::Error::last_os_error();
                if e.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(e.into());
            }

            if fds[1].revents & libc::POLLIN != 0 {
                self.terminal.handle_resize_signal()?;
                self.handle_resize()?;
                continue;
            }

            let mut buf = [0; 1024];
            match self.terminal.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => self.input.feed(&buf[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                Err(e) => return Err(e.into()),
            }
            while let Some(input) = self.input.next() {
                self.handle_input(input)?;
                if self.exit {
                    break;
                }
            }
        }

        Ok(())
    }

    fn render(&mut self) -> Result<()> {
        if self.terminal.size().is_empty() {
            return Ok(());
        }

        let mut canvas = Canvas::new(self.frame_row_start, self.terminal.size());
        self.tree.render(&mut canvas);
        self.legend.render(&mut canvas, &self.tree);

        let frame = canvas.frame();
        let bytes = frame.render(self.prev_frame.as_ref(), None);
        self.prev_frame = Some(frame.clone());
        self.terminal.write_all(&bytes)?;
        self.terminal.flush()?;

        Ok(())
    }

    fn handle_resize(&mut self) -> Result<()> {
        let cursor_row = self.tree.cursor_row();
        let rows = self.terminal.size().rows;
        self.frame_row_start = cursor_row.saturating_sub(rows / 2);
        self.prev_frame = None; // The screen is rewritten from scratch at the new size.
        self.render()
    }

    fn handle_input(&mut self, input: tuinix::Input) -> Result<()> {
        match input {
            tuinix::Input::Key(input) => {
                let Some(index) = action::resolve(input) else {
                    return Ok(());
                };
                let action = action::BINDINGS[index].action.clone();
                self.handle_action(action)?;
                self.render()
            }
            // The wheel is a match arm and not a binding: a wheel is not a key,
            // and the binding table is a table of keys. A left press is the
            // same kind of report: it picks a row, which no key names. Every
            // other mouse input -- a release, a drag, a bare move, the right
            // and middle buttons -- draws nothing.
            tuinix::Input::Mouse(mouse) => {
                match mouse.kind {
                    tuinix::MouseInputKind::ScrollUp => {
                        self.handle_action(Action::Scroll { step: -SCROLL_STEP })?
                    }
                    tuinix::MouseInputKind::ScrollDown => {
                        self.handle_action(Action::Scroll { step: SCROLL_STEP })?
                    }
                    tuinix::MouseInputKind::LeftPress => {
                        if !self.click(mouse.position)? {
                            return Ok(());
                        }
                    }
                    _ => return Ok(()),
                }
                self.render()
            }
            _ => Ok(()),
        }
    }

    fn handle_action(&mut self, action: Action) -> Result<()> {
        match action {
            Action::Quit => {
                self.exit = true;
            }
            Action::Recenter => {
                self.recenter();
            }
            Action::Scroll { step } => {
                self.scroll(step);
            }
            Action::MoveUp => {
                if self.tree.cursor_up()? {
                    self.scroll_if_need();
                }
            }
            Action::MoveDown => {
                if self.tree.cursor_down()? {
                    self.scroll_if_need();
                }
            }
            Action::MoveLeft => {
                if self.tree.cursor_left() {
                    self.scroll_if_need();
                }
            }
            Action::MoveRight => {
                if self.tree.cursor_right()? {
                    self.scroll_if_need();
                }
            }
            Action::ToggleExpand => {
                self.tree.toggle()?;
            }
            Action::Stage => {
                if self.tree.stage()? {
                    self.scroll_if_need();
                }
            }
            Action::Discard => {
                if self.tree.discard()? {
                    self.scroll_if_need();
                }
            }
            Action::Unstage => {
                if self.tree.unstage()? {
                    self.scroll_if_need();
                }
            }
            Action::Reload => {
                self.tree.reload()?;
                self.scroll_if_need();
            }
            Action::ToggleLegend => {
                self.legend.toggle_hide();
            }
        }
        Ok(())
    }

    /// Moves the view by `step` rows, negative towards the top.
    ///
    /// The cursor stays on its row while it stays inside the frame; a notch
    /// that dragged it along would be a slow `j`. What the scroll may not do is
    /// leave the cursor behind the frame, where the keys still reach it, so a
    /// cursor the scroll pushed out is put back on the row of the edge it went
    /// out through and walked up to the start of that row's level: the cursor
    /// only crosses levels when the edge of the frame cuts a block open.
    fn scroll(&mut self, step: isize) {
        if self.terminal.size().is_empty() {
            return;
        }

        let rows = self.tree.rows();
        let frame_rows = self.terminal.size().rows;
        self.frame_row_start = bound_frame_start(
            self.frame_row_start.saturating_add_signed(step),
            rows,
            self.terminal.size(),
        );

        let last_row = self.frame_row_start + frame_rows - 1;
        let cursor_row = self.tree.cursor_row();
        if cursor_row < self.frame_row_start {
            self.tree.cursor_to_level_start(self.frame_row_start);
        } else if cursor_row > last_row {
            self.tree.cursor_to_level_start(last_row);
        }

        // The cursor may have been put on a row above the edge it was put back
        // on, so the frame still has to hold it.
        let cursor_row = self.tree.cursor_row();
        if cursor_row < self.frame_row_start {
            self.frame_row_start = cursor_row;
        } else if cursor_row >= self.frame_row_start + frame_rows {
            self.frame_row_start = cursor_row + 1 - frame_rows;
        }
    }

    /// Moves the cursor to the row of the tree under `position`, a terminal
    /// position, or toggles it if the cursor is already on that row.
    ///
    /// Returns whether the tree changed, which is what tells the caller
    /// whether the click is worth a redraw. A position outside the frame -- a
    /// border, or the blank rows below a tree shorter than the screen -- is not
    /// a click on a row. A press on the legend's corner still is: the legend
    /// covers a row of the tree without taking it away as a target.
    fn click(&mut self, position: tuinix::Position) -> Result<bool> {
        // A press is the one position that does not come from the drawing
        // cursor: it arrives from the terminal, and stays a terminal row until
        // here. `Canvas::frame_row_range` is a range of *tree* rows -- the
        // drawing cursor counts content rows -- so testing a terminal row
        // against it would be a test in the wrong unit, and `terminal.size()`
        // is the height this test has always meant.
        let Some(row) = click_target(
            position,
            self.terminal.size(),
            self.frame_row_start,
            self.tree.rows(),
        ) else {
            return Ok(false);
        };

        // A click on the cursor's row is the `TAB` a reader means by clicking
        // what is already picked; any other row is walked up to the start of
        // its level, since the cursor is a node and never a line of one.
        if row == self.tree.cursor_row() {
            self.handle_action(Action::ToggleExpand)?;
            return Ok(true);
        }

        self.tree.cursor_to_level_start(row);
        self.scroll_if_need();
        Ok(true)
    }

    fn recenter(&mut self) {
        self.frame_row_start = recenter(
            self.frame_row_start,
            self.tree.cursor_row(),
            self.terminal.size(),
        );
    }

    fn scroll_if_need(&mut self) {
        let cursor_row = self.tree.cursor_row();
        let terminal_rows = self.terminal.size().rows;
        let frame_row_end = self.frame_row_start + terminal_rows;

        if !(self.frame_row_start..frame_row_end).contains(&cursor_row) {
            self.frame_row_start = cursor_row.saturating_sub(terminal_rows / 2);
        }

        self.frame_row_start =
            bound_frame_start(self.frame_row_start, self.tree.rows(), self.terminal.size());
    }
}

/// The tree row the click at `position` names, or `None` if it names none.
///
/// `position` is a terminal row, and the two tests are about the two things
/// that bound it. A position the terminal does not have is not a row of
/// anything: one that a resize left in the queue can report a row below the
/// screen. A tree row past the tree's last row is not a row the tree draws:
/// the blank rows below a tree shorter than the screen are no row.
fn click_target(
    position: tuinix::Position,
    size: tuinix::Size,
    frame_row_start: usize,
    tree_rows: usize,
) -> Option<usize> {
    if position.row >= size.rows {
        return None;
    }

    // The frame draws tree row `n` at terminal row `n - frame_row_start`, so
    // the tree row under the pointer is the terminal row it landed on plus the
    // row the frame starts at. Reading `position.row` alone names a row a whole
    // view too near the top once the frame has scrolled.
    let row = position.row + frame_row_start;
    if row >= tree_rows { None } else { Some(row) }
}

/// The frame start a tree of `tree_rows` rows allows: the one `scroll` bounds
/// to, which is where the frame starts that leaves the tree's last row on the
/// screen's last row, or `0` when the tree is shorter than the screen.
///
/// A reload reads a tree that is not the one the frame was computed for, so it
/// can leave the start past the last row the new tree has -- a window on
/// nothing, with the tree drawn above the first row of the screen. The bound
/// is the same one a scroll applies, and it is applied by everything that
/// scrolls for the cursor, because any of them can follow a tree that shrank.
fn bound_frame_start(frame_row_start: usize, tree_rows: usize, size: tuinix::Size) -> usize {
    frame_row_start.min(tree_rows.saturating_sub(size.rows))
}

/// The view that puts `cursor_row` in the middle, the top, or the bottom of a
/// frame `size` tall, in the order the `recenter` key cycles them.
fn recenter(current: usize, cursor_row: usize, size: tuinix::Size) -> usize {
    if size.is_empty() {
        return current;
    }

    let top = cursor_row;
    let bottom = cursor_row.saturating_sub(size.rows - 1);
    let center = cursor_row.saturating_sub(size.rows / 2);
    if current != center && current != top {
        center
    } else if current == center {
        top
    } else {
        bottom
    }
}

// `libc::poll` takes a raw pointer to the array, which no safe wrapper offers.
#[expect(
    unsafe_code,
    reason = "libc::poll takes a raw pointer to the descriptor array"
)]
fn poll(fds: &mut [libc::pollfd]) -> libc::c_int {
    unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, -1) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(row: usize) -> tuinix::Position {
        tuinix::Position { row, col: 0 }
    }

    fn size(rows: usize) -> tuinix::Size {
        tuinix::Size { rows, cols: 80 }
    }

    #[test]
    fn a_click_above_the_scroll_still_names_a_row() {
        // The frame has scrolled three rows, so screen row 0 is tree row 3.
        // The test that compared a terminal row with a range of tree rows --
        // `3..27` here -- dropped this click before the conversion ran.
        let frame_row_start = 3;
        assert_eq!(click_target(at(0), size(24), frame_row_start, 80), Some(3));
        assert_eq!(click_target(at(2), size(24), frame_row_start, 80), Some(5));
    }

    #[test]
    fn a_click_below_a_short_tree_names_no_row() {
        // Nine tree rows on a 24-row screen: rows 9 and below are blank, and a
        // click there is not a click on a row. With no offset the old guard's
        // range covered the whole screen and let them through, so it is the
        // tree's own height that has to stop them.
        assert_eq!(click_target(at(8), size(24), 0, 9), Some(8));
        assert_eq!(click_target(at(9), size(24), 0, 9), None);
    }

    #[test]
    fn a_click_on_the_lowest_row_of_the_screen_is_tested_against_the_tree() {
        // A 48-row tree scrolled a whole screen: row 23 of the screen is tree
        // row 47, the tree's last row, and a click there lands. A 46-row tree
        // puts two blank rows at the bottom of the screen, and the end of the
        // tree is what refuses the click on the first of them.
        assert_eq!(click_target(at(23), size(24), 24, 48), Some(47));
        assert_eq!(click_target(at(23), size(24), 24, 46), None);
    }

    #[test]
    fn a_click_the_terminal_does_not_have_names_no_row() {
        assert_eq!(click_target(at(23), size(24), 0, 80), Some(23));
        assert_eq!(click_target(at(24), size(24), 0, 80), None);
    }

    #[test]
    fn a_frame_past_the_end_of_its_tree_is_bound_to_the_last_one() {
        // The start a reload can leave: a tree of sixty rows scrolled to its
        // last screenful, and then a tree of three. Three rows on a 24-row
        // screen only allow the frame to start at `0`, which is where the
        // third row lands on screen row 2.
        assert_eq!(bound_frame_start(59, 3, size(24)), 0);
        // A tree taller than the screen keeps the start a scroll would have
        // stopped at, and one that would fit keeps it at the top.
        assert_eq!(bound_frame_start(59, 60, size(24)), 36);
        assert_eq!(bound_frame_start(59, 20, size(24)), 0);
        // A start that is already allowed is left alone: the bound is a bound,
        // not a recenter.
        assert_eq!(bound_frame_start(30, 60, size(24)), 30);
        // An empty tree is the same as one shorter than the screen.
        assert_eq!(bound_frame_start(59, 0, size(24)), 0);
    }
}
