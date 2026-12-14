//! Command cursor and anchored construction state at a completed game frame.
use super::{
    CommandMode, Mouse,
    placement::{ForceAttack, Placement},
};
use crate::{
    persistence::{decode_value, encode_value},
    playtest::Match,
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Saved {
    pending: CommandMode,
    waypoint: bool,
    force_held: u8,
    force_active: bool,
    groups: [Vec<usize>; 10],
    world_position: Option<[f32; 3]>,
    guard_hint: Option<([f32; 2], u8)>,
    placement: Option<Building>,
}

#[derive(Serialize, Deserialize)]
struct Building {
    unit: usize,
    builder: usize,
    angle: f32,
    anchor: Option<[[i32; 2]; 2]>,
    position: Option<[f32; 2]>,
    legal: bool,
    power: Option<String>,
}

pub fn capture(world: &World) -> Result<Vec<u8>, String> {
    let mouse = world.resource::<Mouse>();
    let battle = world.resource::<Match>();
    encode_value(&Saved {
        pending: mouse.pending_command.clone(),
        waypoint: mouse.waypoint_mode,
        force_held: mouse.placement_modifiers.held,
        force_active: mouse.placement_modifiers.active,
        groups: mouse.groups.clone(),
        world_position: mouse.world_position.map(|point| point.to_array()),
        guard_hint: mouse
            .guard_hint
            .map(|(point, frames)| (point.to_array(), frames)),
        placement: battle.placing.as_ref().map(|placing| Building {
            unit: placing.type_index,
            builder: placing.builder,
            angle: placing.angle,
            anchor: placing
                .anchor
                .map(|points| points.map(|point| point.to_array())),
            position: placing.position.map(|point| point.to_array()),
            legal: placing.legal,
            power: placing.power.map(str::to_owned),
        }),
    })
}

fn checked(bytes: &[u8], world: &World) -> Result<Saved, String> {
    let saved: Saved = decode_value(bytes)?;
    let game = &world.resource::<Match>().simulation;
    if !super::commands::validate::mode(&saved.pending, game)
        || saved.force_held & !63 != 0
        || saved
            .groups
            .iter()
            .flatten()
            .any(|&id| id >= game.entities.len())
        || saved
            .world_position
            .is_some_and(|point| !point.into_iter().all(f32::is_finite))
        || saved
            .guard_hint
            .is_some_and(|(point, frames)| frames == 0 || !point.into_iter().all(f32::is_finite))
    {
        return Err("Saved command cursor or control group is invalid".into());
    }
    if let Some(building) = &saved.placement
        && (building.unit >= game.catalog.len()
            || building.builder >= game.entities.len()
            || !building.angle.is_finite()
            || building
                .position
                .is_some_and(|point| !point.into_iter().all(f32::is_finite))
            || building
                .power
                .as_ref()
                .is_some_and(|name| crate::control_bar::supported_power(name).is_none()))
    {
        return Err("Saved construction cursor is invalid".into());
    }
    Ok(saved)
}

pub fn validate(bytes: &[u8], world: &World) -> Result<(), String> {
    checked(bytes, world).map(|_| ())
}

pub fn restore(bytes: &[u8], world: &mut World) -> Result<(), String> {
    let saved = checked(bytes, world)?;
    let generation = world.resource::<Match>().generation;
    let mut mouse = world.resource_mut::<Mouse>();
    // Retire physical pointer drags and old callbacks, then bind the saved logical
    // cursor to the newly restored scene so reset_generation cannot erase it.
    mouse.reset_generation(generation);
    mouse.dragging = false;
    mouse.anchor = None;
    mouse.right = None;
    mouse.hovered = None;
    mouse.clicks.clear();
    mouse.pending_command = saved.pending;
    mouse.waypoint_mode = saved.waypoint;
    mouse.placement_modifiers = ForceAttack {
        held: saved.force_held,
        active: saved.force_active,
    };
    mouse.groups = saved.groups;
    mouse.world_position = saved.world_position.map(Vec3::from_array);
    mouse.guard_hint = saved
        .guard_hint
        .map(|(point, frames)| (Vec2::from_array(point), frames));
    world.resource_mut::<Match>().placing = saved.placement.map(|building| Placement {
        type_index: building.unit,
        builder: building.builder,
        angle: building.angle,
        anchor: building.anchor.map(|points| points.map(IVec2::from_array)),
        position: building.position.map(Vec2::from_array),
        legal: building.legal,
        power: building
            .power
            .as_deref()
            .and_then(crate::control_bar::supported_power),
    });
    Ok(())
}

#[cfg(all(test, local_validation))]
mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/input/saved.rs"
    ));
}
