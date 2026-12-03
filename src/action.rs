use tuinix::{KeyCode, KeyInput};

use crate::widget_diff_tree::DiffTreeWidget;

#[derive(Debug, Clone)]
pub enum Action {
    Quit,
    Recenter,
    MoveUp,
    MoveDown,
    MoveLeft,
    MoveRight,
    ToggleExpand,
    Stage,
    Discard,
    Unstage,
    ToggleLegend,
    InitLegend {
        hide: bool,
        label_show: String,
        label_hide: String,
        highlight_active_binding: bool,
    },
}

impl Action {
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
            Self::InitLegend { .. } => true,
        }
    }
}

impl mame::action::Action for Action {}

/// One row of the legend and of the binding table.
///
/// The row is the text the user reads in the legend, written out rather than
/// built from the triggers so that the brackets around the active key and the
/// columns that line the labels up are part of the source. `ToggleLegend` has
/// no label: pressing `H` hides the legend, so a row that explains how to
/// bring it back would only be visible when it is already there.
#[derive(Debug)]
pub struct Binding {
    pub label: Option<&'static str>,
    pub triggers: &'static [KeyInput],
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

impl<'text, 'raw> TryFrom<nojson::RawJsonValue<'text, 'raw>> for Action {
    type Error = nojson::JsonParseError;

    fn try_from(value: nojson::RawJsonValue<'text, 'raw>) -> Result<Self, Self::Error> {
        let ty = value.to_member("type")?.required()?;

        match ty.to_unquoted_string_str()?.as_ref() {
            "quit" => Ok(Self::Quit),
            "recenter" => Ok(Self::Recenter),
            "move-up" => Ok(Self::MoveUp),
            "move-down" => Ok(Self::MoveDown),
            "move-left" => Ok(Self::MoveLeft),
            "move-right" => Ok(Self::MoveRight),
            "toggle-expand" => Ok(Self::ToggleExpand),
            "stage" => Ok(Self::Stage),
            "discard" => Ok(Self::Discard),
            "unstage" => Ok(Self::Unstage),
            "toggle-legend" => Ok(Self::ToggleLegend),
            "init-legend" => {
                let hide = value
                    .to_member("hide")?
                    .map(bool::try_from)?
                    .unwrap_or_default();
                let highlight_active_binding = value
                    .to_member("highlight_active_binding")?
                    .map(bool::try_from)?
                    .unwrap_or_default();
                let labels = value.to_member("labels")?.required()?;
                let label_show = labels.to_member("show")?.required()?.try_into()?;
                let label_hide = labels.to_member("hide")?.required()?.try_into()?;
                Ok(Self::InitLegend {
                    hide,
                    label_show,
                    label_hide,
                    highlight_active_binding,
                })
            }
            type_name => Err(ty.invalid(format!("unknown action type: {type_name:?}"))),
        }
    }
}
