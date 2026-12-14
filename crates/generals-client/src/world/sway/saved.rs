//! The seven native sway fields plus constructor-time module admission.
use super::{State, Sway};
use crate::playtest::Match;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Serialize, Deserialize)]
pub struct Saved(Vec<(usize, Vec<State>)>);

pub fn capture(world: &World) -> Saved {
    let battle = world.resource::<Match>();
    let generation = battle.generation;
    let mut sway = Sway {
        generation: Some(generation),
        states: world
            .get_resource::<Sway>()
            .filter(|sway| sway.generation == Some(generation))
            .map_or_else(Default::default, |sway| sway.states.clone()),
    };
    // A frame-boundary save can precede the first client update of newly
    // constructed drawables. Their zero-state admission consumes no RNG.
    sway.admit(
        &battle.simulation,
        generation,
        world
            .get_resource::<crate::settings::graphics_settings::GameLod>()
            .is_none_or(|detail| detail.tree_sway),
    );
    Saved(sway.states.into_iter().collect())
}

pub fn validate(saved: &Saved, world: &World) -> Result<(), String> {
    let game = &world.resource::<Match>().simulation;
    let mut ids = BTreeSet::new();
    for (id, states) in &saved.0 {
        let actor = game
            .entities
            .get(*id)
            .ok_or("Saved sway object is missing")?;
        let unit = &game.catalog[actor.type_index];
        let suppressed = states.is_empty() && unit.kind_of.iter().any(|flag| flag == "SHRUBBERY");
        if !ids.insert(*id)
            || unit.sway_updates == 0
            || (!suppressed && states.len() != unit.sway_updates)
            || states.iter().any(|state| {
                ![
                    state.delta,
                    state.value,
                    state.angle,
                    state.limit,
                    state.lean,
                ]
                .iter()
                .all(|value| value.is_finite())
            })
        {
            return Err("Invalid saved sway module state".into());
        }
    }
    if game.entities.iter().enumerate().any(|(id, actor)| {
        actor.exists()
            && actor.has_drawable()
            && game.catalog[actor.type_index].sway_updates != 0
            && !ids.contains(&id)
    }) {
        return Err("Saved sway object state is missing".into());
    }
    Ok(())
}

pub fn restore(saved: Option<Saved>, world: &mut World) {
    // Legacy draw payload v1 did not store sway. It remains readable and starts
    // its omitted modules afresh, rather than retaining another match's cache.
    // Native SwayClientUpdate::loadPostProcess re-rolls updateSway; the portable
    // snapshot retains complete client RNG and uses its exact continuation.
    world.insert_resource(Sway {
        generation: Some(world.resource::<Match>().generation),
        states: saved.map_or_else(Default::default, |saved| saved.0.into_iter().collect()),
    });
}
