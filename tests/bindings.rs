#[test]
fn every_trigger_resolves_to_its_own_row() {
    for (index, binding) in mamediff::action::BINDINGS.iter().enumerate() {
        for trigger in binding.triggers {
            assert_eq!(
                mamediff::action::resolve(*trigger),
                Some(index),
                "{trigger:?} should resolve to row {index}"
            );
        }
    }
}

#[test]
fn no_trigger_is_bound_twice() {
    for (index, binding) in mamediff::action::BINDINGS.iter().enumerate() {
        for trigger in binding.triggers {
            let earlier = mamediff::action::BINDINGS[..index]
                .iter()
                .any(|b| b.triggers.contains(trigger));
            assert!(!earlier, "{trigger:?} is bound more than once");
        }
    }
}

#[test]
fn only_the_legend_toggle_has_no_label() {
    for binding in mamediff::action::BINDINGS {
        let labelled = binding.label.is_some();
        let toggle = matches!(binding.action, mamediff::action::Action::ToggleLegend);
        assert_eq!(labelled, !toggle, "{:?} label", binding.action);
    }
}

/// Every trigger of a labelled row is named in its label, so that a key the
/// table resolves cannot be one the legend never shows.
///
/// The comparison is over the label's text rather than over its padding: a row
/// is padded to the column the other labels end at, and the padding is not a
/// key. A trigger is written the way the table writes it (`R`, `C-r`, `TAB`,
/// `ESC`, `↑`), which is the name the row's own label uses for the key.
#[test]
fn every_trigger_is_named_in_its_label() {
    for binding in mamediff::action::BINDINGS {
        let Some(label) = binding.label else {
            continue;
        };
        let label = label.trim_end();
        for trigger in binding.triggers {
            let code = format!("{:?}", trigger.code);
            let letter = code
                .rsplit_once("Char('")
                .and_then(|(_, rest)| rest.chars().next());
            let written = match (trigger.ctrl, letter) {
                (true, Some(c)) => format!("C-{c}"),
                (false, Some(c)) => c.to_string(),
                (true, None) => format!("C-{code}"),
                (false, None) => match code.as_str() {
                    "Escape" => "ESC".to_string(),
                    "Tab" => "TAB".to_string(),
                    "Up" => "↑".to_string(),
                    "Down" => "↓".to_string(),
                    "Left" => "←".to_string(),
                    "Right" => "→".to_string(),
                    _ => code,
                },
            };
            assert!(
                label.contains(&written),
                "{trigger:?} is bound to {:?} but its label {:?} does not name it",
                binding.action,
                label
            );
        }
    }
}
