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
            return hidden();
        }
        ("(H)ide", rows_where(|action| action.is_applicable(tree)))
    }

    pub fn toggle_hide(&mut self) {
        self.hide = !self.hide;
    }
}

/// The title and rows of a legend that is put away.
fn hidden() -> (&'static str, Vec<String>) {
    ("s(H)ow", Vec::new())
}

/// The labels of the rows whose action the predicate accepts, in table order.
fn rows_where(keep: impl Fn(&action::Action) -> bool) -> Vec<String> {
    action::BINDINGS
        .iter()
        .filter(|binding| keep(&binding.action))
        .filter_map(|binding| binding.label)
        .map(|label| format!(" {label}"))
        .collect()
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
    // Which rows a tree applies to is left to the table's own tests.
    #[test]
    fn every_labelled_row_is_listed() {
        let items = rows_where(|_| true);
        let labels: Vec<&str> = action::BINDINGS
            .iter()
            .filter_map(|binding| binding.label)
            .collect();
        assert_eq!(
            items,
            labels.iter().map(|l| format!(" {l}")).collect::<Vec<_>>()
        );
        assert!(!items.is_empty());
    }
}
