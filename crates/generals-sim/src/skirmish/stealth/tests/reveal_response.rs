//! `StealthUpdate::setWakeupIfInRange` and `AIUpdate::wakeUpAndAttemptToTarget`.
use super::{fixture, rules, tests};
use crate::skirmish::{Faction, Kind, UnitAiUpdate};

#[test]
fn reveal_wakes_only_current_enemy_idle_ai_and_defers_the_random_offset() {
    let (mut game, revealed, idle) = fixture();
    game.catalog[6]
        .behavior
        .stealth
        .as_mut()
        .unwrap()
        .idle_enemies_on_reveal = true;
    let moving = game.spawn(6, 0, [430.0, 300.0], true);
    game.move_to(moving, [800.0, 300.0]).unwrap();
    assert!(!game.entities[moving].ai_idle());
    let friendly = game.spawn(6, 1, [440.0, 300.0], true);
    let distant = game.spawn(6, 0, [700.0, 300.0], true);
    let destroyed = game.spawn(6, 0, [450.0, 300.0], true);
    game.destroy_maintenance_object(destroyed);
    game.process_update_destruction();
    assert!(!game.entities[destroyed].exists());
    assert!(game.team_membership.team_of(destroyed).is_none());

    let mut no_ai = tests::fixture_type(Faction::Usa, Kind::Effect);
    no_ai.ai.update = UnitAiUpdate::Absent;
    no_ai.update_modules.clear();
    no_ai.behavior_modules.clear();
    let kind = game.catalog.len();
    game.catalog.push(no_ai);
    let no_ai = game.spawn(kind, 0, [460.0, 300.0], true);
    assert!(game.entities[no_ai].ai.registration.is_none());
    let unchanged = [moving, friendly, distant, destroyed, no_ai];
    for id in std::iter::once(idle).chain(unchanged) {
        game.entities[id].ai.mood.next_check = 1000;
        game.entities[id].ai.mood.offset_check = false;
    }
    game.tick = 10;
    let random = game.random;
    game.mark_detected(revealed, 0);
    assert_eq!(game.entities[idle].ai.mood.next_check, 10);
    assert!(game.entities[idle].ai.mood.offset_check);
    for id in unchanged {
        assert_eq!(game.entities[id].ai.mood.next_check, 1000, "object {id}");
        assert!(!game.entities[id].ai.mood.offset_check, "object {id}");
    }
    assert_eq!(
        game.random, random,
        "wake schedules, but does not draw, the mood offset"
    );
}

#[test]
fn reveal_uses_inclusive_three_dimensional_vision_distance() {
    let (mut game, revealed, boundary) = fixture();
    game.catalog[6]
        .behavior
        .stealth
        .as_mut()
        .unwrap()
        .idle_enemies_on_reveal = true;
    game.set_object_position(revealed, [500.0, 300.0, 0.0]);
    game.set_object_position(boundary, [590.0, 420.0, 0.0]);
    let elevated = game.spawn(6, 0, [500.0, 300.0], true);
    game.set_object_position(elevated, [500.0, 300.0, 151.0]);
    assert_eq!(
        game.object_position(elevated)[2].to_bits(),
        151.0_f32.to_bits()
    );
    for id in [boundary, elevated] {
        game.entities[id].ai.mood.next_check = 1000;
        game.entities[id].ai.mood.offset_check = false;
    }
    game.tick = 12;
    game.mark_detected(revealed, 0);
    assert_eq!(game.entities[boundary].ai.mood.next_check, 12);
    assert!(game.entities[boundary].ai.mood.offset_check);
    assert_eq!(game.entities[elevated].ai.mood.next_check, 1000);
    assert!(!game.entities[elevated].ai.mood.offset_check);
}

#[test]
fn reveal_uses_observing_players_directional_relationship() {
    use crate::skirmish::map_scripts::SideDefinition;
    let mut game = tests::game();
    let side = |name: &str, enemies: Vec<String>| SideDefinition {
        color: None,
        gatherers: [0; 3],
        name: name.into(),
        faction: "FactionCivilian".into(),
        human: false,
        template_money: 0,
        start_money: 0,
        allies: Vec::new(),
        enemies,
    };
    game.layout.map_sides = vec![
        side("Watcher", vec!["Revealed".into()]),
        side("Revealed", Vec::new()),
    ];
    game.reset_slots(game.slots.clone()).unwrap();
    let watcher_owner = game.placed_map_team("teamWatcher").0;
    let revealed_owner = game.placed_map_team("teamRevealed").0;
    assert!(game.enemies(watcher_owner, revealed_owner));
    assert!(!game.enemies(revealed_owner, watcher_owner));
    game.catalog[6].behavior.stealth = Some(super::Rules {
        idle_enemies_on_reveal: true,
        ..rules()
    });
    tests::register_update(&mut game.catalog[6], "StealthUpdate");
    let watcher = game.spawn(6, watcher_owner, [500.0, 300.0], true);
    let revealed = game.spawn(6, revealed_owner, [530.0, 300.0], true);
    for id in [watcher, revealed] {
        game.entities[id].ai.mood.next_check = 1000;
        game.entities[id].ai.mood.offset_check = false;
    }
    game.tick = 14;
    game.mark_detected(revealed, 0);
    assert_eq!(game.entities[watcher].ai.mood.next_check, 14);
    assert!(game.entities[watcher].ai.mood.offset_check);
    game.mark_detected(watcher, 0);
    assert_eq!(game.entities[revealed].ai.mood.next_check, 1000);
    assert!(!game.entities[revealed].ai.mood.offset_check);
}
