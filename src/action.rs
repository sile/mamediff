use tuinix::{KeyCode, KeyInput};

use crate::widget_diff_tree::DiffTreeWidget;

/// Something the user can ask the application to do with a key press.
#[derive(Debug, Clone)]
pub enum Action {
    /// Leave the application.
    Quit,
    /// Scroll the cursor back to the top of the frame.
    Recenter,
    /// Move the cursor one row up.
    MoveUp,
    /// Move the cursor one row down.
    MoveDown,
    /// Move the cursor to the parent of the current node.
    MoveLeft,
    /// Move the cursor into the first child of the current node.
    MoveRight,
    /// Open or close the current node.
    ToggleExpand,
    /// Stage a chunk or file from the unstaged side.
    Stage,
    /// Discard an unstaged chunk or file.
    Discard,
    /// Unstage a staged chunk or file.
    Unstage,
    /// Hide the legend if it is shown, and show it otherwise.
    ToggleLegend,
}

impl Action {
    /// Returns whether `self` would change anything given `tree`.
    ///
    /// The legend greys out the rows this rejects, so an action that cannot
    /// do anything should still be reported here rather than silently
    /// ignored when it is handled in [`crate::app::App`].
    pub fn is_applicable(&self, tree: &DiffTreeWidget) -> bool {
        match self {
            Self::Quit => true,
            Self::Recenter => tree.cursor_row() != 0,
            Self::MoveUp => tree.can_cursor_up(),
            Self::MoveDown => tree.can_cursor_down(),
            Self::MoveLeft => tree.can_cursor_left(),
            Self::MoveRight => tree.can_cursor_right(),
            Self::ToggleExpand => tree.can_toggle(),
            Self::Stage => tree.can_stage_or_discard(),
            Self::Discard => tree.can_stage_or_discard(),
            Self::Unstage => tree.can_unstage(),
            Self::ToggleLegend => true,
        }
    }
}

/// One row of the legend and of the binding table.
///
/// The row is the text the user reads in the legend, written out rather than
/// built from the triggers so that the brackets around the active key and the
/// columns that line the labels up are part of the source. `ToggleLegend` has
/// no label: pressing `H` hides the legend, so a row that explains how to
/// bring it back would only be visible when it is already there.
#[derive(Debug)]
pub struct Binding {
    /// The text the legend shows for this action, or `None` for an action
    /// that the legend does not list.
    pub label: Option<&'static str>,
    /// The key presses that resolve to this row.
    pub triggers: &'static [KeyInput],
    /// What the row does when one of its triggers is pressed.
    pub action: Action,
}

const fn key(code: KeyCode) -> KeyInput {
    KeyInput {
        ctrl: false,
        alt: false,
        code,
    }
}

const fn ctrl(ch: char) -> KeyInput {
    KeyInput {
        ctrl: true,
        alt: false,
        code: KeyCode::Char(ch),
    }
}

/// Every binding the application knows, in the order the legend lists them.
pub const BINDINGS: &[Binding] = &[
    Binding {
        label: Some("(q)uit [ESC,C-c]"),
        triggers: &[key(KeyCode::Char('q')), key(KeyCode::Escape), ctrl('c')],
        action: Action::Quit,
    },
    Binding {
        label: Some("(r)ecenter [C-l]"),
        triggers: &[key(KeyCode::Char('r')), ctrl('l')],
        action: Action::Recenter,
    },
    Binding {
        label: Some("(↑)      [k,C-p]"),
        triggers: &[key(KeyCode::Char('k')), ctrl('p'), key(KeyCode::Up)],
        action: Action::MoveUp,
    },
    Binding {
        label: Some("(↓)      [j,C-n]"),
        triggers: &[key(KeyCode::Char('j')), ctrl('n'), key(KeyCode::Down)],
        action: Action::MoveDown,
    },
    Binding {
        label: Some("(←)      [h,C-b]"),
        triggers: &[key(KeyCode::Char('h')), ctrl('b'), key(KeyCode::Left)],
        action: Action::MoveLeft,
    },
    Binding {
        label: Some("(→)      [l,C-f]"),
        triggers: &[key(KeyCode::Char('l')), ctrl('f'), key(KeyCode::Right)],
        action: Action::MoveRight,
    },
    Binding {
        label: Some("(t)oggle   [TAB]"),
        triggers: &[key(KeyCode::Char('t')), key(KeyCode::Tab)],
        action: Action::ToggleExpand,
    },
    Binding {
        label: Some("(s)tage         "),
        triggers: &[key(KeyCode::Char('s'))],
        action: Action::Stage,
    },
    Binding {
        label: Some("(D)iscard       "),
        triggers: &[key(KeyCode::Char('D'))],
        action: Action::Discard,
    },
    Binding {
        label: Some("(u)nstage       "),
        triggers: &[key(KeyCode::Char('u'))],
        action: Action::Unstage,
    },
    Binding {
        label: None,
        triggers: &[key(KeyCode::Char('H'))],
        action: Action::ToggleLegend,
    },
];

/// Returns the index of the row one of whose triggers is `input`.
///
/// The first matching row wins, which is also the order the legend lists
/// them in.
pub fn resolve(input: KeyInput) -> Option<usize> {
    BINDINGS
        .iter()
        .position(|binding| binding.triggers.contains(&input))
}
