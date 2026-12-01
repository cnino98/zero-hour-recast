//! `Player::onUnitCreated` must retain `AIPlayer`'s work-order team through all notifications.
use super::*;

#[test]
fn paid_production_retains_native_team_and_runs_creation_sequence_after_exit() {
    let mut game = crate::skirmish::tests::game();
    let unit = game.type_for(1, Kind::Infantry).unwrap();
    // The generic catalog names every kind "Fixture". Give this recipe a
    // distinct product and matching factory command so lookup selects infantry.
    game.catalog[unit].name = "RecipeInfantry".into();
    let factory_type = game.type_for(1, Kind::Barracks).unwrap();
    game.catalog[factory_type].buildable_objects = vec![game.catalog[unit].name.clone()];
    game.catalog[factory_type].production = Some(vec![(game.catalog[unit].name.clone(), 1)]);
    let factory = game.spawn(factory_type, 1, [650.0, 450.0], true);
    let mut created = script(
        "Created",
        vec![call("CONDITION_TRUE", Vec::new())],
        vec![call(
            "TEAM_EXECUTE_SEQUENTIAL_SCRIPT",
            vec![parameter("<This Team>", 0), parameter("Orders", 0)],
        )],
    );
    created.flags = 1 | 16 | 32; // Active Hard subroutine.
    let mut orders = script(
        "Orders",
        Vec::new(),
        vec![
            call(
                "SET_COUNTER",
                vec![parameter("Created", 0), parameter("", 1)],
            ),
            call(
                "INCREMENT_COUNTER",
                vec![parameter("", 1), parameter("Created", 0)],
            ),
        ],
    );
    orders.flags = 1 | 16 | 32;
    let mut rules = rules(vec![created, orders]);
    let mut template = recipe();
    template.units = vec![AiTeamUnit {
        name: "RecipeInfantry".into(),
        minimum: 1,
        maximum: 1,
    }];
    template.on_create = "Created".into();
    template.on_destroyed.clear();
    template.initial_idle_frames = 500;
    rules.factions[0].teams.push(template);
    let rules = Arc::new(rules);
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Hard, 0);
    teams::queue(&mut game, &rules, &mut state, 0, false);
    state.enabled = 0;
    let native = state.teams[0].native_instance.unwrap();
    assert_eq!(state.requests[0].orders[0].type_index, unit);
    let cash = game.players[1].cash;
    let cost = game.build_cost(1, unit);
    game.queue_unit(factory, unit).unwrap();
    assert_eq!(game.players[1].cash, cash - cost);
    state.requests[0].orders[0].producer = Some(factory);
    game.opponents[1] = Some(Opponent { rules, state });
    // This no-power fixture takes 750 frames at the native 0.2 production
    // speed. The 500-frame team timeout must retain its in-flight required unit.
    for _ in 0..1200 {
        game.step();
        if game.opponents[1]
            .as_ref()
            .unwrap()
            .state
            .counters
            .get("Created")
            .is_some_and(|counter| counter.value == 2)
        {
            break;
        }
    }
    let state = &game.opponents[1].as_ref().unwrap().state;
    assert!(state.unsupported.is_empty());
    assert_eq!(state.teams[0].members.len(), 1);
    let produced = state.teams[0].members[0];
    assert_eq!(game.entities[produced].producer, Some(factory));
    assert_eq!(game.team_membership.team_objects(native), &[produced]);
    assert!(game.team_membership.active(native));
    assert!(game.entities[produced].ai_idle());
    assert!(matches!(state.requests[0].phase, RequestPhase::Finished));
    assert_eq!(
        state.counters.get("Created").map(|counter| counter.value),
        Some(2)
    );
}
