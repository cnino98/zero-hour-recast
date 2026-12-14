use crate::skirmish::{
    locomotor::SavedGroundState,
    point_defense::tests::{missile_rules, missile_template},
    startup,
    tests::{game, register_update},
    turret,
};

#[test]
fn ai_constructor_draws_turret_then_locomotor_between_authored_deletions() {
    for ai_first in [false, true] {
        let mut game = game();
        let mut unit = missile_template(missile_rules(), 1.0);
        unit.update_modules.clear();
        unit.behavior_modules.clear();
        unit.behavior.instant_death.clear();
        unit.behavior.deletions = vec![[10, 20], [30, 40]];
        let mut turret = turret::Rules::source_defaults();
        turret.controlled_slots = 1;
        turret.idle_intervals = [7, 15];
        unit.turret = Some(turret);
        if ai_first {
            register_update(&mut unit, "MissileAIUpdate");
        }
        register_update(&mut unit, "DeletionUpdate");
        if !ai_first {
            register_update(&mut unit, "MissileAIUpdate");
        }
        register_update(&mut unit, "DeletionUpdate");
        register_update(&mut unit, "PhysicsBehavior");
        crate::skirmish::module_updates::validate_registrations(&unit).unwrap();
        let mut expected = game.random;
        let mut deletion = Vec::new();
        if !ai_first {
            deletion.push(10 + startup::random_between(&mut expected, 10));
        }
        let _ = startup::random_between(&mut expected, 8);
        let _ = SavedGroundState::from_template(game.tick, &unit.locomotor, &mut expected);
        if ai_first {
            deletion.push(10 + startup::random_between(&mut expected, 10));
        }
        deletion.push(30 + startup::random_between(&mut expected, 10));
        // AIUpdate::onObjectCreated creates three nested Idle machines and enters primary Idle.
        let offsets: [u32; 4] = std::array::from_fn(|_| startup::random_between(&mut expected, 60));
        let kind = game.catalog.len();
        game.catalog.push(unit);
        let id = game.spawn(kind, 0, [300.0, 200.0], true);
        assert_eq!(game.entities[id].behaviors.deletion_frames, deletion);
        assert_eq!(
            game.random, expected,
            "constructor must not run again onObjectCreated"
        );
        assert_eq!(game.entities[id].ai.idle.sleep_offset, offsets[3]);
        assert_eq!(game.entities[id].ai.surface_motion.len(), 1);
        assert_eq!(
            game.entities[id].ai.registration,
            Some(usize::from(!ai_first))
        );
    }
}

#[test]
fn waking_registered_ai_changes_only_its_deadline() {
    let mut game = game();
    let mut unit = missile_template(missile_rules(), 1.0);
    unit.turret = Some(turret::Rules::source_defaults());
    unit.turret.as_mut().unwrap().controlled_slots = 1;
    unit.turret.as_mut().unwrap().idle_intervals = [7, 15];
    let kind = game.catalog.len();
    game.catalog.push(unit);
    let id = game.spawn(kind, 0, [300.0, 200.0], true);
    let registration = game.entities[id].ai.registration.unwrap();
    game.entities[id].ai.mood.next_check = 88;
    game.entities[id].ai.mood.offset_check = true;
    game.entities[id].ai.motion.set_no_slow_down(true);
    game.entities[id].ai.motion.velocity = [1.0, 2.0];
    game.wake_update(id, registration, 90);
    let random = game.random;
    game.wake_ai_now(id);
    assert_eq!(game.update_remaining_sleep(id, registration), 1);
    assert_eq!(game.random, random);
    assert_eq!(game.entities[id].ai.mood.next_check, 88);
    assert!(game.entities[id].ai.mood.offset_check);
    assert!(game.entities[id].ai.motion.no_slow_down());
    assert_eq!(
        game.entities[id].ai.motion.velocity.map(f32::to_bits),
        [1.0_f32, 2.0].map(f32::to_bits)
    );
}

#[test]
fn order_reset_owns_construction_and_preserves_only_ground_move_continuations() {
    use crate::skirmish::{
        ConstructionPhase, Faction, Kind, Order, ai_goals, builder_disarm, path_service,
    };
    let unit = crate::skirmish::tests::fixture_type(Faction::Usa, Kind::Tank);
    for ground_move in [false, true] {
        let mut state =
            super::State::new(&unit, 0, [10.0, 20.0], &crate::skirmish::AiRules::default());
        state.command.set_goal_object(5, [20.0, 30.0, 40.0]);
        state.command.last_command_source = ai_goals::COMMAND_FROM_SCRIPT;
        state.command.path_extra_distance = 12.0;
        state.attack_context.forced = true;
        state.attack_context.ignoring_stealth = true;
        state.ignored_producer = Some(9);
        state.path_endpoint = Some([50.0, 60.0]);
        state.blocking.retry_at = Some(120);
        state.path_request.pending = Some(path_service::Request {
            goal: [50.0, 60.0, 0.0],
            range: 0.1,
            kind: path_service::Kind::Move,
        });
        // Nested movement can be Idle after either arrival or failure; the build task survives.
        state.order = Order::Idle;
        state.arrive_construction_dock(7, [10.0, 20.0]);
        assert!(matches!(state.order, Order::Build(7)));
        assert!(matches!(state.construction_phase, ConstructionPhase::Build));
        assert_eq!(state.construction_dock, Some([10.0, 20.0]));
        state.action_frames = 17.0;
        state.advance_command_revision();
        state.reset_for_order(Order::Move([50.0, 60.0]), ground_move);
        assert_eq!(state.command_revision, 1);
        assert!(matches!(state.order, Order::Move(_)));
        assert!(matches!(
            state.construction_phase,
            ConstructionPhase::Approach
        ));
        assert_eq!(state.construction_dock, None);
        assert_eq!(state.action_frames.to_bits(), 0.0_f32.to_bits());
        assert_eq!(state.blocking.retry_at, None);
        assert_eq!(state.ignored_producer, ground_move.then_some(9));
        assert_eq!(state.path_endpoint, ground_move.then_some([50.0, 60.0]));
        assert!(state.command.move_to.waiting);
        assert_eq!(state.command.goal_object, Some(5));
        assert_eq!(
            state.command.goal_position.map(f32::to_bits),
            [20.0, 30.0, 40.0].map(f32::to_bits)
        );
        assert_eq!(
            state.command.path_extra_distance.to_bits(),
            0.0_f32.to_bits()
        );
        assert!(state.attack_context.forced);
        assert!(!state.attack_context.ignoring_stealth);
        assert!(matches!(
            state.attack_context.source,
            builder_disarm::Source::Script
        ));
    }
}

#[test]
fn marking_ai_dead_does_not_enter_dead_state() {
    use crate::skirmish::ai_goals::MainState;
    let (mut game, actor) = crate::skirmish::ground_movement::tests::moving_tank();
    assert!(!game.entities[actor].is_ai_dead());
    game.mark_ai_dead(actor);
    assert!(game.entities[actor].is_ai_dead());
    assert!(game.entities[actor].is_effectively_dead());
    assert!(!matches!(
        game.entities[actor].ai.command.main_state,
        MainState::Dead
    ));
}
