// Installed-content command-path checks for the bounded base-faction playtest.

#[cfg(local_validation)]
use crate::content::world_data;
#[cfg(local_validation)]
use crate::playtest::MAP_NAME;
#[cfg(local_validation)]
use crate::skirmish_data;
#[cfg(local_validation)]
use crate::world::terrain::Terrain;
#[cfg(local_validation)]
use generals_assets::map::MapData;
#[cfg(local_validation)]
use generals_assets::virtual_assets::VirtualAssets;
#[cfg(local_validation)]
use generals_sim::skirmish::Faction;
#[cfg(local_validation)]
use generals_sim::skirmish::Kind;
#[cfg(local_validation)]
use generals_sim::skirmish::Order;
#[cfg(local_validation)]
use generals_sim::skirmish::Skirmish;
use std::error::Error;
#[cfg(local_validation)]
use std::path::Path;

#[cfg(local_validation)]
const TICKS_PER_MINUTE: u32 = 30 * 60;

#[cfg(local_validation)]
pub fn friendly_entity(game: &Skirmish, kind: Kind, owner: usize) -> Result<usize, Box<dyn Error>> {
    game.entities
        .iter()
        .position(|entity| {
            entity.owner == owner
                && entity.complete()
                && game.catalog[entity.type_index].kind == kind
        })
        .ok_or_else(|| "required completed friendly object is missing".into())
}

#[cfg(local_validation)]
pub fn construct(
    game: &mut Skirmish,
    builder: usize,
    kind: Kind,
    owner: usize,
) -> Result<usize, Box<dyn Error>> {
    let type_index = game
        .type_for(owner, kind)
        .ok_or("faction lacks building type")?;
    construct_type(game, builder, type_index, owner)
}

#[cfg(local_validation)]
pub fn construct_type(
    game: &mut Skirmish,
    builder: usize,
    type_index: usize,
    owner: usize,
) -> Result<usize, Box<dyn Error>> {
    // Native Dozer tasks stamped at frame zero are not selected by
    // getMostRecentCommand. Start this verification's player action after
    // the first ordinary logic update, without rewriting the task clock.
    if game.tick == 0 {
        game.step();
    }
    let position = construction_position(game, builder, type_index, owner)?;
    construct_type_at(game, builder, type_index, owner, position)
}

#[cfg(local_validation)]
pub fn construct_type_at(
    game: &mut Skirmish,
    builder: usize,
    type_index: usize,
    owner: usize,
    position: [f32; 2],
) -> Result<usize, Box<dyn Error>> {
    scout_construction_site(game, builder, type_index, position)?;
    let cash = game.players[owner].cash;
    let cost = game.catalog[type_index].cost;
    let building = game.build(builder, type_index, position).map_err(|error| {
        format!(
            "{error}; {} site {position:?}, builder {builder}: {}",
            game.catalog[type_index].name,
            generals_sim::skirmish::diagnostics::movement_details(game, builder)
        )
    })?;
    require(
        cash.checked_sub(cost) == Some(game.players[owner].cash),
        "construction did not deduct exactly the installed BuildCost",
    )?;
    require(
        !game.entities[building].complete(),
        "foundation completed instantly",
    )?;
    advance_until(
        game,
        10 * TICKS_PER_MINUTE,
        "construction completion",
        |game| game.entities[building].complete(),
    ).map_err(|error| {
        let foundation = &game.entities[building];
        let order = generals_sim::skirmish::diagnostics::movement_details(game, builder);
        format!(
            "{error}; {} foundation {building} owner {} at {position:?}, health {}, progress {}, radius {}; builder {builder} owner {} {order}",
            game.catalog[type_index].name,
            foundation.owner,
            foundation.health,
            foundation.build_progress,
            game.catalog[type_index].geometry.major,
            game.entities[builder].owner,
        )
    })?;
    println!(
        "  {} complete; cash {}",
        game.catalog[type_index].name, game.players[owner].cash
    );
    Ok(building)
}

/// Selects the same reachable paid-verification site without advancing simulation time.
/// # Errors
/// Rejects missing completed owners, supply sources or legal reachable construction sites.
#[cfg(local_validation)]
pub fn construction_position(
    game: &Skirmish,
    builder: usize,
    type_index: usize,
    owner: usize,
) -> Result<[f32; 2], Box<dyn Error>> {
    let kind = game.catalog[type_index].kind;
    let center = friendly_entity(game, Kind::CommandCenter, owner)?;
    let base = game.entities[center].position;
    let wanted = if kind == Kind::SupplyCenter {
        [
            game.supply_position(home_supply(game, owner)?)[0] + 80.0,
            game.supply_position(home_supply(game, owner)?)[1],
        ]
    } else {
        [base[0] - 160.0, base[1] + 120.0]
    };
    construction_site(game, builder, type_index, wanted)
        .ok_or_else(|| "no legal construction site near the base".into())
}

#[cfg(local_validation)]
pub fn scout_construction_site(
    game: &mut Skirmish,
    builder: usize,
    type_index: usize,
    position: [f32; 2],
) -> Result<(), Box<dyn Error>> {
    let angle = game.catalog[type_index].placement_angle;
    if game.can_build_facing(builder, type_index, position, angle) {
        return Ok(());
    }
    // Reveal the original site through a real movement order before paying.
    game.move_to(builder, position)?;
    advance_until(
        game,
        7200,
        "builder scouting the original construction site",
        |game| game.can_build_facing(builder, type_index, position, angle),
    )
}

#[cfg(local_validation)]
pub fn produce(
    game: &mut Skirmish,
    producer: usize,
    kind: Kind,
    owner: usize,
) -> Result<usize, Box<dyn Error>> {
    let type_index = producer_unit(game, producer, kind)?;
    produce_type(game, producer, type_index, owner)
}

#[cfg(local_validation)]
pub fn producer_unit(
    game: &Skirmish,
    producer: usize,
    kind: Kind,
) -> Result<usize, Box<dyn Error>> {
    let actor = game.entities.get(producer).ok_or("missing producer")?;
    let unit = &game.catalog[actor.type_index];
    unit.buildable_objects
        .iter()
        .find_map(|name| {
            let index = game
                .catalog
                .iter()
                .position(|candidate| candidate.kind == kind && &candidate.name == name)?;
            game.prerequisites_met(actor.owner, index).then_some(index)
        })
        .ok_or_else(|| {
            format!(
                "{} has no available production command for the requested unit kind",
                unit.name
            )
            .into()
        })
}

#[cfg(local_validation)]
pub fn produce_type(
    game: &mut Skirmish,
    producer: usize,
    type_index: usize,
    owner: usize,
) -> Result<usize, Box<dyn Error>> {
    let cash = game.players[owner].cash;
    let cost = game.catalog[type_index].cost;
    game.train(producer, type_index)?;
    require(
        cash.checked_sub(cost) == Some(game.players[owner].cash),
        "production did not deduct exactly the installed BuildCost",
    )?;
    let job = game.entities[producer]
        .queue
        .back()
        .ok_or("missing paid production queue entry")?
        .id;
    let mut previous_count = game.entities.len();
    let mut spawned = None;
    advance_until(game, 10 * TICKS_PER_MINUTE, "unit production", |game| {
        let completed = !game.entities[producer]
            .queue
            .iter()
            .any(|entry| entry.id == job);
        // Supply-center SpawnBehavior may create a free collector while this
        // paid queue is running. Observe the paid entry's actual completion
        // frame and producer, rather than accepting the next matching unit.
        if completed {
            spawned = game.entities[previous_count..]
                .iter()
                .position(|entity| {
                    entity.owner == owner
                        && entity.producer() == Some(producer)
                        && game.catalog[entity.type_index].equivalent_to(&game.catalog[type_index])
                        && entity.complete()
                })
                .map(|offset| previous_count + offset);
        }
        previous_count = game.entities.len();
        completed
    })?;
    let spawned = spawned.ok_or("paid production completed without its own new unit")?;
    let creation_position = game.entities[spawned].position;
    advance_until(
        game,
        TICKS_PER_MINUTE,
        "unit leaving its producer",
        |game| {
            game.entities[spawned].complete()
                && !matches!(game.entities[spawned].ai.order, Order::Exit(_))
        },
    )
    .map_err(|error| {
        production_exit_error(game, producer, spawned, creation_position, error.as_ref())
    })?;
    Ok(spawned)
}

#[cfg(local_validation)]
fn production_exit_error(
    game: &Skirmish,
    producer: usize,
    spawned: usize,
    created_at: [f32; 2],
    error: &dyn Error,
) -> Box<dyn Error> {
    let actor = &game.entities[spawned];
    let unit = &game.catalog[actor.type_index];
    let factory = &game.entities[producer];
    let goal = match actor.ai.order {
        Order::Exit(goal) => Some(goal),
        _ => None,
    };
    let nearby: Vec<_> = game
        .entities
        .iter()
        .enumerate()
        .filter(|(id, other)| {
            *id != spawned
                && other.alive()
                && squared_distance(other.position, actor.position) < 150.0 * 150.0
        })
        .map(|(id, other)| {
            format!(
                "{id}:{} owner={} at={:?} facing={} moving={} health={}",
                game.catalog[other.type_index].name,
                other.owner,
                other.position,
                other.facing,
                other.moving(),
                other.health
            )
        })
        .collect();
    let movement = generals_sim::skirmish::diagnostics::movement_details(game, spawned);
    format!("{error}; produced {spawned}:{} owner={} created={created_at:?} current={:?} exit_goal={goal:?} moving={} facing={} health={} complete={}; {movement}; producer {producer}:{} at={:?} facing={} rally={:?} native_path={:?}; nearby={nearby:?}", unit.name, actor.owner, actor.position, actor.moving(), actor.facing, actor.health, actor.complete(), game.catalog[factory.type_index].name, factory.position, factory.facing, factory.rally_point, game.producer_rally_path(producer)).into()
}

#[cfg(local_validation)]
pub fn advance_until(
    game: &mut Skirmish,
    limit: u32,
    event: &str,
    mut complete: impl FnMut(&mut Skirmish) -> bool,
) -> Result<(), Box<dyn Error>> {
    for _ in 0..limit {
        if complete(game) {
            return Ok(());
        }
        if game.ended_at.is_some() {
            return Err(format!("match ended before {event}").into());
        }
        game.step();
    }
    if complete(game) {
        return Ok(());
    }
    Err(format!("timed out waiting for {event} at tick {}", game.tick).into())
}

pub fn require(condition: bool, message: &str) -> Result<(), Box<dyn Error>> {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}

#[cfg(local_validation)]
fn construction_site(
    game: &Skirmish,
    builder: usize,
    type_index: usize,
    wanted: [f32; 2],
) -> Option<[f32; 2]> {
    let nearest = game.placement_near(type_index, wanted)?;
    if game.build_site_reachable(builder, nearest) {
        return Some(nearest);
    }
    // Footprint clearance alone can choose a destroyed building's rubble.
    // Use the ordinary placement preview's reachability before paying for a
    // different plot; keep the original terrain and destroyed objects intact.
    let extent = game
        .visibility_dimensions()
        .map(|cells| f32::from(cells) * game.visibility_cell_size());
    let axis = |limit| {
        std::iter::successors(Some(generals_sim::skirmish::CELL_SIZE * 0.5), |point| {
            Some(point + generals_sim::skirmish::CELL_SIZE)
        })
        .take_while(move |&point| point < limit)
    };
    let mut sites: Vec<_> = axis(extent[1])
        .flat_map(|y| axis(extent[0]).map(move |x| [x, y]))
        .collect();
    let distance = |point: [f32; 2]| (point[0] - wanted[0]).hypot(point[1] - wanted[1]);
    sites.sort_by(|&first, &second| distance(first).total_cmp(&distance(second)));
    sites
        .into_iter()
        .find(|&site| game.can_place(type_index, site) && game.build_site_reachable(builder, site))
}

#[cfg(local_validation)]
fn squared_distance(left: [f32; 2], right: [f32; 2]) -> f32 {
    let x = left[0] - right[0];
    let y = left[1] - right[1];
    x.mul_add(x, y * y)
}

#[cfg(local_validation)]
fn home_supply(game: &Skirmish, owner: usize) -> Result<usize, Box<dyn Error>> {
    let center = friendly_entity(game, Kind::CommandCenter, owner)?;
    let base = game.entities[center].position;
    game.supplies
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            let distance = |point: [f32; 2]| (point[0] - base[0]).hypot(point[1] - base[1]);
            distance(game.entities[a.object].position)
                .total_cmp(&distance(game.entities[b.object].position))
        })
        .map(|(index, _)| index)
        .ok_or_else(|| "scenario has no supplies".into())
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_verification.rs"
));
