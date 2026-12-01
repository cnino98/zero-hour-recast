use crate::skirmish::{Faction, Kind, ai_goals::MainState, tests::game};

#[test]
fn object_construction_and_final_destruction_stamp_without_an_opponent() {
    let mut game = game();
    game.tick = 17;
    let actor = game.spawn(5, 0, [300.0, 300.0], true);
    assert_eq!(game.trigger_state.object_count_changed_at, 17);

    game.tick = 18;
    game.destroy_maintenance_object(actor);
    assert!(game.entities[actor].exists());
    assert_eq!(game.trigger_state.object_count_changed_at, 17);
    game.tick = 19;
    game.process_update_destruction();
    assert!(!game.entities[actor].exists());
    assert_eq!(game.trigger_state.object_count_changed_at, 19);

    // Creation and destruction in this frame must not invent a revision number.
    let second = game.spawn(5, 0, [320.0, 300.0], true);
    game.destroy_maintenance_object(second);
    game.process_update_destruction();
    assert_eq!(game.trigger_state.object_count_changed_at, 19);
}

#[test]
fn projectile_and_inert_object_lifetimes_do_not_change_count_stamp() {
    for flag in ["PROJECTILE", "INERT"] {
        let mut game = game();
        game.catalog[5].kind_of.push(flag.into());
        game.tick = 17;
        let actor = game.spawn(5, 0, [300.0, 300.0], true);
        assert_eq!(game.trigger_state.object_count_changed_at, 0, "{flag}");
        game.tick = 18;
        game.destroy_maintenance_object(actor);
        game.process_update_destruction();
        assert!(!game.entities[actor].exists());
        assert_eq!(game.trigger_state.object_count_changed_at, 0, "{flag}");
    }
}

#[test]
fn completed_structure_changes_count_stamp_after_its_foundation_frame() {
    let mut game = game();
    let worker = game
        .entities
        .iter()
        .position(|actor| actor.owner == 0 && game.catalog[actor.type_index].kind == Kind::Builder)
        .unwrap();
    game.tick = 17;
    let building = game.spawn(3, 0, [300.0, 300.0], false);
    assert!(game.entities[building].under_construction());
    game.tick = 18;
    assert!(!game.construct_building_piece(worker, building));
    assert_eq!(game.trigger_state.object_count_changed_at, 17);
    // Ten seconds at the fixture's 20% power rate takes 1,500 frames.
    for _ in 0..1_501 {
        game.tick += 1;
        if game.construct_building_piece(worker, building) {
            break;
        }
    }
    assert!(game.entities[building].complete());
    assert!(!game.entities[building].under_construction());
    assert_eq!(game.trigger_state.object_count_changed_at, game.tick);
}

#[test]
fn ai_death_entry_not_marking_dead_changes_count_stamp() {
    let mut game = game();
    let actor = game.spawn(5, 0, [300.0, 300.0], true);
    game.tick = 17;
    game.mark_ai_dead(actor);
    assert!(game.entities[actor].is_effectively_dead());
    assert_eq!(game.trigger_state.object_count_changed_at, 0);
    game.update_ai_module(actor);
    assert!(matches!(
        game.entities[actor].ai.command.main_state,
        MainState::Dead
    ));
    assert_eq!(game.trigger_state.object_count_changed_at, 17);
    game.tick = 18;
    game.update_ai_module(actor);
    assert_eq!(game.trigger_state.object_count_changed_at, 17);
}

#[test]
fn production_notifies_even_when_object_constructor_is_excluded_and_owner_is_human() {
    let mut game = game();
    let producer = game.spawn(3, 0, [300.0, 300.0], true);
    game.catalog[5].kind_of.push("INERT".into());
    game.tick = 17;
    let unit = game.spawn_produced_unit(producer, 5, false).unwrap();
    assert!(game.entities[unit].complete());
    assert_eq!(game.entities[unit].producer, Some(producer));
    assert_eq!(game.trigger_state.object_count_changed_at, 17);
}

#[test]
fn replacement_completion_notifies_when_its_constructor_is_excluded() {
    let mut game = game();
    game.catalog[3].name = "ReplacementBarracks".into();
    game.catalog[3].kind_of.push("INERT".into());
    game.catalog[4]
        .behavior
        .replacement_names
        .push("ReplacementBarracks".into());
    let previous = game.spawn(4, 0, [300.0, 300.0], true);
    game.tick = 17;
    game.apply_replacement_upgrade(previous, 0);
    let next = game.presentation.replacement_events.last().unwrap().next;
    assert_eq!(game.entities[next].type_index, 3);
    assert_eq!(game.entities[next].owner, 0);
    assert!(game.entities[next].complete());
    // The old object's destructor has not run, and the new constructor excludes INERT.
    assert!(game.entities[previous].exists());
    assert_eq!(game.trigger_state.object_count_changed_at, 17);
}

#[test]
fn trigger_observation_capture_and_restart_preserve_native_count_notifications() {
    let mut game = game();
    let actor = game.spawn(5, 0, [300.0, 300.0], true);
    game.tick = 17;
    game.opponent_rules = Some(std::sync::Arc::new(super::super::tests::rules(Vec::new())));
    game.observe_guard_triggers(actor);
    assert_eq!(game.trigger_state.object_count_changed_at, 0);
    game.transfer_maintenance_owner(actor, 1);
    game.observe_guard_triggers(actor);
    assert_eq!(game.entities[actor].owner, 1);
    assert_eq!(game.trigger_state.object_count_changed_at, 0);
    game.spawn(5, 1, [320.0, 300.0], true);
    assert_eq!(game.trigger_state.object_count_changed_at, 17);
    game.reset(Faction::Gla, Faction::Gla).unwrap();
    assert_eq!(game.tick, 0);
    assert_eq!(game.trigger_state.object_count_changed_at, 0);
}
