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
        self.frame_row_start = self
            .frame_row_start
            .saturating_add_signed(step)
            .min(rows.saturating_sub(frame_rows));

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
    /// border, or the legend hung over it -- is not a click on a row.
    fn click(&mut self, position: tuinix::Position) -> Result<bool> {
        let frame = Canvas::new(self.frame_row_start, self.terminal.size());
        if !frame.frame_row_range().contains(&position.row) {
            return Ok(false);
        }

        // The frame draws tree row `n` at terminal row `n - frame_row_start`,
        // so the tree row under the pointer is the terminal row it landed on
        // plus the row the frame starts at. Reading `position.row` alone names
        // a row a whole view too near the top once the frame has scrolled.
        let row = position.row + self.frame_row_start;
        // The tree's last row may be above the frame's last one when the tree
        // is shorter than the screen; the blank rows below it are no row.
        if row >= self.tree.rows() {
            return Ok(false);
        }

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
    }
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
