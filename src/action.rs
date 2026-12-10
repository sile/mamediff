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
    /// Move the view, and not the cursor, by the given number of rows: negative
    /// towards the top.
    Scroll {
        /// The number of rows one notch moves the view.
        step: isize,
    },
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
    /// Re-read both diffs, keeping the cursor on the node it is on.
    Reload,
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
            // The step is the notch's own and is not read here: a tree with
            // rows to move through is one the wheel has something to scroll.
            Self::Scroll { .. } => tree.rows() > 1,
            Self::MoveLeft => tree.can_cursor_left(),
            Self::MoveRight => tree.can_cursor_right(),
            Self::ToggleExpand => tree.can_toggle(),
            Self::Stage => tree.can_stage_or_discard(),
            Self::Discard => tree.can_stage_or_discard(),
            Self::Unstage => tree.can_unstage(),
            // A reload is not about the cursor: it is worth running from the
            // root, from a file, and while both diffs are empty -- which is
            // the state a reader is in right after adding everything in
            // another window.
            Self::Reload => true,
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
    pub triggers: &'static [tuinix::KeyInput],
    /// What the row does when one of its triggers is pressed.
    pub action: Action,
}

const fn key(code: tuinix::KeyCode) -> tuinix::KeyInput {
    tuinix::KeyInput {
        ctrl: false,
        alt: false,
        code,
    }
}

const fn ctrl(ch: char) -> tuinix::KeyInput {
    tuinix::KeyInput {
        ctrl: true,
        alt: false,
        code: tuinix::KeyCode::Char(ch),
    }
}

/// Every binding the application knows, in the order the legend lists them.
pub const BINDINGS: &[Binding] = &[
    Binding {
        label: Some("(q)uit [ESC,C-c]"),
        triggers: &[
            key(tuinix::KeyCode::Char('q')),
            key(tuinix::KeyCode::Escape),
            ctrl('c'),
        ],
        action: Action::Quit,
    },
    // A reload is always shown, so it sits right under `Quit` rather than with
    // the rows that change the index: those grey out when the cursor has
    // nothing for them, and a row that comes and goes would move every row
    // below it. The two rows at the top are the ones every state has.
    Binding {
        label: Some("(R)eload        "),
        triggers: &[key(tuinix::KeyCode::Char('R')), ctrl('r')],
        action: Action::Reload,
    },
    Binding {
        label: Some("(r)ecenter [C-l]"),
        triggers: &[key(tuinix::KeyCode::Char('r')), ctrl('l')],
        action: Action::Recenter,
    },
    Binding {
        label: Some("(↑)      [k,C-p]"),
        triggers: &[
            key(tuinix::KeyCode::Char('k')),
            ctrl('p'),
            key(tuinix::KeyCode::Up),
        ],
        action: Action::MoveUp,
    },
    Binding {
        label: Some("(↓)      [j,C-n]"),
        triggers: &[
            key(tuinix::KeyCode::Char('j')),
            ctrl('n'),
            key(tuinix::KeyCode::Down),
        ],
        action: Action::MoveDown,
    },
    Binding {
        label: Some("(←)      [h,C-b]"),
        triggers: &[
            key(tuinix::KeyCode::Char('h')),
            ctrl('b'),
            key(tuinix::KeyCode::Left),
        ],
        action: Action::MoveLeft,
    },
    Binding {
        label: Some("(→)      [l,C-f]"),
        triggers: &[
            key(tuinix::KeyCode::Char('l')),
            ctrl('f'),
            key(tuinix::KeyCode::Right),
        ],
        action: Action::MoveRight,
    },
    Binding {
        label: Some("(t)oggle   [TAB]"),
        triggers: &[key(tuinix::KeyCode::Char('t')), key(tuinix::KeyCode::Tab)],
        action: Action::ToggleExpand,
    },
    Binding {
        label: Some("(s)tage         "),
        triggers: &[key(tuinix::KeyCode::Char('s'))],
        action: Action::Stage,
    },
    Binding {
        label: Some("(D)iscard       "),
        triggers: &[key(tuinix::KeyCode::Char('D'))],
        action: Action::Discard,
    },
    Binding {
        label: Some("(u)nstage       "),
        triggers: &[key(tuinix::KeyCode::Char('u'))],
        action: Action::Unstage,
    },
    Binding {
        label: None,
        triggers: &[key(tuinix::KeyCode::Char('H'))],
        action: Action::ToggleLegend,
    },
];

/// Returns the index of the row one of whose triggers is `input`.
///
/// The first matching row wins, which is also the order the legend lists
/// them in.
pub fn resolve(input: tuinix::KeyInput) -> Option<usize> {
    BINDINGS
        .iter()
        .position(|binding| binding.triggers.contains(&input))
}
