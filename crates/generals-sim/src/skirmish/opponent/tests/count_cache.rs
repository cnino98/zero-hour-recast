use super::*;

fn compared(player: &str, name: &str, operator: i32, amount: i32) -> AiCall {
    call(
        "PLAYER_HAS_OBJECT_COMPARISON",
        vec![
            parameter(player, 0),
            parameter("", operator),
            parameter("", amount),
            parameter(name, 0),
        ],
    )
}
fn built(player: &str, name: &str) -> AiCall {
    call(
        "BUILT_BY_PLAYER",
        vec![parameter(name, 0), parameter(player, 0)],
    )
}
fn fixture(condition: AiCall) -> (Skirmish, OpponentRules, State, usize) {
    let mut game = crate::skirmish::tests::game();
    let builder = game.type_for(1, Kind::Builder).unwrap();
    game.catalog[builder].name = "CountBuilder".into();
    let center = game.type_for(1, Kind::CommandCenter).unwrap();
    game.catalog[center].name = "CountCenter".into();
    let rules = rules(vec![script("Count", vec![condition], Vec::new())]);
    let state = State::new(&mut game, &rules, 1, OpponentDifficulty::Hard, 0);
    (game, rules, state, builder)
}
fn evaluate(game: &mut Skirmish, rules: &OpponentRules, state: &mut State) -> Option<bool> {
    scripts::conditions(game, rules, state, 0, None)
}
fn evaluate_fresh(
    game: &mut Skirmish,
    rules: &mut OpponentRules,
    state: &mut State,
    condition: AiCall,
) -> Option<bool> {
    let index = rules.factions[0].scripts.len();
    rules.factions[0]
        .scripts
        .push(script("Fresh condition", vec![condition], Vec::new()));
    scripts::conditions(game, rules, state, index, None)
}

#[test]
fn count_conditions_keep_native_same_frame_staleness_then_observe_a_new_notification_frame() {
    for condition in [
        compared("<This Player>", "CountBuilder", 2, 1),
        built("<This Player>", "CountBuilder"),
    ] {
        let (mut game, rules, mut state, builder) = fixture(condition);
        assert_eq!(evaluate(&mut game, &rules, &mut state), Some(true));
        let frame = game.trigger_state.object_count_changed_at;
        game.spawn(builder, 1, [650.0, 400.0], true);
        assert_eq!(game.trigger_state.object_count_changed_at, frame);
        let random = game.random;
        assert_eq!(evaluate(&mut game, &rules, &mut state), Some(true));
        assert_eq!(game.random, random);
        game.step();
        game.spawn(builder, 1, [675.0, 400.0], true);
        assert_eq!(game.trigger_state.object_count_changed_at, game.tick);
        let expected = rules.factions[0].scripts[0].conditions[0][0].name == "BUILT_BY_PLAYER";
        assert_eq!(evaluate(&mut game, &rules, &mut state), Some(expected));
        assert_eq!(state.cached_conditions[&(0, 0, 0)].0, game.tick);
    }
}

#[test]
fn native_counts_use_registered_members_not_health_or_selling_and_exclude_under_construction() {
    let (mut game, mut rules, mut state, _) =
        fixture(compared("<This Player>", "CountCenter", 2, 1));
    let center = game
        .entities
        .iter()
        .position(|actor| actor.owner == 1 && game.catalog[actor.type_index].name == "CountCenter")
        .unwrap();
    let health = game.entities[center].health;
    game.entities[center].health = 0.0;
    assert!(!game.entities[center].complete());
    assert_eq!(
        evaluate_fresh(
            &mut game,
            &mut rules,
            &mut state,
            compared("<This Player>", "CountCenter", 2, 1)
        ),
        Some(true)
    );
    game.entities[center].health = health;
    game.entities[center].build_progress = 0.5;
    assert_eq!(
        evaluate_fresh(
            &mut game,
            &mut rules,
            &mut state,
            compared("<This Player>", "CountCenter", 2, 0)
        ),
        Some(true)
    );
    game.entities[center].build_progress = 1.0;
    game.sell(1, center).unwrap();
    assert!(game.entities[center].selling() && !game.entities[center].complete());
    assert_eq!(
        evaluate_fresh(
            &mut game,
            &mut rules,
            &mut state,
            compared("<This Player>", "CountCenter", 2, 1)
        ),
        Some(true)
    );
    game.destroy_maintenance_object(center);
    game.process_update_destruction();
    assert_eq!(
        evaluate_fresh(
            &mut game,
            &mut rules,
            &mut state,
            compared("<This Player>", "CountCenter", 2, 0)
        ),
        Some(true)
    );
}

#[test]
fn count_variations_overlap_once_all_comparisons_and_list_alias_overrides_template_name() {
    let (mut game, mut rules, mut state, _) = fixture(compared("<This Player>", "Both", 2, 2));
    let mut variant = crate::skirmish::tests::fixture_type(Faction::China, Kind::Builder);
    variant.name = "CountVariation".into();
    variant.reskin = Some("CountBuilder".into());
    let index = game.catalog.len();
    game.catalog.push(variant);
    game.spawn(index, 1, [650.0, 400.0], true);
    state.object_lists.insert(
        "Both".into(),
        vec!["CountBuilder".into(), "CountVariation".into()],
    );
    rules.factions[0].scripts.clear();
    for (operator, expected) in [false, true, true, true, false, false]
        .into_iter()
        .enumerate()
    {
        rules.factions[0].scripts.push(script(
            "Comparison",
            vec![compared(
                "<This Player>",
                "Both",
                i32::try_from(operator).unwrap(),
                2,
            )],
            Vec::new(),
        ));
        assert_eq!(
            scripts::conditions(&mut game, &rules, &mut state, operator, None),
            Some(expected)
        );
    }
    state
        .object_lists
        .insert("CountBuilder".into(), vec!["CountCenter".into()]);
    assert_eq!(
        evaluate_fresh(
            &mut game,
            &mut rules,
            &mut state,
            compared("<This Player>", "CountBuilder", 2, 1)
        ),
        Some(true)
    );
}

#[test]
fn owner_transfer_keeps_native_cache_until_notification_and_new_match_starts_without_custom_data() {
    let (mut game, mut rules, mut old_owner, _) =
        fixture(compared("<This Player>", "CountBuilder", 2, 1));
    let mut new_owner = State::new(&mut game, &rules, 0, OpponentDifficulty::Hard, 0);
    assert_eq!(evaluate(&mut game, &rules, &mut old_owner), Some(true));
    assert_eq!(evaluate(&mut game, &rules, &mut new_owner), Some(true));
    let actor = game
        .entities
        .iter()
        .position(|actor| actor.owner == 1 && game.catalog[actor.type_index].name == "CountBuilder")
        .unwrap();
    let frame = game.trigger_state.object_count_changed_at;
    game.transfer_maintenance_owner(actor, 0);
    assert_eq!(game.trigger_state.object_count_changed_at, frame);
    assert_eq!(evaluate(&mut game, &rules, &mut old_owner), Some(true));
    assert_eq!(evaluate(&mut game, &rules, &mut new_owner), Some(true));
    game.step();
    let tank = game.type_for(0, Kind::Tank).unwrap();
    game.spawn(tank, 0, [700.0, 400.0], true);
    assert_eq!(evaluate(&mut game, &rules, &mut old_owner), Some(false));
    assert_eq!(evaluate(&mut game, &rules, &mut new_owner), Some(false));
    assert_eq!(
        evaluate_fresh(
            &mut game,
            &mut rules,
            &mut new_owner,
            compared("<This Player>", "CountBuilder", 2, 2)
        ),
        Some(true)
    );
    game.reset(Faction::Gla, Faction::Gla).unwrap();
    let mut reset = State::new(&mut game, &rules, 1, OpponentDifficulty::Hard, 0);
    assert!(reset.cached_conditions.is_empty());
    assert_eq!(game.trigger_state.object_count_changed_at, 0);
    assert_eq!(evaluate(&mut game, &rules, &mut reset), Some(true));
}

#[test]
fn count_cache_respects_missing_runtime_player_and_built_template_guards() {
    let (mut game, rules, mut state, _) = fixture(built("<This Player>", "ListOnly"));
    state
        .object_lists
        .insert("ListOnly".into(), vec!["CountBuilder".into()]);
    assert_eq!(evaluate(&mut game, &rules, &mut state), Some(false));
    assert!(
        state.cached_conditions.is_empty(),
        "missing BuiltByPlayer template returns before caching"
    );
    let (mut game, rules, mut state, _) =
        fixture(compared("<This Player's Enemy>", "Missing", 2, 0));
    state.enemy = None;
    assert_eq!(evaluate(&mut game, &rules, &mut state), Some(false));
    assert!(state.cached_conditions.is_empty());
    state.cached_conditions.insert(
        (0, 0, 0),
        (game.trigger_state.object_count_changed_at, true),
    );
    assert_eq!(
        evaluate(&mut game, &rules, &mut state),
        Some(true),
        "native count cache precedes runtime Player resolution"
    );
    let (mut game, rules, mut state, _) = fixture(compared("<This Player>", "Missing", 2, 0));
    assert_eq!(evaluate(&mut game, &rules, &mut state), Some(true));
    assert_eq!(
        state.cached_conditions.len(),
        1,
        "comparison of zero templates still caches"
    );
}

#[test]
fn malformed_or_unsupported_count_calls_do_not_accept_seeded_custom_data() {
    for condition in [
        built("<This Player>", "CountBuilder"),
        compared("<This Player>", "CountBuilder", 2, 1),
    ] {
        for length in 0..condition.parameters.len() {
            let mut malformed = call(&condition.name, Vec::new());
            malformed.parameters.extend(
                condition
                    .parameters
                    .iter()
                    .take(length)
                    .map(|p| parameter(&p.text, p.integer)),
            );
            let (mut game, rules, mut state, _) = fixture(malformed);
            state.cached_conditions.insert(
                (0, 0, 0),
                (game.trigger_state.object_count_changed_at, true),
            );
            assert_eq!(evaluate(&mut game, &rules, &mut state), None);
            assert!(state.cached_conditions[&(0, 0, 0)].1);
        }
    }
    let (mut game, rules, mut state, _) =
        fixture(compared("<Unsupported Player>", "CountBuilder", 2, 1));
    assert_eq!(evaluate(&mut game, &rules, &mut state), None);
    assert!(state.cached_conditions.is_empty());
}

#[test]
fn built_false_custom_data_is_cached_until_a_later_native_object_notification() {
    let (mut game, mut rules, mut state, _) =
        fixture(built("<This Player's Enemy>", "CountSpawned"));
    let mut template = crate::skirmish::tests::fixture_type(Faction::Gla, Kind::Builder);
    template.name = "CountSpawned".into();
    let builder = game.catalog.len();
    game.catalog.push(template);
    state.enemy = Some(0);
    assert_eq!(evaluate(&mut game, &rules, &mut state), Some(false));
    assert!(!state.cached_conditions[&(0, 0, 0)].1);
    game.spawn(builder, 0, [650.0, 400.0], true);
    assert_eq!(
        evaluate_fresh(
            &mut game,
            &mut rules,
            &mut state,
            compared("<This Player's Enemy>", "CountSpawned", 2, 1)
        ),
        Some(true)
    );
    assert_eq!(evaluate(&mut game, &rules, &mut state), Some(false));
    game.step();
    game.spawn(builder, 0, [675.0, 400.0], true);
    assert_eq!(evaluate(&mut game, &rules, &mut state), Some(true));
}

#[test]
fn object_list_maintenance_changes_resolution_without_inventing_a_count_frame_notification() {
    let (mut game, mut rules, mut state, _) =
        fixture(compared("<This Player>", "CountBuilder", 2, 1));
    assert_eq!(evaluate(&mut game, &rules, &mut state), Some(true));
    let frame = game.trigger_state.object_count_changed_at;
    scripts::execute(
        &mut game,
        &rules,
        &mut state,
        &call(
            "OBJECTLIST_ADDOBJECTTYPE",
            vec![parameter("CountBuilder", 0), parameter("Missing", 0)],
        ),
        None,
    );
    assert_eq!(game.trigger_state.object_count_changed_at, frame);
    assert_eq!(
        evaluate_fresh(
            &mut game,
            &mut rules,
            &mut state,
            compared("<This Player>", "CountBuilder", 2, 0)
        ),
        Some(true)
    );
    assert_eq!(evaluate(&mut game, &rules, &mut state), Some(true));
}

#[test]
fn built_empty_resolved_list_returns_before_caching_even_when_template_exists() {
    for list in [Vec::new(), vec!["Missing".into()]] {
        let (mut game, rules, mut state, _) = fixture(built("<This Player>", "CountBuilder"));
        state.object_lists.insert("CountBuilder".into(), list);
        assert_eq!(evaluate(&mut game, &rules, &mut state), Some(false));
        assert!(state.cached_conditions.is_empty());
        state
            .object_lists
            .insert("CountBuilder".into(), vec!["CountBuilder".into()]);
        assert_eq!(evaluate(&mut game, &rules, &mut state), Some(true));
        assert_eq!(state.cached_conditions.len(), 1);
    }
}

#[test]
fn sold_unfinished_rebuild_retains_native_under_construction_status_and_does_not_count() {
    let (mut game, mut rules, mut state, _) =
        fixture(compared("<This Player>", "CountCenter", 2, 1));
    let worker = game
        .entities
        .iter()
        .position(|actor| actor.owner == 1 && game.catalog[actor.type_index].name == "CountBuilder")
        .unwrap();
    let template = game.type_for(1, Kind::CommandCenter).unwrap();
    let rebuilding = game.construct_rebuilding_object(worker, template, [650.0, 400.0, 0.0], 0.0);
    assert_eq!(
        evaluate_fresh(
            &mut game,
            &mut rules,
            &mut state,
            compared("<This Player>", "CountCenter", 2, 1)
        ),
        Some(true)
    );
    game.sell_structure(rebuilding);
    assert!(game.entities[rebuilding].selling());
    assert!(!game.entities[rebuilding].under_construction());
    assert_ne!(game.object_status_bits(rebuilding) & (1 << 3), 0);
    assert_eq!(
        evaluate_fresh(
            &mut game,
            &mut rules,
            &mut state,
            compared("<This Player>", "CountCenter", 2, 1)
        ),
        Some(true)
    );
}
