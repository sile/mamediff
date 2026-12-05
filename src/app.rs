use std::io::{Read, Write};

use tuinix::{Frame, Input, InputDecoder, TerminalDriver};

use crate::{
    action::{self, Action},
    canvas::Canvas,
    error::Result,
    widget_diff_tree::DiffTreeWidget,
    widget_legend::LegendWidget,
};

/// The running application: the terminal it drives and the state it draws.
#[derive(Debug)]
pub struct App {
    terminal: TerminalDriver,
    input: InputDecoder,
    prev_frame: Option<Frame>,
    exit: bool,
    frame_row_start: usize,
    tree: DiffTreeWidget,
    legend: LegendWidget,
}

impl App {
    /// Opens the terminal and loads the diffs of the repository in the current
    /// directory. `hide_legend` starts the legend hidden.
    pub fn new(hide_legend: bool) -> Result<Self> {
        let terminal = TerminalDriver::new()?;
        let tree = DiffTreeWidget::new(terminal.size())?;
        Ok(Self {
            terminal,
            input: InputDecoder::new(),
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

    fn handle_input(&mut self, input: Input) -> Result<()> {
        match input {
            Input::Key(input) => {
                let Some(index) = action::resolve(input) else {
                    return Ok(());
                };
                let action = action::BINDINGS[index].action.clone();
                self.handle_action(action)?;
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

    fn scroll_if_need(&mut self) {
        let cursor_row = self.tree.cursor_row();
        let terminal_rows = self.terminal.size().rows;
        let frame_row_end = self.frame_row_start + terminal_rows;

        if !(self.frame_row_start..frame_row_end).contains(&cursor_row) {
            self.frame_row_start = cursor_row.saturating_sub(terminal_rows / 2);
        }
    }

    fn recenter(&mut self) {
        if self.terminal.size().is_empty() {
            return;
        }

        let current = self.frame_row_start;
        let cursor_row = self.tree.cursor_row();
        let top = cursor_row;
        let bottom = cursor_row.saturating_sub(self.terminal.size().rows - 1);
        let center = cursor_row.saturating_sub(self.terminal.size().rows / 2);
        self.frame_row_start = if current != center && current != top {
            center
        } else if current == center {
            top
        } else {
            bottom
        };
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
