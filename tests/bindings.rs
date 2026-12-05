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
