use super::*;

fn value_rules() -> OpponentRules {
    rules(vec![script(
        "Qualified outer value",
        vec![call(
            "SKIRMISH_VALUE_IN_AREA",
            vec![
                parameter("<This Player>", 0),
                parameter("", 0),
                parameter("", 1),
                parameter("[Skirmish]MyOuterPerimeter", 0),
            ],
        )],
        vec![],
    )])
}

fn unit_rules() -> OpponentRules {
    let mut rules = value_rules();
    let call = &mut rules.factions[0].scripts[0].conditions[0][0];
    call.name = "PLAYER_HAS_COMPARISON_UNIT_TYPE_IN_TRIGGER_AREA".into();
    call.parameters.insert(3, parameter("Fixture", 0));
    rules
}

#[test]
fn missing_qualified_value_area_returns_false_before_cache_without_mutation() {
    let mut game = crate::skirmish::tests::game();
    let mut rules = value_rules();
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Hard, 0);
    state.start = 4;
    // Original Twilight Flame spells this perimeter "OuterPerimter5".
    rules.map.areas.push(AiArea {
        name: "OuterPerimter5".into(),
        points: vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0]],
    });
    assert_eq!(
        scripts::conditions(&mut game, &rules, &mut state, 0, None),
        Some(false)
    );
    assert!(state.cached_conditions.is_empty());
    state.cached_conditions.insert((0, 0, 0), (0, true));
    let before = state.cached_conditions.clone();
    assert_eq!(
        scripts::conditions(&mut game, &rules, &mut state, 0, None),
        Some(false)
    );
    assert_eq!(state.cached_conditions, before);
    state.cached_conditions.clear();
    rules.map.areas[0].name = "OuterPerimeter5".into();
    assert_eq!(
        scripts::conditions(&mut game, &rules, &mut state, 0, None),
        Some(true),
        "the first valid zero-value query must evaluate normally"
    );
    assert_eq!(state.cached_conditions.len(), 1);
}

#[test]
fn missing_value_area_does_not_accept_malformed_parameters_or_consult_cached_result() {
    let mut game = crate::skirmish::tests::game();
    for count in 0..4 {
        let mut rules = value_rules();
        rules.factions[0].scripts[0].conditions[0][0]
            .parameters
            .truncate(count);
        let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Hard, 0);
        state.cached_conditions.insert((0, 0, 0), (0, true));
        let before = state.cached_conditions.clone();
        assert_eq!(
            scripts::conditions(&mut game, &rules, &mut state, 0, None),
            None
        );
        assert_eq!(state.cached_conditions, before);
    }
}

#[test]
fn missing_qualified_unit_area_returns_false_before_cache_without_mutation() {
    let mut game = crate::skirmish::tests::game();
    let rules = unit_rules();
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Hard, 0);
    assert_eq!(
        scripts::conditions(&mut game, &rules, &mut state, 0, None),
        Some(false)
    );
    assert!(state.cached_conditions.is_empty());
    state.cached_conditions.insert((0, 0, 0), (0, true));
    let before = state.cached_conditions.clone();
    assert_eq!(
        scripts::conditions(&mut game, &rules, &mut state, 0, None),
        Some(false)
    );
    assert_eq!(state.cached_conditions, before);
}

#[test]
fn missing_unit_area_does_not_accept_malformed_parameters_or_consult_cached_result() {
    let mut game = crate::skirmish::tests::game();
    for count in 0..5 {
        let mut rules = unit_rules();
        rules.factions[0].scripts[0].conditions[0][0]
            .parameters
            .truncate(count);
        let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Hard, 0);
        state.cached_conditions.insert((0, 0, 0), (0, true));
        let before = state.cached_conditions.clone();
        assert_eq!(
            scripts::conditions(&mut game, &rules, &mut state, 0, None),
            None
        );
        assert_eq!(state.cached_conditions, before);
    }
}

#[test]
fn area_conditions_distinguish_missing_native_enemy_from_unsupported_player_token() {
    let mut game = crate::skirmish::tests::game();
    for mut rules in [value_rules(), unit_rules()] {
        rules.map.areas.push(AiArea {
            name: "OuterPerimeter1".into(),
            points: vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0]],
        });
        rules.factions[0].scripts[0].conditions[0][0].parameters[0].text =
            "<This Player's Enemy>".into();
        let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Hard, 0);
        state.start = 0;
        state.enemy = None;
        state.cached_conditions.insert((0, 0, 0), (0, true));
        let before = state.cached_conditions.clone();
        assert_eq!(
            scripts::conditions(&mut game, &rules, &mut state, 0, None),
            Some(false),
            "native null Player must return false before a cached true result"
        );
        assert_eq!(state.cached_conditions, before);
        rules.factions[0].scripts[0].conditions[0][0].parameters[0].text =
            "<Unsupported Player>".into();
        assert_eq!(
            scripts::conditions(&mut game, &rules, &mut state, 0, None),
            None,
            "an unsupported token must retain explicit admission failure"
        );
        assert_eq!(state.cached_conditions, before);
    }
}
