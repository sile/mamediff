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
        let (title, items) = self.content(tree);
        mame::legend::Legend::new(title, items.into_iter()).render(frame)?;
        Ok(())
    }

    /// Returns the title on the bottom border and the rows above it.
    fn content(&self, tree: &DiffTreeWidget) -> (&'static str, Vec<String>) {
        if self.hide {
            return ("s(H)ow", Vec::new());
        }
        let items = action::BINDINGS
            .iter()
            .filter(|binding| binding.action.is_applicable(tree))
            .filter_map(|binding| binding.label)
            .map(|label| format!(" {label}"))
            .collect();
        ("(H)ide", items)
    }

    pub fn toggle_hide(&mut self) {
        self.hide = !self.hide;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> DiffTreeWidget {
        DiffTreeWidget::new(tuinix::TerminalSize::rows_cols(24, 80)).expect("the tree needs a size")
    }

    // The applicability filter needs a tree, and a tree needs a Git repository
    // as the working directory, which another test in this crate changes for
    // the whole process. The unfiltered table is checked in `tests/bindings.rs`
    // instead, and this test only pins what hiding does.
    #[test]
    fn hiding_drops_the_rows_and_offers_the_way_back() {
        let legend = LegendWidget { hide: true };
        let (title, items) = legend.content(&tree());
        assert_eq!(title, "s(H)ow");
        assert!(items.is_empty());
    }
}
