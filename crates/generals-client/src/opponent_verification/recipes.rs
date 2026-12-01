//! Original AI recipe acceptance during ordinary paid allied skirmish play.
use super::{Kind, Order, Skirmish, activity, income, performance};
use crate::skirmish_verification::{construction_position, friendly_entity, require};
use std::error::Error;

pub(super) fn run(game: &mut Skirmish) -> Result<(), Box<dyn Error>> {
    let builder = friendly_entity(game, Kind::Builder, 0)?;
    let strategy_type = game
        .catalog
        .iter()
        .position(|unit| unit.name == "AmericaStrategyCenter")
        .ok_or("Original America Strategy Center is missing")?;
    let site = construction_position(game, builder, strategy_type, 0)?;
    let angle = game.catalog[strategy_type].placement_angle;
    if !game.can_build_facing(builder, strategy_type, site, angle) {
        game.move_to(builder, site)?;
    }
    let allied_base = friendly_entity(game, Kind::CommandCenter, 1)?;
    let guard_position = game.entities[allied_base].position;
    let mut guarded = Vec::new();
    let mut strategy = None;
    let mut strategy_complete = false;
    let mut observed = income::Income::new();
    let mut occupied = Vec::new();
    let mut bunker = None;
    let mut palace = None;
    let mut lowest_china_cash = None;
    while game.tick < 90_000 && game.ended_at.is_none() {
        if strategy.is_none() {
            strategy = start_strategy(game, builder, strategy_type, site)?;
        } else if game.tick.is_multiple_of(30) {
            performance::queue_ready(game)?;
        }
        if guarded.is_empty() || game.tick.is_multiple_of(120) {
            guard_army(game, guard_position, &mut guarded)?;
        }
        game.step();
        activity::require_supported(game)?;
        observed.observe(game)?;
        income::observe_garrisons(game, &mut occupied);
        if matches!(game.tick, 12_000 | 15_000 | 18_000) {
            println!("Original recipe live snapshot at {}", game.tick);
            observed.report(game);
            income::report_recipes(game);
        }
        if bunker.is_none() {
            bunker = occupied_recipe(game, "ChinaBunker", "ChinaInfantryTankHunter");
        }
        if palace.is_none() {
            palace = occupied_recipe(game, "GLAPalace", "GLAInfantryTunnelDefender");
        }
        if game.entities.iter().any(|actor| {
            actor.owner == 1
                && actor.complete()
                && game.catalog[actor.type_index].name == "ChinaGattlingCannon"
        }) {
            let cash = game.players[1].cash;
            lowest_china_cash =
                Some(lowest_china_cash.map_or(cash, |lowest: u32| lowest.min(cash)));
        }
        // Completion is historical evidence of the ordinary paid tech build.
        // The original AI recipes do not require this enemy provider to survive.
        strategy_complete |= strategy.is_some_and(|id| game.entities[id].complete());
        if let (Some(bunker), Some(palace)) = (bunker, palace)
            && observed.received_inside
            && strategy_complete
        {
            paid_recipe_statistics(game, bunker, palace)?;
            observed.report(game);
            println!(
                "Original AI recipes passed at {}: five own Tank Hunters in China Bunker {bunker}, five own Tunnel Defenders in GLA Palace {palace}, positive own Internet Center Hacker income; minimum China cash after Gattling {lowest_china_cash:?}",
                game.tick
            );
            return Ok(());
        }
        if game.tick.is_multiple_of(3000) {
            println!(
                "Original recipe progress {}: paid Strategy Center {strategy:?} complete {strategy_complete}, full Bunker {bunker:?}, full Palace {palace:?}, contained Hacker income {}, minimum China cash after Gattling {lowest_china_cash:?}",
                game.tick, observed.received_inside
            );
        }
    }
    observed.report(game);
    income::report_recipes(game);
    Err(format!(
        "Original AI recipes incomplete at {} / outcome {:?}: Strategy Center {strategy:?}, full Bunker {bunker:?}, full Palace {palace:?}, contained Hacker income {}, minimum China cash after Gattling {lowest_china_cash:?}",
        game.tick, game.outcome, observed.received_inside
    )
    .into())
}

fn start_strategy(
    game: &mut Skirmish,
    builder: usize,
    kind: usize,
    site: [f32; 2],
) -> Result<Option<usize>, Box<dyn Error>> {
    require(
        game.entities[builder].alive(),
        "human Strategy Center builder died",
    )?;
    let cost = game.build_cost(0, kind);
    let cash = game.players[0].cash;
    if cash < cost
        || !game.can_build_facing(builder, kind, site, game.catalog[kind].placement_angle)
    {
        return Ok(None);
    }
    let building = game.build(builder, kind, site)?;
    require(
        cash.checked_sub(cost) == Some(game.players[0].cash),
        "original Strategy Center did not charge its actual construction cost",
    )?;
    println!(
        "Recipe scene paid ${cost} for ordinary America Strategy Center {building} at {}",
        game.tick
    );
    Ok(Some(building))
}

fn guard_army(
    game: &mut Skirmish,
    position: [f32; 2],
    guarded: &mut Vec<usize>,
) -> Result<(), Box<dyn Error>> {
    let army = game
        .entities
        .iter()
        .enumerate()
        .filter(|(id, actor)| {
            let unit = &game.catalog[actor.type_index];
            actor.owner == 0
                && actor.complete()
                && actor.selectable(unit)
                && !actor.masked()
                && !actor.unselectable()
                && !actor.drawable_effectively_hidden()
                && !actor.unmanned()
                && !actor.disabled_held()
                && actor.contained_by().is_none()
                && unit.speed > 0.0
                && !unit.kind_of.iter().any(|kind| kind == "PROJECTILE")
                && matches!(unit.kind, Kind::Infantry | Kind::Tank)
                && !guarded.contains(id)
                && !matches!(actor.ai.order, Order::Exit(_))
        })
        .map(|(id, _)| id)
        .collect::<Vec<_>>();
    for id in army {
        game.guard(id, position).map_err(|error| {
            format!(
                "Recipe human Guard failed at frame {} for {id} {} toward {position:?}: {error}; {}",
                game.tick,
                game.catalog[game.entities[id].type_index].name,
                generals_sim::skirmish::diagnostics::movement_details(game, id)
            )
        })?;
        guarded.push(id);
    }
    Ok(())
}

fn occupied_recipe(game: &Skirmish, host_name: &str, passenger_name: &str) -> Option<usize> {
    game.entities.iter().enumerate().find_map(|(host, actor)| {
        (actor.owner != 0
            && actor.owner != game.neutral_owner()
            && actor.complete()
            && game.catalog[actor.type_index].name == host_name
            && game
                .passengers(host)
                .iter()
                .filter(|&&id| {
                    let passenger = &game.entities[id];
                    passenger.owner == actor.owner
                        && passenger.alive()
                        && passenger.contained_by() == Some(host)
                        && game.catalog[passenger.type_index].name == passenger_name
                })
                .count()
                == 5)
            .then_some(host)
    })
}

fn paid_recipe_statistics(
    game: &Skirmish,
    bunker: usize,
    palace: usize,
) -> Result<(), Box<dyn Error>> {
    for owner in [1, game.entities[bunker].owner, game.entities[palace].owner] {
        let stats = &game.players[owner].statistics;
        require(
            stats.money_earned > 0
                && stats.money_spent > 0
                && stats.units_built >= 5
                && stats.buildings_built >= 3,
            "original recipe owner did not complete paid economy and production",
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[ignore = "requires original game installation"]
    #[test]
    fn installed_original_ai_bunker_palace_and_contained_hacker_recipes() {
        let root = generals_assets::game_root().unwrap();
        let mut game = super::super::load_game(&root, crate::playtest::FOUR_PLAYER_MAP).unwrap();
        super::super::allied::run(&mut game).unwrap();
        super::run(&mut game).unwrap();
    }
}
