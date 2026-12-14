//! Independent eager producer retained for query-result parity checks.
use super::*;

pub(super) fn eager(game: &Skirmish, id: usize, layer: u8) -> RouteUnits<'static> {
    let actor = &game.entities[id];
    let infantry = matches!(
        game.catalog[actor.type_index].group_kind,
        GroupKind::Infantry
    );
    let mut result = cell_info_context(game, layer);
    result.downhill_only = actor
        .active_locomotor(&game.catalog[actor.type_index])
        .ground
        .as_ref()
        .is_some_and(|rules| rules.downhill_only);
    if game.catalog[actor.type_index]
        .kind_of
        .iter()
        .any(|kind| kind == "DOZER")
    {
        result.dozer_obstacles = game
            .navigation_obstacles
            .obstacle_owners()
            .filter_map(|(node, owner)| {
                let friendly = match owner.id {
                    crate::skirmish::movement::obstacles::OwnerId::Actor(other) => {
                        game.object_relationship(id, other) != 0
                    }
                    crate::skirmish::movement::obstacles::OwnerId::Static(_)
                    | crate::skirmish::movement::obstacles::OwnerId::Neutral(_) => {
                        !game.enemies(actor.owner, owner.player)
                    }
                    crate::skirmish::movement::obstacles::OwnerId::Fence(_) => false,
                };
                (node.layer == layer && friendly).then_some(node.cell)
            })
            .collect();
    }
    result.can_path_through_units = actor.ai.blocking.path_through_units;
    for (&node, &other) in &game.occupancy.positions {
        if node.layer != layer {
            continue;
        }
        let cell = node.cell;
        if other == id || Some(other) == actor.ai.ignored_producer || !game.entities[other].alive()
        {
            continue;
        }
        let unit = &game.entities[other];
        let ally = game.allied(actor.owner, unit.owner);
        let transient = game.occupancy.goals.get(&node) != Some(&other);
        if transient && ally {
            result.moving_allies.insert(cell);
        }
        // INFANTRY_MOVES_THROUGH_INFANTRY is enabled in AIPathfind.h.
        if infantry
            && matches!(
                game.catalog[unit.type_index].group_kind,
                GroupKind::Infantry
            )
        {
            continue;
        }
        if transient && ally {
            result.transient_allies.insert(cell);
        } else if transient && !game.can_crush(id, other) {
            result.transient_enemies.insert(cell);
        } else if ally {
            result.fixed_allies.insert(cell);
        } else if !transient && !game.can_crush(id, other) {
            result.fixed_enemies.insert(cell);
        }
    }
    result
}

fn cell_info_context(game: &Skirmish, layer: u8) -> RouteUnits<'static> {
    let mut result = game.path_info_on(layer);
    result.width_blockers = game
        .occupancy
        .positions
        .iter()
        .filter_map(|(&node, &owner)| {
            (node.layer == layer
                && game.occupancy.goals.get(&node) == Some(&owner)
                && game.entities[owner].alive()
                && game.catalog[game.entities[owner].type_index]
                    .crush
                    .crushable_level
                    > 0)
            .then_some(node.cell)
        })
        .collect();
    result.goal_flags = game
        .occupancy
        .goals
        .iter()
        .filter_map(|(&cell, &owner)| {
            (cell.layer == layer && game.occupancy.positions.get(&cell) != Some(&owner))
                .then_some(cell.cell)
        })
        .collect();
    result.idle_positions = game
        .occupancy
        .positions
        .iter()
        .filter_map(|(&cell, &owner)| {
            (cell.layer == layer && matches!(game.entities[owner].ai.order, Order::Idle))
                .then_some(cell.cell)
        })
        .collect();
    result
}
