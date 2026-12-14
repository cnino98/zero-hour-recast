//! Structural checks before a decoded graph can replace a running world.
use super::super::Skirmish;

pub(super) fn world(game: &Skirmish) -> Result<(), &'static str> {
    let players = game.players.len();
    if !(2..=super::super::MAX_PLAYER_COUNT).contains(&players)
        || game.logic_update
        || game.map_loading
    {
        return Err("Invalid saved player count or update boundary");
    }
    for length in [
        game.defeated.len(),
        game.occupied.len(),
        game.retaliation_enabled.len(),
        game.opponents.len(),
    ] {
        if length != players {
            return Err("Saved player arrays disagree");
        }
    }
    if game.player_colors.len() != game.slots.len()
        || game.start_positions.len() != game.slots.len() + 1
    {
        return Err("Saved lobby colors or starts disagree");
    }
    if game.outcome.is_some_and(|owner| owner >= players) {
        return Err("Invalid saved outcome player");
    }
    objects(game)?;
    if game.players.iter().any(|player| {
        player
            .supply_centers
            .iter()
            .chain(&player.supply_warehouses)
            .any(|&id| id >= game.entities.len())
    }) {
        return Err("Invalid saved supply registration object");
    }
    if game.projectile_indices.iter().any(|(&serial, &index)| {
        game.projectiles
            .get(index)
            .is_none_or(|projectile| projectile.id != serial)
    }) || game.hazard_indices.iter().any(|(&serial, &index)| {
        game.hazards
            .get(index)
            .is_none_or(|field| field.id != serial)
    }) {
        return Err("Invalid saved projectile or hazard index");
    }
    if game
        .map_objects
        .values()
        .any(|&id| id >= game.entities.len())
        || game
            .civilian_objects
            .iter()
            .any(|&id| id >= game.entities.len())
    {
        return Err("Invalid saved named or civilian object");
    }
    for grid in [&game.grid, &game.navigation]
        .into_iter()
        .chain(game.rubble_navigation.as_ref())
        .chain(game.cliff_navigation.as_ref())
    {
        grid.validate_persistence()?;
    }
    game.movement_terrain.validate_persistence()?;
    game.occupancy
        .validate_persistence(game.entities.len(), &game.grid)?;
    game.visibility
        .validate_persistence(players, game.entities.len())?;
    game.partition
        .validate_persistence(game.entities.len(), game.layout.world_objects.len())?;
    object_links(game)?;
    game.team_membership
        .validate_saved(players, game.entities.len())?;
    game.map_scripts.validate_saved(players)?;
    for (owner, opponent) in game.opponents.iter().enumerate() {
        if let Some(opponent) = opponent {
            opponent.validate_saved(game, owner)?;
        }
    }
    game.update_scheduler
        .validate_persistence(&game.update_objects)?;
    game.path_service
        .validate_persistence(game.entities.len())?;
    Ok(())
}

fn object_links(game: &Skirmish) -> Result<(), &'static str> {
    for actor in &game.entities {
        let active_wander = match actor.ai.command.main_state {
            super::super::ai_goals::MainState::Wander => Some(0),
            super::super::ai_goals::MainState::Panic => Some(1),
            _ => None,
        };
        for (index, wander) in actor.ai.command.wander.iter().enumerate() {
            wander.validate_saved(active_wander == Some(index))?;
        }
        if let Some(follow) = &actor.ai.follow_waypoint {
            follow.validate_saved(game.entities.len())?;
        }
        if let Some(chinook) = &actor.chinook {
            chinook.validate_saved_waypoints()?;
        }
        if let Some(aircraft) = &actor.aircraft {
            aircraft.validate_saved_waypoints()?;
        }
        actor.hacking.validate_saved_waypoints()?;
        if let Some(parking) = &actor.parking {
            parking.validate_persistence(game.entities.len())?;
        }
        if actor
            .containment
            .carrier
            .is_some_and(|id| id >= game.entities.len())
            || actor
                .containment
                .passengers
                .iter()
                .chain(&actor.containment.waiting)
                .any(|&id| id >= game.entities.len())
            || actor
                .experience_sink
                .is_some_and(|id| id >= game.entities.len())
            || actor.producer.is_some_and(|id| id >= game.entities.len())
        {
            return Err("Invalid saved contained, producer or experience object");
        }
    }
    Ok(())
}

fn objects(game: &Skirmish) -> Result<(), &'static str> {
    let players = game.players.len();
    for actor in &game.entities {
        if actor.type_index >= game.catalog.len()
            || actor.owner >= players
            || actor.update_owner >= game.update_objects.len()
            || !actor.position.into_iter().all(f32::is_finite)
            || !actor.health.is_finite()
            || !actor.max_health.is_finite()
            || actor.queue.iter().any(|item| match item.item {
                super::super::ProductionItem::Unit(index) => index >= game.catalog.len(),
                super::super::ProductionItem::Upgrade(index) => {
                    index >= game.catalog[actor.type_index].maintenance.research.len()
                }
            })
        {
            return Err("Invalid saved object identity, production or coordinates");
        }
    }
    for object in &game.update_objects {
        if object.entity >= game.entities.len() {
            return Err("Invalid saved update object");
        }
        let unit = &game.catalog[game.entities[object.entity].type_index];
        if object.constructed_behaviors > unit.behavior_modules.len() {
            return Err("Invalid saved behavior construction count");
        }
    }
    Ok(())
}
