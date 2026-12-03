use super::*;

fn sequence_fixture() -> (Skirmish, Arc<OpponentRules>, State) {
    let mut game = crate::skirmish::tests::game();
    let mut first = script(
        "First",
        Vec::new(),
        (0..25)
            .map(|_| {
                call(
                    "INCREMENT_COUNTER",
                    vec![parameter("", 1), parameter("Order", 0)],
                )
            })
            .collect(),
    );
    first.flags |= 32;
    let mut second = script(
        "Second",
        Vec::new(),
        vec![call(
            "SET_COUNTER",
            vec![parameter("Order", 0), parameter("", 99)],
        )],
    );
    second.flags |= 32;
    let mut rules = rules(vec![first, second]);
    rules.factions[0].teams.push(recipe());
    let rules = Arc::new(rules);
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
    state.teams.push(Team::new(Some(0), 0, 2));
    let kind = game.type_for(1, Kind::Infantry).unwrap();
    state.teams[0]
        .members
        .push(game.spawn(kind, 1, [500.0, 300.0], true));
    bind_team(&mut game, &mut state, 0);
    for name in ["First", "Second"] {
        assert!(
            teams::action(
                &mut game,
                &rules,
                &mut state,
                &call(
                    "TEAM_EXECUTE_SEQUENTIAL_SCRIPT",
                    vec![parameter("<This Team>", 0), parameter(name, 0)],
                ),
                Some(0)
            )
            .is_some()
        );
    }
    (game, rules, state)
}

#[test]
fn sequential_scripts_append_fifo_and_limit_same_frame_progress() {
    let (mut game, rules, state) = sequence_fixture();
    assert_eq!(state.teams[0].pending_sequences.len(), 1);
    assert_eq!(game.opponent_sequences, [(1, 0)]);
    game.opponents[1] = Some(Opponent { rules, state });
    game.progress_opponent_sequences();
    let state = &game.opponents[1].as_ref().unwrap().state;
    assert_eq!(state.counters["Order"].value, 21);
    assert_eq!(state.teams[0].sequence, Some((0, 21)));
    game.progress_opponent_sequences();
    let state = &game.opponents[1].as_ref().unwrap().state;
    assert_eq!(state.counters["Order"].value, 99);
    assert!(state.teams[0].sequence.is_none());
    assert!(state.teams[0].pending_sequences.is_empty());
    assert!(game.opponent_sequences.is_empty());
}

#[test]
fn sequential_dead_group_executes_current_action_then_cancels_pending_scripts() {
    let (mut game, rules, state) = sequence_fixture();
    game.entities[state.teams[0].members[0]].set_effectively_dead(true);
    game.opponents[1] = Some(Opponent { rules, state });
    game.progress_opponent_sequences();
    let state = &game.opponents[1].as_ref().unwrap().state;
    assert_eq!(state.counters["Order"].value, 1);
    assert!(state.teams[0].pending_sequences.is_empty());
    assert!(game.opponent_sequences.is_empty());
}

#[test]
fn sequential_deleted_team_cancels_before_executing_any_action() {
    let (mut game, rules, mut state) = sequence_fixture();
    state.teams[0].deleted = true;
    game.opponents[1] = Some(Opponent { rules, state });
    game.progress_opponent_sequences();
    let state = &game.opponents[1].as_ref().unwrap().state;
    assert!(!state.counters.contains_key("Order"));
    assert!(state.teams[0].pending_sequences.is_empty());
    assert!(game.opponent_sequences.is_empty());
}

#[test]
fn all_player_globals_observe_enemy_entry_before_native_team_flags_reset() {
    let mut game = crate::skirmish::tests::game();
    game.layout.starts.push(crate::skirmish::PlayerStart {
        position: [400.0, 500.0],
        rally: None,
    });
    let mut slots = game.legacy_slots(Faction::Gla, Some(Faction::Gla));
    slots[2].occupied = true;
    for slot in &mut slots[1..] {
        slot.difficulty = Some(OpponentDifficulty::Easy);
    }
    game.reset_slots(slots).unwrap();
    let mut observer = script(
        "Observe",
        vec![call(
            "PLAYER_HAS_COMPARISON_UNIT_TYPE_IN_TRIGGER_AREA",
            vec![
                parameter("<This Player's Enemy>", 0),
                parameter("", 4),
                parameter("", 0),
                parameter("Fixture", 0),
                parameter("CombatZone", 0),
            ],
        )],
        vec![call(
            "INCREMENT_COUNTER",
            vec![parameter("", 1), parameter("Observed", 0)],
        )],
    );
    observer.flags = 5;
    let mut rules = rules(vec![observer]);
    rules.factions[0].teams.push(recipe());
    rules.map.areas.push(AiArea {
        name: "CombatZone".into(),
        points: vec![
            [400.0, 250.0],
            [550.0, 250.0],
            [550.0, 400.0],
            [400.0, 400.0],
        ],
    });
    let rules = Arc::new(rules);
    game.opponent_rules = Some(rules.clone());
    let mut first = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
    first.scripts[0].active = false;
    first.next_enemy_check = u64::MAX;
    first.teams.push(Team::new(Some(0), 0, 1));
    let kind = game.type_for(1, Kind::Infantry).unwrap();
    let member = game.spawn(kind, 1, [300.0, 300.0], true);
    first.teams[0].members.push(member);
    bind_team(&mut game, &mut first, 0);
    let mut second = State::new(&mut game, &rules, 2, OpponentDifficulty::Easy, 0);
    second.enemy = Some(1);
    second.next_enemy_check = u64::MAX;
    game.opponents[1] = Some(Opponent {
        rules: rules.clone(),
        state: first,
    });
    game.opponents[2] = Some(Opponent {
        rules,
        state: second,
    });
    let human_kind = game.type_for(0, Kind::Infantry).unwrap();
    let human_member = game.spawn(human_kind, 0, [300.0, 350.0], true);
    game.tick = 10;
    game.update_opponent_scripts();
    assert!(
        !game.opponents[2]
            .as_ref()
            .unwrap()
            .state
            .counters
            .contains_key("Observed")
    );
    game.tick += 1;
    game.set_object_position(member, [500.0, 300.0, 0.0]);
    game.set_object_position(human_member, [450.0, 350.0, 0.0]);
    let default = game.team_membership.default_team(0);
    assert!(game.trigger_state.entered_teams.contains(&default));
    game.update_opponent_scripts();
    assert_eq!(
        game.opponents[2].as_ref().unwrap().state.counters["Observed"].value,
        1
    );
    assert!(game.trigger_state.entered_teams.is_empty());
}

#[test]
fn general_repeat_launch_idles_guard_before_chaining_existing_sequence() {
    let (mut game, rules, mut state) = sequence_fixture();
    let actor = state.teams[0].members[0];
    game.set_order(actor, crate::skirmish::Order::Guard([500.0, 300.0]));
    let pending = state.teams[0].sequence;
    assert!(!game.entities[actor].ai_idle());
    assert!(teams::sequence(&mut game, &rules, &mut state, 0));
    assert_eq!(state.teams[0].sequence, pending);
    assert!(!state.counters.contains_key("Order"));
    // ScriptActions::doTeamStartSequentialScript idles before append, even
    // when a previous sequential script is still waiting behind Guard.
    assert!(
        teams::action(
            &mut game,
            &rules,
            &mut state,
            &call(
                "TEAM_EXECUTE_SEQUENTIAL_SCRIPT",
                vec![parameter("<This Team>", 0), parameter("First", 0)]
            ),
            Some(0),
        )
        .is_some()
    );
    assert!(matches!(
        game.entities[actor].ai.order,
        crate::skirmish::Order::Idle
    ));
    assert_eq!(
        state.teams[0].sequence, pending,
        "append preserves current instruction"
    );
    assert_eq!(
        state.teams[0]
            .pending_sequences
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        [1, 0]
    );
    assert!(!teams::sequence(&mut game, &rules, &mut state, 0));
    assert_eq!(
        state.counters["Order"].value, 1,
        "the original waiting instruction can now execute"
    );
}
