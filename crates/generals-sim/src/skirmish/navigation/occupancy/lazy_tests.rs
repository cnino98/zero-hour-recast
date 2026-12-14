use super::{eager_tests::eager, info_context_tests};
use crate::grid::{Cell, LayerCell, LayerQuery, RouteUnits, SearchResult};
use crate::skirmish::{Kind, Skirmish};
use std::collections::BTreeMap;
use std::sync::Arc;

fn contexts(game: &Skirmish, actor: usize) -> BTreeMap<u8, RouteUnits<'static>> {
    std::iter::once(1)
        .chain(game.movement_terrain.path_layers())
        .map(|layer| (layer, eager(game, actor, layer)))
        .collect()
}

fn change_claims(game: &mut Skirmish, actors: [usize; 3], round: usize) {
    match round {
        0 => {}
        1 => {
            game.move_to(actors[1], [365.0, 275.0]).unwrap();
            game.entities[actors[2]].ai.ignored_producer = Some(actors[0]);
        }
        2 => {
            game.slots[0].team = Some(1);
            game.slots[1].team = Some(1);
            let tank = game.entities[actors[2]].type_index;
            game.catalog[tank].crush.crusher_level = 0;
            game.entities[actors[2]].ai.ignored_producer = None;
        }
        3 => {
            game.destroy_maintenance_object(actors[1]);
            game.process_update_destruction();
        }
        _ => unreachable!("bounded mutation fixture"),
    }
    game.refresh_occupancy();
}

#[test]
fn lazy_actor_cells_match_eager_claims_across_policy_and_lifetime_changes() {
    let (mut game, actors) = info_context_tests::fixture();
    let layer = game.movement_terrain.path_layers().next().unwrap();
    let tank = game.entities[actors[2]].type_index;
    let bridge_actor = game.spawn(tank, 1, [195.0, 105.0], true);
    game.entities[bridge_actor].layer = layer;
    game.refresh_occupancy();
    for round in 0..4 {
        change_claims(&mut game, actors, round);
        for actor in actors.into_iter().chain([bridge_actor]) {
            if !game.entities[actor].alive() {
                continue;
            }
            for layer in [1, layer] {
                let expected = eager(&game, actor, layer);
                let actual = game.route_units_on(actor, layer);
                assert_eq!(expected.downhill_only, actual.downhill_only);
                assert_eq!(
                    expected.can_path_through_units,
                    actual.can_path_through_units
                );
                assert!(expected.dozer_obstacles == actual.dozer_obstacles);
                for x in 0..50 {
                    for y in 0..40 {
                        let cell = Cell { x, y };
                        assert_eq!(
                            expected.cell_flags(cell),
                            actual.cell_flags(cell),
                            "round={round} actor={actor} layer={layer} cell=({x},{y})"
                        );
                    }
                }
            }
        }
    }
}

fn commit_pair(game: &mut Skirmish, expected: SearchResult, actual: SearchResult) {
    info_context_tests::same_search(&expected, &actual);
    let before = Arc::clone(&game.occupancy.infos);
    let expected = game.finish_path_search(expected);
    let committed = Arc::clone(&game.occupancy.infos);
    game.occupancy.infos = before;
    let actual = game.finish_path_search(actual);
    info_context_tests::same_search(&expected, &actual);
    info_context_tests::same_retained(&committed, &game.occupancy.infos);
}

#[test]
fn lazy_searches_match_eager_routes_flags_and_committed_info_after_mutations() {
    let (mut game, actors) = info_context_tests::fixture();
    let bridge = game.movement_terrain.path_layers().next().unwrap();
    for round in 0..4 {
        change_claims(&mut game, actors, round);
        for actor in actors {
            if !game.entities[actor].alive() {
                continue;
            }
            for (layer, start, goal) in [
                (1, Cell { x: 18, y: 25 }, Cell { x: 45, y: 25 }),
                (bridge, Cell { x: 15, y: 10 }, Cell { x: 25, y: 10 }),
            ] {
                let expected = contexts(&game, actor);
                let (actual, unavailable) = game.layer_route_context(actor);
                let query = LayerQuery {
                    start: LayerCell { cell: start, layer },
                    goal: LayerCell { cell: goal, layer },
                    radius: 0,
                    centered: true,
                    closest_cost: None,
                };
                let before =
                    game.navigation
                        .path_for_layers_counted(&query, &expected, &unavailable);
                let after = game
                    .navigation
                    .path_for_layers_counted(&query, &actual, &unavailable);
                info_context_tests::same_search(
                    &game
                        .navigation
                        .group_path_counted(query.start, query.goal, &expected),
                    &game
                        .navigation
                        .group_path_counted(query.start, query.goal, &actual),
                );
                if layer == 1 {
                    info_context_tests::same_search(
                        &game
                            .navigation
                            .path_for_counted(1, start, goal, 0, true, &expected[&1]),
                        &game
                            .navigation
                            .path_for_counted(1, start, goal, 0, true, &actual[&1]),
                    );
                    compare_attack(&game, &expected[&1], &actual[&1], &unavailable[&1]);
                }
                drop(actual);
                commit_pair(&mut game, before, after);
            }
        }
    }
}

fn compare_attack(
    game: &Skirmish,
    expected: &RouteUnits<'_>,
    actual: &RouteUnits<'_>,
    unavailable: &std::collections::BTreeSet<Cell>,
) {
    let attack = crate::grid::Attack {
        from: [185.0, 255.0, 0.0],
        target: [455.0, 255.0],
        range_targets: None,
        radius: 0,
        centered: true,
        weapon_range: [0.0, 50.0],
        geometry_radius: 0.0,
        distance: 270.0,
        vehicle: true,
        unavailable,
    };
    info_context_tests::same_search(
        &game
            .navigation
            .attack_search_counted(&attack, expected, |_| true),
        &game
            .navigation
            .attack_search_counted(&attack, actual, |_| true),
    );
}

#[test]
fn group_width_queries_reborrow_after_cleanup_without_changing_constructed_path() {
    let (mut game, actors) = info_context_tests::fixture();
    let infantry = game.type_for(0, Kind::Infantry).unwrap();
    game.spawn(infantry, 0, [255.0, 405.0], true);
    game.refresh_occupancy();
    let start = LayerCell {
        cell: Cell { x: 18, y: 40 },
        layer: 1,
    };
    let goal = LayerCell {
        cell: Cell { x: 45, y: 40 },
        layer: 1,
    };
    // The fixture command center occupies (18,30); use the open southern lane.
    assert!(!game.navigation.layer_blocked(start));
    assert!(!game.navigation.layer_blocked(goal));
    let expected = contexts(&game, actors[2]);
    assert!(expected[&1].width_blockers.contains(&Cell { x: 25, y: 40 }));
    let (actual, _) = game.layer_route_context(actors[2]);
    let before = game.navigation.group_path_counted(start, goal, &expected);
    let after = game.navigation.group_path_counted(start, goal, &actual);
    info_context_tests::same_search(&before, &after);
    let route = before
        .route
        .as_ref()
        .expect("open group route around fixed infantry");
    let position = |node: LayerCell| {
        [
            f32::from(node.cell.x) * 10.0,
            f32::from(node.cell.y) * 10.0,
            0.0,
        ]
    };
    let source = game.navigation.construct_group_path(
        &route.raw,
        &route.raw_flags,
        position(start),
        &expected
            .iter()
            .map(|(&layer, units)| (layer, units))
            .collect(),
        position,
    );
    drop(actual);
    let info_before = Arc::clone(&game.occupancy.infos);
    game.finish_path_search(before);
    let committed = Arc::clone(&game.occupancy.infos);
    game.occupancy.infos = info_before;
    let result = game.finish_path_search(after);
    info_context_tests::same_retained(&committed, &game.occupancy.infos);
    let route = result.route.unwrap();
    let actual: BTreeMap<_, _> = expected
        .keys()
        .map(|&layer| {
            (
                layer,
                RouteUnits {
                    actor: Some(crate::grid::occupancy::ActorOccupancy::new(
                        &game, actors[2], layer,
                    )),
                    ..RouteUnits::new()
                },
            )
        })
        .collect();
    let rebuilt = game.navigation.construct_group_path(
        &route.raw,
        &route.raw_flags,
        position(start),
        &actual
            .iter()
            .map(|(&layer, units)| (layer, units))
            .collect(),
        position,
    );
    assert!(source.optimized == rebuilt.optimized);
    assert_eq!(source.nodes.len(), rebuilt.nodes.len());
    assert_eq!(source.blocked_by_ally, rebuilt.blocked_by_ally);
    for (expected, actual) in source.nodes.iter().zip(&rebuilt.nodes) {
        assert_eq!(expected.cell, actual.cell);
        assert_eq!(
            expected.position.map(f32::to_bits),
            actual.position.map(f32::to_bits)
        );
        assert_eq!(
            (
                expected.layer,
                expected.previous_layer,
                expected.can_optimize
            ),
            (actual.layer, actual.previous_layer, actual.can_optimize)
        );
    }
}

#[test]
fn repeated_cell_queries_cache_empty_and_occupied_values_but_next_query_sees_spawn() {
    use crate::grid::occupancy::{FIXED_ENEMY, IDLE_POSITION, WIDTH_BLOCKER};
    let (mut game, actors) = info_context_tests::fixture();
    let cell = Cell { x: 60, y: 45 };
    {
        let query = game.route_units_on(actors[0], 1);
        let boundary = Cell {
            x: game.grid.width() - 1,
            y: game.grid.height() - 1,
        };
        assert_eq!(query.cell_flags(boundary), 0);
        assert_eq!(
            query.cell_flags(Cell {
                x: u16::MAX,
                y: u16::MAX
            }),
            0
        );
        for _ in 0..3 {
            assert_eq!(query.cell_flags(cell), 0);
        }
    }
    let tank = game.type_for(1, Kind::Tank).unwrap();
    game.spawn(tank, 1, [605.0, 455.0], true);
    game.refresh_occupancy();
    let expected = eager(&game, actors[0], 1);
    // The fixture tank has crushable level 255: source width screening treats
    // any positive level as a blocker, independently of the mover's crush power.
    assert!(expected.width_blockers.contains(&cell));
    let query = game.route_units_on(actors[0], 1);
    for _ in 0..3 {
        assert_eq!(
            query.cell_flags(cell),
            FIXED_ENEMY | IDLE_POSITION | WIDTH_BLOCKER
        );
        assert_eq!(query.cell_flags(cell), expected.cell_flags(cell));
    }
}
