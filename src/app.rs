use tuinix::{Terminal, TerminalEvent, TerminalInput};

use crate::{
    action::{self, Action},
    canvas::Canvas,
    error::{Error, Result},
    widget_diff_tree::DiffTreeWidget,
    widget_legend::LegendWidget,
};

#[derive(Debug)]
pub struct App {
    terminal: Terminal,
    current_binding_index: Option<usize>,
    exit: bool,
    frame_row_start: usize,
    tree: DiffTreeWidget,
    legend: LegendWidget,
}

impl App {
    pub fn new(hide_legend: bool) -> Result<Self> {
        let terminal = Terminal::new()?;
        let tree = DiffTreeWidget::new(terminal.size())?;
        Ok(Self {
            terminal,
            current_binding_index: None,
            exit: false,
            frame_row_start: 0,
            tree,
            legend: LegendWidget { hide: hide_legend },
        })
    }

    pub fn run(mut self) -> Result<()> {
        self.render()?;

        while !self.exit {
            let Some(event) = self.terminal.poll_event(&[], &[], None)? else {
                continue;
            };
            self.handle_event(event)?;
        }

        Ok(())
    }

    fn render(&mut self) -> Result<()> {
        if self.terminal.size().is_empty() {
            return Ok(());
        }

        let mut canvas = Canvas::new(self.frame_row_start, self.terminal.size());
        self.tree.render(&mut canvas);

        let mut frame = canvas.into_frame();
        self.legend.render(&mut frame, &self.tree)?;

        self.terminal.draw(frame)?;

        Ok(())
    }

    fn handle_event(&mut self, event: TerminalEvent) -> Result<()> {
        match event {
            TerminalEvent::Resize(size) => {
                let cursor_row = self.tree.cursor_row();
                let rows = size.rows;
                self.frame_row_start = cursor_row.saturating_sub(rows / 2);
                self.render()
            }
            TerminalEvent::Input(TerminalInput::Key(input)) => {
                let Some(index) = action::resolve(input) else {
                    return Ok(());
                };
                let action = action::BINDINGS[index].action.clone();
                self.current_binding_index = Some(index);
                self.handle_action(action)?;
                self.current_binding_index = None;
                self.render()
            }
            TerminalEvent::Input(_) => Ok(()),
            _ => Err(Error::new(format!("unexpected event: {event:?}"))),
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
