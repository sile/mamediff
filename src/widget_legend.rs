use crate::action;
use crate::widget_diff_tree::DiffTreeWidget;

#[derive(Debug, Default)]
pub struct LegendWidget {
    pub hide: bool,
}

impl LegendWidget {
    pub fn render(
        &self,
        frame: &mut mame::terminal::UnicodeTerminalFrame,
        tree: &DiffTreeWidget,
    ) -> std::fmt::Result {
        let items = if self.hide {
            Vec::new()
        } else {
            action::BINDINGS
                .iter()
                .filter(|b| b.action.is_applicable(tree))
                .filter_map(|b| b.label)
                .map(|label| format!(" {label}"))
                .collect()
        };
        let title = if self.hide { "s(H)ow" } else { "(H)ide" };
        mame::legend::Legend::new(title, items.into_iter()).render(frame)?;
        Ok(())
    }

    pub fn toggle_hide(&mut self) {
        self.hide = !self.hide;
    }
}
