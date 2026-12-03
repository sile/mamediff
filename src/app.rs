use mame::action::{BindingConfig, BindingContextName};
use tuinix::{Terminal, TerminalEvent};

use crate::{
    action::Action,
    canvas::Canvas,
    error::{Error, Result},
    widget_diff_tree::DiffTreeWidget,
    widget_legend::LegendWidget,
};

#[derive(Debug)]
pub struct App {
    terminal: Terminal,
    config: BindingConfig<Action>,
    context: BindingContextName,
    current_binding_index: Option<usize>,
    exit: bool,
    frame_row_start: usize,
    tree: DiffTreeWidget,
    legend: LegendWidget,
    preview: Option<mame::preview::TextPreview>,
}

impl App {
    pub fn new(config: BindingConfig<Action>) -> Result<Self> {
        let terminal = Terminal::new()?;
        let tree = DiffTreeWidget::new(terminal.size())?;
        Ok(Self {
            terminal,
            context: config.initial_context().clone(),
            config,
            current_binding_index: None,
            exit: false,
            frame_row_start: 0,
            tree,
            legend: LegendWidget::default(),
            preview: None,
        })
    }

    pub fn run(mut self) -> Result<()> {
        if let Some(action) = self.config.setup_action().cloned() {
            self.handle_action(action)?;
        }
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
        if let Some(preview) = &mut self.preview {
            preview.render(&mut frame)?;
        }
        if let Some(bindings) = self.config.get_bindings(&self.context) {
            self.legend
                .render(&mut frame, bindings, self.current_binding_index, &self.tree)?;
        }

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
            TerminalEvent::Input(input) => {
                let bindings = self
                    .config
                    .get_bindings(&self.context)
                    .ok_or_else(|| Error::new("no bindings for the current context"))?;
                if let Some((index, binding)) =
                    bindings.iter().enumerate().find(|(_, b)| b.matches(input))
                {
                    let next_context = binding.context.clone();
                    let action = binding.action.clone();

                    if let Some(action) = action {
                        self.current_binding_index = Some(index);
                        if self.legend.highlight_active_binding {
                            self.render()?;
                        }
                        self.handle_action(action)?;
                        self.current_binding_index = None;
                    }

                    if let Some(context) = next_context {
                        self.context = context;
                    }
                    self.render()?;
                }
                Ok(())
            }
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
            Action::InitLegend {
                hide,
                label_show,
                label_hide,
                highlight_active_binding,
            } => {
                self.legend.label_show = label_show;
                self.legend.label_hide = label_hide;
                self.legend.hide = hide;
                self.legend.highlight_active_binding = highlight_active_binding;
            }
            Action::ExecuteCommand(a) => {
                self.execute_command(&a)?;
            }
        }
        Ok(())
    }

    fn execute_command(&mut self, command: &mame::command::ExternalCommand) -> Result<()> {
        let executing_pane = mame::preview::TextPreviewPane::new(
            "executing",
            &format!("$ {}", command.command_line()),
        );
        self.preview = Some(mame::preview::TextPreview::new(Some(executing_pane), None));
        self.render()?;

        let output = command.execute()?;

        if output.status.success() {
            self.tree.reload()?;
        }

        let stdout_pane =
            mame::preview::TextPreviewPane::new("stdout", &String::from_utf8_lossy(&output.stdout));
        let stderr_pane =
            mame::preview::TextPreviewPane::new("stderr", &String::from_utf8_lossy(&output.stderr));
        self.preview = Some(mame::preview::TextPreview::new(
            Some(stdout_pane),
            Some(stderr_pane),
        ));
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
