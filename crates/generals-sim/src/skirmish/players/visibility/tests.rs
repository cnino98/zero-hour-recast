use super::*;

fn map(players: usize) -> Visibility {
    Visibility::new(
        VisibilityRules {
            enable_player_observer: false,
            cell_size: 40.0,
            unlook_persist_frames: 150,
            use_shroud: true,
        },
        [400.0, 400.0],
        players,
    )
}

#[test]
fn unseen_becomes_clear_then_remembered_only_after_strict_undo_deadline() {
    let mut map = map(2);
    assert!(matches!(map.cell(0, [200.0, 200.0]), Status::Shrouded));
    let look = map.look([5, 5], 40.0, vec![0]);
    assert!(matches!(map.cell(0, [200.0, 200.0]), Status::Clear));
    assert!(matches!(map.cell(1, [200.0, 200.0]), Status::Shrouded));
    map.unlook(look, 10);
    map.expire(160);
    assert!(matches!(map.cell(0, [200.0, 200.0]), Status::Clear));
    map.expire(161);
    assert!(matches!(map.cell(0, [200.0, 200.0]), Status::Fogged));
}

#[test]
fn overlapping_allied_lookers_do_not_remove_each_others_sight() {
    let mut map = map(3);
    let first = map.look([5, 5], 80.0, vec![0, 1]);
    let second = map.look([6, 5], 80.0, vec![0, 1]);
    map.unlook(first, 0);
    map.expire(151);
    assert!(matches!(map.cell(0, [200.0, 200.0]), Status::Clear));
    assert!(matches!(map.cell(1, [200.0, 200.0]), Status::Clear));
    assert!(matches!(map.cell(2, [200.0, 200.0]), Status::Shrouded));
    map.unlook(second, 151);
    map.expire(302);
    assert!(matches!(map.cell(1, [200.0, 200.0]), Status::Fogged));
}

#[test]
fn radar_cell_ordinals_track_edges_not_overlapping_looker_count_changes() {
    let mut map = map(2);
    let first = map.look([5, 5], 40.0, vec![0]);
    let first_sequence = map.change_sequence;
    let first_changes = map.cell_changes[0].clone();
    let second = map.look([5, 5], 40.0, vec![0]);
    assert_eq!(map.change_sequence, first_sequence);
    assert_eq!(map.cell_changes[0], first_changes);
    map.unlook(first, 0);
    map.expire(151);
    assert_eq!(map.change_sequence, first_sequence);
    map.unlook(second, 151);
    map.expire(302);
    assert!(map.change_sequence > first_sequence);
    let indices = circle::cells([5, 5], 1, map.dimensions);
    let ordinals: Vec<_> = indices
        .iter()
        .map(|&index| map.cell_changes[0][index])
        .collect();
    assert!(ordinals.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(map.cell_changes[1].iter().all(|&revision| revision == 0));
    map.reset(3);
    assert_eq!(map.change_sequence, 0);
    assert_eq!(map.cell_changes.len(), 3);
    assert!(
        map.cell_changes
            .iter()
            .flatten()
            .all(|&revision| revision == 0)
    );
}

#[test]
fn actual_health_damage_emits_warning_but_self_penalty_off_radar_and_no_warning_objects_do_not() {
    use crate::skirmish::{DamageType, DeathType};
    let mut game = crate::skirmish::tests::game();
    game.entities.clear();
    game.partition.clear();
    game.catalog[5].sight.radar_priority = RadarPriority::Unit;
    let target = game.spawn(5, 0, [100.0, 100.0], true);
    let enemy = game.spawn(5, 1, [200.0, 100.0], true);
    game.apply_body_damage(
        target,
        Some(enemy),
        1.0,
        DamageType::Unresistable,
        DeathType::Normal,
        false,
    );
    assert_eq!(game.presentation.radar_attack_events.len(), 1);
    assert_eq!(game.presentation.radar_attack_events[0].owner, 0);
    for (source, amount, kind) in [
        (Some(target), 1.0, DamageType::Unresistable),
        (Some(enemy), 1.0, DamageType::Penalty),
        (Some(enemy), 0.0, DamageType::Unresistable),
    ] {
        game.apply_body_damage(target, source, amount, kind, DeathType::Normal, false);
    }
    assert_eq!(game.presentation.radar_attack_events.len(), 1);
    game.catalog[5].kind_of.push("NO_ATTACK_WARNING".into());
    game.apply_body_damage(
        target,
        Some(enemy),
        1.0,
        DamageType::Unresistable,
        DeathType::Normal,
        false,
    );
    assert_eq!(game.presentation.radar_attack_events.len(), 1);
    game.catalog[5]
        .kind_of
        .retain(|kind| kind != "NO_ATTACK_WARNING");
    game.catalog[5].sight.radar_priority = RadarPriority::None;
    game.apply_body_damage(
        target,
        Some(enemy),
        1.0,
        DamageType::Unresistable,
        DeathType::Normal,
        false,
    );
    assert_eq!(game.presentation.radar_attack_events.len(), 1);
}

#[test]
fn immortal_health_floor_still_warns_for_positive_damage_with_zero_clipped_health_loss() {
    use crate::skirmish::{DamageType, DeathType};
    let mut game = crate::skirmish::tests::game();
    game.catalog[5].sight.radar_priority = RadarPriority::Unit;
    game.catalog[5].minimum_health = 1.0;
    let target = game.spawn(5, 0, [100.0, 100.0], true);
    let enemy = game.spawn(5, 1, [200.0, 100.0], true);
    game.entities[target].health = 1.0;
    game.apply_body_damage(
        target,
        Some(enemy),
        10.0,
        DamageType::Unresistable,
        DeathType::Normal,
        false,
    );
    assert_eq!(game.entities[target].health.to_bits(), 1.0_f32.to_bits());
    assert_eq!(game.presentation.radar_attack_events.len(), 1);
}

#[test]
fn bresenham_radius_one_preserves_native_three_cell_vertical_degeneracy() {
    let cells = circle::cells([2, 2], 1, [5, 5]);
    assert_eq!(cells, [17, 7, 12]);
    assert_eq!(circle::cells([0, 0], 1, [5, 5]), [5, 0]);
}

#[test]
fn negative_world_coordinates_floor_outside_and_reset_removes_memory() {
    let mut map = map(2);
    let _look = map.look([0, 0], 40.0, vec![0]);
    assert!(matches!(map.cell(0, [-0.01, 0.0]), Status::Shrouded));
    map.reset(5);
    assert_eq!(map.cells.len(), 5);
    assert!(matches!(map.cell(0, [0.0, 0.0]), Status::Shrouded));
}

#[test]
fn explored_map_hides_unseen_enemies_then_remembers_only_the_seen_building() {
    let mut game = crate::skirmish::tests::game();
    game.entities.clear();
    game.partition.clear();
    for unit in &mut game.catalog {
        unit.sight.clearing_range = 0.0;
        unit.sight.immobile = unit.kind.is_building();
    }
    game.catalog[5].sight.clearing_range = 80.0;
    game.configure_visibility(VisibilityRules {
        enable_player_observer: false,
        cell_size: 40.0,
        unlook_persist_frames: 150,
        use_shroud: false,
    })
    .unwrap();
    let observer = game.spawn(5, 0, [50.0, 50.0], true);
    let building = game.spawn(0, 1, [300.0, 300.0], true);
    let tank = game.spawn(6, 1, [300.0, 300.0], true);
    game.update_visibility();
    assert!(matches!(
        game.visibility_cell(0, [300.0, 300.0]),
        Status::Fogged
    ));
    assert!(matches!(
        game.visibility_status(0, building),
        Status::Shrouded
    ));
    game.entities[observer].position = [300.0, 300.0];
    game.observe_visibility(observer);
    game.update_visibility();
    assert!(game.visible_to(0, tank));
    game.entities[observer].position = [50.0, 50.0];
    game.observe_visibility(observer);
    game.tick = 151;
    game.update_visibility();
    assert!(matches!(game.visibility_status(0, tank), Status::Shrouded));
    assert!(matches!(
        game.visibility_status(0, building),
        Status::Fogged
    ));
    game.entities[building].health = 0.0;
    game.observe_visibility(building);
    game.update_visibility();
    assert!(matches!(
        game.visibility_status(0, building),
        Status::Fogged
    ));
    game.entities[observer].position = [300.0, 300.0];
    game.observe_visibility(observer);
    game.update_visibility();
    assert!(matches!(game.visibility_status(0, building), Status::Clear));
}

#[test]
fn masking_an_uncontained_unit_preserves_its_look_until_destroyed() {
    let mut game = crate::skirmish::tests::game();
    let point = [705.0, 505.0];
    game.catalog[5].sight.clearing_range = 80.0;
    game.configure_visibility(VisibilityRules {
        enable_player_observer: false,
        cell_size: 40.0,
        unlook_persist_frames: 0,
        use_shroud: true,
    })
    .unwrap();
    let scout = game.spawn(5, 0, point, true);
    game.entities[scout].maintenance.masked = true;
    game.observe_visibility(scout);
    game.tick += 1;
    game.update_visibility();
    assert!(matches!(game.visibility_cell(0, point), Status::Clear));
    game.destroy_maintenance_object(scout);
    game.process_update_destruction();
    game.tick += 1;
    game.update_visibility();
    assert!(matches!(game.visibility_cell(0, point), Status::Fogged));
}

#[test]
fn completion_reveals_to_enemies_even_when_own_clearing_radius_is_unchanged() {
    let mut game = crate::skirmish::tests::game();
    game.entities.clear();
    game.partition.clear();
    game.visibility.reset(game.players.len());
    game.catalog[0].sight.clearing_range = 25.0;
    game.catalog[0].sight.reveal_to_all_range = 100.0;
    let building = game.spawn(0, 0, [300.0, 300.0], false);
    assert!(matches!(
        game.visibility_cell(1, [300.0, 300.0]),
        Status::Shrouded
    ));
    game.entities[building].build_progress = 1.0;
    game.observe_visibility(building);
    assert!(matches!(
        game.visibility_cell(1, [300.0, 300.0]),
        Status::Clear
    ));
}

#[test]
fn radar_creation_upgrade_requires_completed_live_provider_and_respects_brownout() {
    let mut game = crate::skirmish::tests::game();
    game.entities.clear();
    game.partition.clear();
    game.visibility.reset(game.players.len());
    crate::skirmish::tests::radar_upgrade(
        &mut game.catalog[0],
        "Upgrade_AmericaRadar",
        true,
        false,
    );
    let provider = game.spawn(0, 0, [300.0, 300.0], false);
    assert!(!game.has_radar(0));
    game.entities[provider].build_progress = 1.0;
    game.native_build_complete(provider);
    assert!(game.has_radar(0));
    game.set_player_radar_disabled(0, true);
    assert!(!game.has_radar(0));
    // DisableProof bypasses player brownout; it does not bypass an object's disabled edge.
    crate::skirmish::tests::radar_upgrade(&mut game.catalog[1], "Upgrade_ProofRadar", true, true);
    let proof = game.spawn(1, 0, [400.0, 300.0], true);
    assert!(game.has_radar(0));
    game.destroy_maintenance_object(proof);
    assert!(!game.has_radar(0));
    game.set_player_radar_disabled(0, false);
    assert!(game.has_radar(0));
    game.destroy_maintenance_object(provider);
    assert!(!game.has_radar(0));
}

#[test]
fn local_defeat_reveals_permanently_and_forces_radar_without_a_provider() {
    let mut game = crate::skirmish::tests::game();
    game.tick = 10;
    let point = [750.0, 550.0];
    assert!(matches!(game.visibility_cell(0, point), Status::Shrouded));
    for actor in &mut game.entities {
        if actor.owner == 0 && game.catalog[actor.type_index].scoring.victory {
            actor.health = 0.0;
        }
    }
    game.update_victory();
    assert!(game.defeated[0]);
    assert!(game.has_radar(0));
    assert!(matches!(game.visibility_cell(0, point), Status::Clear));
    game.tick += 151;
    game.update_visibility();
    assert!(matches!(game.visibility_cell(0, point), Status::Clear));
    assert!(game.visibility.cells[0].iter().all(|count| *count < 0));
    game.reset(crate::skirmish::Faction::Gla, crate::skirmish::Faction::Gla)
        .unwrap();
    assert!(!game.has_radar(0));
    assert!(matches!(game.visibility_cell(0, point), Status::Shrouded));
}

#[test]
fn particle_beam_reveal_leaves_owner_fog_without_an_allied_looker() {
    let mut game = crate::skirmish::tests::game();
    game.visibility = map(game.players.len());
    let point = [200.0, 200.0];
    game.particle_uplink_reveal(0, point, 80.0);
    assert!(matches!(game.visibility.cell(0, point), Status::Fogged));
    assert!(matches!(game.visibility.cell(1, point), Status::Shrouded));
    assert!(game.visibility.pending.is_empty());
    let scout = game.visibility.look([5, 5], 40.0, vec![0]);
    game.particle_uplink_reveal(0, point, 80.0);
    assert!(matches!(game.visibility.cell(0, point), Status::Clear));
    game.visibility.unlook(scout, 0);
    game.visibility.expire(151);
    assert!(matches!(game.visibility.cell(0, point), Status::Fogged));
}

#[test]
fn separate_observer_view_reveals_without_mutating_any_combat_player() {
    let game = crate::skirmish::tests::game();
    let observer = game.observer_viewer();
    assert_eq!(observer, game.players.len());
    assert_ne!(observer, game.neutral_owner());
    assert!(!game.player_active(observer));
    assert!(game.has_radar(observer));
    let before = game.visibility.cells.clone();
    assert!(
        game.visibility_cells(observer)
            .all(|(_, status, _)| matches!(status, Status::Clear))
    );
    for (owner, cells) in before.iter().enumerate().take(game.players.len()) {
        assert!(!game.defeated[owner]);
        assert_eq!(*cells, game.visibility.cells[owner]);
    }
    for (id, actor) in game.entities.iter().enumerate() {
        assert!(matches!(
            game.visibility_status(observer, id),
            Status::Clear
        ));
        assert!(matches!(
            game.visibility_cell(observer, actor.position),
            Status::Clear
        ));
        assert!(game.logically_visible(observer, id));
    }
    assert_eq!(before, game.visibility.cells);
}

#[test]
fn separate_observer_event_visibility_preserves_each_followed_players_mask() {
    let game = crate::skirmish::tests::game();
    assert!(game.presentation_visible(0, game.observer_viewer()));
    assert!(game.presentation_visible(1, game.observer_viewer()));
    assert!(!game.presentation_visible(0, 0));
    assert!(!game.presentation_visible(0, 1));
    assert!(game.presentation_visible(1, 0));
    assert!(!game.presentation_visible(1, 1));
    assert!(!game.presentation_visible(2, 0));
    assert!(game.presentation_visible(2, 1));
}

#[test]
fn finalized_mobile_visibility_retires_once_without_losing_delayed_unlook() {
    let mut game = crate::skirmish::tests::game();
    for unit in &mut game.catalog {
        unit.sight.clearing_range = 0.0;
    }
    game.catalog[5].sight.clearing_range = 80.0;
    game.configure_visibility(VisibilityRules {
        enable_player_observer: true,
        cell_size: 40.0,
        unlook_persist_frames: 2,
        use_shroud: true,
    })
    .unwrap();
    let point = [705.0, 505.0];
    let object = game.spawn(5, 0, point, true);
    game.update_visibility();
    assert!(game.visibility.records[object].is_some());
    assert!(matches!(game.visibility_cell(0, point), Status::Clear));
    let random = game.random;
    let scores = |game: &Skirmish| {
        game.players
            .iter()
            .map(|player| {
                let score = &player.statistics;
                [
                    player.cash,
                    score.units_built,
                    score.units_lost,
                    score.units_destroyed,
                    score.buildings_built,
                    score.buildings_lost,
                    score.buildings_destroyed,
                    score.money_earned,
                    score.money_spent,
                ]
            })
            .collect::<Vec<_>>()
    };
    let statistics = scores(&game);
    game.destroy_maintenance_object(object);
    assert!(
        game.entities[object].exists(),
        "queueing destruction is not final deletion"
    );
    game.process_update_destruction();
    assert!(!game.entities[object].exists());
    assert!(game.visibility.records[object].is_none());
    let pending = game.visibility.pending.len();
    assert!(pending > 0);
    game.observe_visibility(object);
    assert_eq!(
        game.visibility.pending.len(),
        pending,
        "no duplicate unlook on retained ID"
    );
    assert!(game.visibility.records[object].is_none());
    game.tick = 2;
    game.update_visibility();
    assert!(matches!(game.visibility_cell(0, point), Status::Clear));
    game.tick = 3;
    game.update_visibility();
    assert!(matches!(game.visibility_cell(0, point), Status::Fogged));
    assert!(game.visibility.records[object].is_none());
    assert_eq!(game.random, random);
    assert_eq!(scores(&game), statistics);
}

#[test]
fn finalized_immobile_visibility_keeps_only_each_unrevealed_ghost_memory() {
    let mut game = crate::skirmish::tests::game();
    for unit in &mut game.catalog {
        unit.sight.clearing_range = 0.0;
    }
    game.catalog[5].sight.clearing_range = 100.0;
    game.catalog[0].sight.immobile = true;
    game.configure_visibility(VisibilityRules {
        enable_player_observer: true,
        cell_size: 40.0,
        unlook_persist_frames: 0,
        use_shroud: true,
    })
    .unwrap();
    let point = [705.0, 505.0];
    let building = game.spawn(0, 1, point, true);
    let scouts = [game.spawn(5, 0, point, true), game.spawn(5, 1, point, true)];
    game.update_visibility();
    for owner in 0..2 {
        assert!(matches!(
            game.visibility_status(owner, building),
            Status::Clear
        ));
    }
    for scout in scouts {
        game.entities[scout].position = [50.0, 50.0];
        game.observe_visibility(scout);
    }
    game.tick += 1;
    game.update_visibility();
    for owner in 0..2 {
        assert!(matches!(
            game.visibility_status(owner, building),
            Status::Fogged
        ));
    }
    // A retained corpse/rubble remains an actual object and retains ordinary visibility.
    game.entities[building].health = 0.0;
    game.observe_visibility(building);
    assert!(game.entities[building].exists());
    assert!(game.visibility.records[building].is_some());
    game.destroy_maintenance_object(building);
    game.process_update_destruction();
    assert!(!game.entities[building].exists());
    assert!(game.visibility.records[building].is_some());
    game.entities[scouts[0]].position = point;
    game.observe_visibility(scouts[0]);
    game.update_visibility();
    assert!(matches!(game.visibility_status(0, building), Status::Clear));
    assert!(matches!(
        game.visibility_status(1, building),
        Status::Fogged
    ));
    game.entities[scouts[0]].position = [50.0, 50.0];
    game.observe_visibility(scouts[0]);
    game.tick += 1;
    game.update_visibility();
    assert!(
        matches!(game.visibility_status(0, building), Status::Shrouded),
        "a revealed deleted building cannot gain a new snapshot on refog"
    );
    assert!(matches!(
        game.visibility_status(1, building),
        Status::Fogged
    ));
    game.entities[scouts[1]].position = point;
    game.observe_visibility(scouts[1]);
    game.update_visibility();
    assert!(game.visibility.records[building].is_none());
}
