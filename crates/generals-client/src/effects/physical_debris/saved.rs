//! `W3DDebrisDraw`'s independently running INITIAL/FLYING/FINAL animation.
use super::{Draw, animation::Playback};
use crate::{
    persistence::{decode_value, encode_value},
    playtest::Match,
    playtest_view::UnitVisual,
};
use bevy::{ecs::system::RunSystemOnce, prelude::*};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize, Deserialize)]
pub struct Saved(Vec<(usize, Option<[f32; 16]>, Playback)>);

pub fn capture(world: &mut World) -> Result<Saved, String> {
    let mut query = world.query::<(&UnitVisual, &Draw)>();
    let generation = world.resource::<Match>().generation;
    let entries: Vec<_> = query
        .iter(world)
        .filter(|(visual, _)| visual.generation == generation)
        .map(|(visual, draw)| {
            (
                visual.index,
                draw.0.map(|matrix| matrix.to_matrix().to_cols_array()),
                &draw.1,
            )
        })
        .collect();
    decode_value(&encode_value(&entries)?)
}
pub fn valid_matrix(matrix: [f32; 16]) -> bool {
    matrix.iter().all(|value| value.is_finite())
        && [matrix[3], matrix[7], matrix[11], matrix[15]].map(f32::to_bits)
            == [0, 0, 0, 1.0_f32.to_bits()]
}

pub fn validate(saved: &Saved, world: &World) -> Result<(), String> {
    let game = &world.resource::<Match>().simulation;
    let models = world.resource::<super::Models>();
    let mut ids = BTreeSet::new();
    for (id, matrix, playback) in &saved.0 {
        let Some(actor) = game.entities.get(*id) else {
            return Err("Saved physical drawable has no source object".into());
        };
        if !ids.insert(id)
            || (actor.physical_basis().is_none()
                && game.catalog[actor.type_index].structure_death.is_none())
            || !playback.valid_for(actor.debris_draw(), models)
            || matrix.is_some_and(|matrix| !valid_matrix(matrix))
        {
            return Err("Invalid saved debris animation or matrix".into());
        }
    }
    Ok(())
}
pub fn restore(saved: Saved, world: &mut World) -> Result<(), String> {
    // Recreate native debris model parts once, before replacing its private clock.
    world
        .run_system_once(super::update)
        .map_err(|error| error.to_string())?;
    let roots: BTreeMap<_, _> = world
        .query::<(Entity, &UnitVisual)>()
        .iter(world)
        .map(|(entity, visual)| (visual.index, entity))
        .collect();
    for (id, matrix, playback) in saved.0 {
        let Some(&entity) = roots.get(&id) else {
            if crate::playtest_view::drawable_present(&world.resource::<Match>().simulation, id) {
                return Err("Live saved debris has no restored drawable".into());
            }
            continue;
        };
        let matrix = matrix.map(|matrix| GlobalTransform::from(Mat4::from_cols_array(&matrix)));
        world.entity_mut(entity).insert(Draw(matrix, playback));
    }
    Ok(())
}
