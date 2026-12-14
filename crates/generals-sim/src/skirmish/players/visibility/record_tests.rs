//! Independent original full-slot producer and lifecycle parity checks.
use super::{Skirmish, Status, VisibilityRules};
use crate::collision_geometry::{Body, coverage};
use crate::skirmish::{Faction, MAX_PLAYER_COUNT};
use std::collections::BTreeSet;

fn update_full_slots(game: &mut Skirmish) {
    game.visibility.expire(game.tick);
    // PartitionData::getShroudedStatus uses the viewing Player's relationship
    // to the object's team, including separate authored civilian Players.
    let mut neutral_relationships = [[false; MAX_PLAYER_COUNT]; MAX_PLAYER_COUNT];
    for (viewer, relations) in neutral_relationships
        .iter_mut()
        .enumerate()
        .take(game.players.len())
    {
        for (owner, neutral) in relations.iter_mut().enumerate().take(game.players.len()) {
            *neutral = !game.allied(viewer, owner) && !game.enemies(viewer, owner);
        }
    }
    for (id, actor) in game.entities.iter().enumerate() {
        let Some(record) = game.visibility.records.get_mut(id).and_then(Option::as_mut) else {
            continue;
        };
        let orphan = !actor.exists();
        let unit = &game.catalog[actor.type_index];
        let body = Body {
            geometry: &unit.geometry,
            position: [actor.position[0], actor.position[1], 0.0],
            angle: actor.facing,
        };
        let cells = coverage(
            &body,
            unit.geometry.is_small,
            game.visibility.rules.cell_size,
            game.visibility.dimensions,
        );
        for (owner, relations) in neutral_relationships
            .iter()
            .enumerate()
            .take(game.players.len())
        {
            if orphan && !record.seen[owner] {
                record.statuses[owner] = Status::Shrouded;
                continue;
            }
            let values = cells.iter().map(|[x, y]| {
                game.visibility.cells[owner]
                    [usize::from(*y) * usize::from(game.visibility.dimensions[0]) + usize::from(*x)]
            });
            let shrouded = values.clone().filter(|&value| value == 1).count();
            let fogged = values.filter(|&value| value == 0).count();
            record.statuses[owner] = if cells.is_empty() || shrouded == cells.len() {
                record.seen[owner] = false;
                Status::Shrouded
            } else if shrouded + fogged == cells.len() {
                if orphan
                    || (unit.sight.immobile
                        && (relations[actor.owner] || record.seen[owner])
                        && !unit.sight.mine)
                {
                    Status::Fogged
                } else {
                    Status::Shrouded
                }
            } else {
                record.seen[owner] = !orphan;
                if shrouded + fogged == 0 {
                    Status::Clear
                } else {
                    Status::Partial
                }
            };
        }
        if orphan && !record.seen.iter().any(|&seen| seen) {
            game.visibility.records[id] = None;
        }
    }
}

fn code(status: &Status) -> u8 {
    match status {
        Status::Clear => 0,
        Status::Partial => 1,
        Status::Fogged => 2,
        Status::Shrouded => 3,
    }
}

fn same(actual: &Skirmish, old: &Skirmish) {
    let left = &actual.visibility;
    let right = &old.visibility;
    let expected_ids: BTreeSet<_> = left
        .records
        .iter()
        .enumerate()
        .filter_map(|(id, record)| record.is_some().then_some(id))
        .collect();
    assert_eq!(left.record_ids, expected_ids);
    assert_eq!(left.cells, right.cells);
    assert_eq!(left.cell_changes, right.cell_changes);
    assert_eq!(left.change_sequence, right.change_sequence);
    assert_eq!(left.records.len(), right.records.len());
    for (id, (left, right)) in left.records.iter().zip(&right.records).enumerate() {
        match (left, right) {
            (None, None) => {}
            (Some(left), Some(right)) => {
                assert_eq!(left.seen, right.seen, "record {id}");
                assert_eq!(
                    left.statuses.iter().map(code).collect::<Vec<_>>(),
                    right.statuses.iter().map(code).collect::<Vec<_>>(),
                    "record {id}"
                );
                assert_eq!(
                    (left.center, left.owner, left.spy_mask),
                    (right.center, right.owner, right.spy_mask)
                );
                assert_eq!(
                    (left.range.to_bits(), left.reveal_range.to_bits()),
                    (right.range.to_bits(), right.reveal_range.to_bits())
                );
            }
            _ => panic!("record {id} retention differs"),
        }
    }
    let pending = |visibility: &super::Visibility| {
        visibility
            .pending
            .iter()
            .map(|pending| {
                (
                    pending.deadline,
                    pending.look.center,
                    pending.look.radius,
                    pending.look.owners.clone(),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(pending(left), pending(right));
    assert_eq!(actual.random, old.random);
    assert_eq!(
        actual
            .presentation
            .weapon_fx
            .iter()
            .map(std::mem::discriminant)
            .collect::<Vec<_>>(),
        old.presentation
            .weapon_fx
            .iter()
            .map(std::mem::discriminant)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        actual
            .presentation
            .object_fx_events
            .iter()
            .map(|event| (event.frame, event.object, event.effect.as_str()))
            .collect::<Vec<_>>(),
        old.presentation
            .object_fx_events
            .iter()
            .map(|event| (event.frame, event.object, event.effect.as_str()))
            .collect::<Vec<_>>()
    );
}

fn fixture() -> (Skirmish, [usize; 3]) {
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
    let a = game.spawn(5, 0, point, true);
    let b = game.spawn(5, 1, point, true);
    (game, [building, a, b])
}

fn change(game: &mut Skirmish, [building, a, b]: [usize; 3], phase: usize) {
    let move_scout = |game: &mut Skirmish, id: usize, point: [f32; 2]| {
        game.entities[id].position = point;
        game.observe_visibility(id);
    };
    match phase {
        0 => {}
        1 => {
            move_scout(game, a, [50.0; 2]);
            move_scout(game, b, [50.0; 2]);
            game.tick += 1;
        }
        2 => {
            game.entities[building].health = 0.0;
            game.observe_visibility(building);
        }
        3 => {
            game.destroy_maintenance_object(building);
            game.process_update_destruction();
        }
        4 => move_scout(game, a, [705.0, 505.0]),
        5 => {
            move_scout(game, a, [50.0; 2]);
            game.tick += 1;
        }
        6 => move_scout(game, b, [705.0, 505.0]),
        7 => {
            game.slots[0].team = Some(1);
            game.slots[1].team = Some(1);
            game.transfer_maintenance_owner(a, 1);
        }
        8 => {
            game.spawn(5, 0, [705.0, 505.0], true);
        }
        9 => {
            game.configure_visibility(VisibilityRules {
                enable_player_observer: false,
                cell_size: 40.0,
                unlook_persist_frames: 2,
                use_shroud: true,
            })
            .unwrap();
        }
        10 => {
            game.reset(Faction::Gla, Faction::Gla).unwrap();
        }
        _ => unreachable!("bounded lifecycle fixture"),
    }
}

#[test]
fn ordered_records_match_full_slots_through_corpse_orphan_reveal_owner_and_reset() {
    let (mut actual, ids) = fixture();
    let (mut old, old_ids) = fixture();
    assert_eq!(ids, old_ids);
    for phase in 0..=10 {
        change(&mut actual, ids, phase);
        change(&mut old, old_ids, phase);
        actual.update_visibility();
        update_full_slots(&mut old);
        same(&actual, &old);
        let building = ids[0];
        match phase {
            1 => assert!(matches!(
                actual.visibility_status(0, building),
                Status::Fogged
            )),
            2 => assert!(actual.entities[building].exists() && !actual.entities[building].alive()),
            3 => {
                assert!(!actual.entities[building].exists());
                assert!(actual.visibility.record_ids.contains(&building));
            }
            4 => {
                assert!(matches!(
                    actual.visibility_status(0, building),
                    Status::Clear
                ));
                assert!(matches!(
                    actual.visibility_status(1, building),
                    Status::Fogged
                ));
            }
            5 => assert!(matches!(
                actual.visibility_status(0, building),
                Status::Shrouded
            )),
            6 => assert!(!actual.visibility.record_ids.contains(&building)),
            _ => {}
        }
        if phase <= 6 {
            assert!(matches!(
                actual.visibility_status(actual.observer_viewer(), building),
                Status::Clear
            ));
        }
    }
}

#[test]
fn fused_coverage_counts_match_old_two_pass_counts_for_all_status_classes() {
    let (mut actual, _) = fixture();
    let (mut old, _) = fixture();
    let values = [1, 0, 2, -2];
    for phase in 0..8 {
        for game in [&mut actual, &mut old] {
            for (owner, cells) in game.visibility.cells.iter_mut().enumerate() {
                for (index, cell) in cells.iter_mut().enumerate() {
                    *cell = values[if phase < 4 {
                        phase
                    } else {
                        (index + owner + phase) % 4
                    }];
                }
            }
        }
        actual.update_visibility();
        update_full_slots(&mut old);
        same(&actual, &old);
    }
}
