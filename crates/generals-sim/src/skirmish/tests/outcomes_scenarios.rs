//! Victory, elimination and scorekeeper scenarios.
use super::*;

#[test]
fn scorekeeper_excludes_foundations_and_friendly_kill_credit() {
    let mut game = game();
    let tank = game.type_for(0, Kind::Tank).unwrap();
    let own = game.spawn(tank, 0, [300.0, 300.0], true);
    game.score_kill(1, own);
    assert_eq!(game.players[0].statistics.units_lost, 1);
    assert_eq!(game.players[0].statistics.units_destroyed, 0);
    game.score_kill(1, 2);
    assert_eq!(game.players[0].statistics.buildings_destroyed, 1);
    assert_eq!(game.players[1].statistics.buildings_lost, 1);
    game.entities[2].build_progress = 0.5;
    game.score_kill(1, 2);
    assert_eq!(game.players[0].statistics.buildings_destroyed, 1);
    assert_eq!(game.players[0].statistics.calculate_score(), 300);
}

#[test]
fn unfinished_victory_building_keeps_player_alive_but_noncounting_structure_does_not() {
    let mut game = game();
    let barracks = game.type_for(0, Kind::Barracks).unwrap();
    let foundation = game.spawn(barracks, 0, [300.0, 300.0], false);
    game.entities[0].health = 0.0;
    game.step();
    assert!(game.ended_at.is_none());
    game.catalog[barracks].scoring.victory = false;
    game.step();
    assert_eq!(game.outcome, Some(1));
    assert!(!game.entities[foundation].alive());
    assert!(!game.entities[1].alive());
    assert_eq!(game.players[0].cash, 0);
    assert_eq!(game.players[0].statistics.units_lost, 0);
    assert_eq!(game.players[1].statistics.units_destroyed, 0);
}

#[test]
fn unoccupied_skirmish_slot_has_no_objects_or_end_scripts_and_can_restart() {
    let mut game = game();
    game.reset_sandbox(Faction::Gla).unwrap();
    assert_eq!(game.occupied, [true, false, false]);
    assert!(
        game.entities
            .iter()
            .enumerate()
            .all(|(id, actor)| actor.owner == 0
                || (actor.owner == game.neutral_owner()
                    && game.supplies.iter().any(|dock| dock.object == id)))
    );
    game.step();
    assert!(game.ended_at.is_none());
    let local_center = game
        .entities
        .iter_mut()
        .find(|actor| {
            actor.owner == 0 && game.catalog[actor.type_index].kind == Kind::CommandCenter
        })
        .unwrap();
    local_center.health = 0.0;
    game.step();
    assert!(game.ended_at.is_none());
    game.reset(Faction::Gla, Faction::Gla).unwrap();
    assert_eq!(game.occupied, [true, true, false]);
    assert!(game.entities.iter().any(|entity| entity.owner == 1));
    let enemy_center = game
        .entities
        .iter()
        .position(|actor| {
            actor.owner == 1 && game.catalog[actor.type_index].kind == Kind::CommandCenter
        })
        .unwrap();
    game.entities[enemy_center].health = 0.0;
    game.step();
    assert_eq!(game.outcome, Some(0));
}

#[test]
fn simultaneous_elimination_ends_once_and_reset_clears_results() {
    let mut game = game();
    game.entities[0].health = 0.0;
    game.entities[2].health = 0.0;
    game.step();
    assert_eq!(game.defeated, [true, true, false]);
    assert!(game.outcome.is_none());
    assert_eq!(game.ended_at, Some(1));
    game.start_end_game_timer();
    game.step();
    assert_eq!(game.tick, 2);
    for _ in 0..120 {
        game.step();
    }
    assert_eq!(game.tick, 121);
    assert!(game.move_to(1, [300.0, 300.0]).is_err());
    game.reset(Faction::Gla, Faction::Gla).unwrap();
    assert!(game.ended_at.is_none());
    assert!(game.end_game_at.is_none());
    assert_eq!(game.defeated, [false, false, false]);
}

#[test]
fn global_outcome_waits_for_scripted_input_disable_and_end_timer() {
    let mut game = game();
    game.entities[2].health = 0.0;
    game.step();
    assert_eq!(game.outcome, Some(0));
    assert!(game.move_to(1, [300.0, 300.0]).is_ok());
    for _ in 0..180 {
        game.step();
    }
    assert_eq!(game.tick, 181);
    assert!(game.end_game_at.is_none());
    game.start_end_game_timer();
    assert!(game.move_to(1, [400.0, 400.0]).is_err());
    for _ in 0..121 {
        game.step();
    }
    assert_eq!(game.tick, 301);
    assert_eq!(game.outcome, Some(0));
}

#[test]
fn projectile_arrival_kills_producer_before_it_can_finish_a_queue() {
    let mut game = game();
    let builder = game.type_for(0, Kind::Builder).unwrap();
    let tank = game.type_for(1, Kind::Tank).unwrap();
    game.entities[0].health = 30.0; // A damaged structure is a realistic match state.
    game.train(0, builder).unwrap();
    let base = game.entities[0].position;
    // The fixture tank's source placement angle is zero (+X). Start west of
    // the target so this projectile-arrival test does not first require a turn.
    let attacker = game.spawn(tank, 1, [base[0] - 100.0, base[1]], true);
    game.attack(attacker, 0).unwrap();
    game.step();
    assert!(
        game.entities[0].alive(),
        "A fired shell must travel before applying damage"
    );
    game.step(); // Aim enters Fire before its next update launches the shell.
    assert_eq!(game.projectiles.len(), 1);
    for _ in 0..300 {
        game.step();
    }
    assert!(!game.entities[0].alive());
    assert!(game.entities[0].queue.is_empty());
    assert_eq!(
        game.entities
            .iter()
            .filter(|entity| entity.owner == 0)
            .count(),
        2
    );
    assert_eq!(game.outcome, Some(1));
    assert!(game.train(0, builder).is_err());
    game.reset(Faction::Gla, Faction::Gla).unwrap();
    assert_eq!(game.tick, 0);
    assert!(game.outcome.is_none());
    assert_eq!(game.players[0].cash, 10_000);
}
