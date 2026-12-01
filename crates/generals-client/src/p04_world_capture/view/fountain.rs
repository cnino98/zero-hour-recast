//! Original native Fountain remains remembered until an ordinary paid scout reveals it.
use super::{Sample, View, visible_parts};
use crate::{
    p04_world_capture::{Check, Phase, Scene},
    playtest::Match,
    playtest_view::Capture,
    skirmish_verification::{friendly_entity, produce},
    sorted_view::submission::ModelSubmission,
};
use bevy::prelude::*;
use generals_sim::skirmish::{Kind, visibility::Status};
use std::{error::Error, sync::Arc};

pub(in crate::p04_world_capture) struct Scout {
    id: usize,
    position: [f32; 3],
    actor: usize,
    clear_frame: Option<u64>,
    primary: Option<ModelSubmission>,
}
impl Scout {
    pub(in crate::p04_world_capture) const fn focus(&self) -> [f32; 3] {
        self.position
    }
}

pub(in crate::p04_world_capture) fn prepare(
    scene: &Scene,
    battle: &mut Match,
) -> Result<Scout, Box<dyn Error>> {
    let position = scene
        .0
        .iter()
        .find(|record| record.name == "Fountain1")
        .ok_or("Tournament City Fountain1 missing")?
        .position;
    let game = &mut battle.simulation;
    let actor = game
        .entities
        .iter()
        .enumerate()
        .find_map(|(id, actor)| {
            (game.catalog[actor.type_index].name == "Fountain1"
                && actor.position.map(f32::to_bits) == [position[0], position[1]].map(f32::to_bits))
            .then_some(id)
        })
        .ok_or("Fountain lacks its actual ActiveBody catalog actor")?;
    let position = game.object_position(actor);
    let center = friendly_entity(game, Kind::CommandCenter, 0)?;
    let id = produce(game, center, Kind::Builder, 0)?;
    if !matches!(game.visibility_status(0, actor), Status::Fogged) {
        return Err(
            "original Fountain must begin neutral and fogged before ordinary scouting".into(),
        );
    }
    Ok(Scout {
        id,
        position,
        actor,
        clear_frame: None,
        primary: None,
    })
}

pub(in crate::p04_world_capture) fn progress(
    check: &mut Check,
    battle: &mut Match,
    time: &mut Time<Virtual>,
    capture: &Capture,
) -> Result<bool, Box<dyn Error>> {
    if !matches!(
        check.phase,
        Phase::FountainFog | Phase::FountainWait | Phase::FountainReveal | Phase::FountainClear
    ) {
        return Ok(false);
    }
    let scout = check
        .fountain
        .as_mut()
        .ok_or("Fountain phase has no ordinary scout")?;
    match check.phase {
        Phase::FountainFog => time.pause(),
        Phase::FountainWait if capture.ready_for_scenario() => {
            battle
                .simulation
                .move_to(scout.id, [scout.position[0] + 100.0, scout.position[1]])?;
            time.unpause();
            check.phase = Phase::FountainReveal;
        }
        Phase::FountainReveal => {
            if !battle.simulation.entities[scout.id].alive() {
                return Err("ordinary Fountain scout died before revealing it".into());
            }
            if matches!(
                battle.simulation.visibility_status(0, scout.actor),
                Status::Clear
            ) {
                let frame = *scout.clear_frame.get_or_insert(battle.simulation.tick);
                if battle.simulation.tick >= frame + 30 {
                    time.pause();
                    check.phase = Phase::FountainClear;
                }
            }
        }
        _ => {}
    }
    Ok(true)
}

pub(super) fn inspect(check: &mut Check, view: &mut View) -> Result<(), Box<dyn Error>> {
    let scout = check
        .fountain
        .as_mut()
        .ok_or("missing Fountain capture state")?;
    let fogged = matches!(check.phase, Phase::FountainFog);
    let Some(viewport) = view.framing.uncovered_viewport() else {
        return Ok(());
    };
    let expected = Vec3::new(scout.position[0], scout.position[2], -scout.position[1]) * 0.1;
    let mut live_hidden = false;
    let mut primary = None;
    let mut ghosts = 0;
    for (children, transform, visual, _, ghost, inherited) in &view.roots {
        if transform.translation().distance_squared(expected) >= 0.0001 {
            continue;
        }
        let original = visual.is_some_and(|visual| {
            visual.index == scout.actor && visual.generation == view.battle.generation
        });
        if original {
            live_hidden = !inherited.get();
        }
        if ghost.is_some() {
            ghosts += 1;
        }
        if (fogged && ghost.is_none()) || (!fogged && !original) {
            continue;
        }
        let mut sample = Sample {
            poses: Vec::new(),
            detail: Vec::new(),
        };
        if !visible_parts(children, view, viewport, &mut sample)? {
            return Ok(());
        }
        if let Some(source) = submitted_primary(children, view, scout, fogged)? {
            primary = Some(source);
        }
    }
    if primary.is_none() {
        return Ok(());
    }
    if fogged {
        if !live_hidden || ghosts != 1 {
            return Err(
                "fogged Fountain did not exclusively submit its local native snapshot".into(),
            );
        }
        scout.primary = primary;
        view.capture.intermediate("p04-fountain-fog.png");
        check.phase = Phase::FountainWait;
        println!(
            "P04 native Fountain fog: original triangle snapshot, primary mapper zero, live drawable hidden"
        );
    } else {
        if live_hidden || ghosts != 0 {
            return Err(
                "ordinary Fountain reveal did not retire its snapshot and restore live drawing"
                    .into(),
            );
        }
        check.phase = Phase::Approach;
        view.time.unpause();
        println!(
            "P04 native Fountain revealed by paid scout: live original primary mapper resumed"
        );
    }
    Ok(())
}

fn submitted_primary(
    children: &Children,
    view: &View,
    scout: &Scout,
    fogged: bool,
) -> Result<Option<ModelSubmission>, Box<dyn Error>> {
    for child in children {
        let Ok((mesh, _, inherited, submitted, handle)) = view.parts.get(*child) else {
            continue;
        };
        if !inherited.get() || !submitted.get() {
            continue;
        }
        let material = view
            .materials
            .get(&handle.0)
            .ok_or("missing original Fountain material")?;
        let Some(mapper) = material.mapper else {
            continue;
        };
        let geometry = view
            .meshes
            .get(&mesh.0)
            .ok_or("missing original Fountain geometry")?;
        if !has_triangle(geometry) {
            continue;
        }
        let source = view
            .source_parts
            .get(*child)
            .map_err(|_| "original Fountain part lacks source submission")?;
        if fogged && mapper.freeze_primary {
            if material.parameters.uv_transform != Vec4::new(1.0, 1.0, 0.0, 0.0) {
                return Err("remembered unsorted Fountain primary mapper was not disabled".into());
            }
            return Ok(Some(source.clone()));
        } else if !fogged
            && scout
                .primary
                .as_ref()
                .is_some_and(|remembered| same_part(remembered, source))
            && !mapper.freeze_primary
            && Vec2::new(
                material.parameters.uv_transform.z,
                material.parameters.uv_transform.w,
            ) != Vec2::ZERO
        {
            return Ok(Some(source.clone()));
        }
    }
    Ok(None)
}

// Private deformed snapshot geometry has a different asset handle. Its original
// WW3D registration and material-pass identity survive snapshot_parts unchanged.
fn same_part(remembered: &ModelSubmission, live: &ModelSubmission) -> bool {
    Arc::ptr_eq(&remembered.mesh, &live.mesh)
        && remembered.mesh_order == live.mesh_order
        && remembered.subobject_order == live.subobject_order
        && remembered.pass == live.pass
        && remembered.polygon_order == live.polygon_order
        && remembered.shader == live.shader
        && remembered.vertex_material == live.vertex_material
}

fn has_triangle(mesh: &Mesh) -> bool {
    if mesh.primitive_topology() != bevy::mesh::PrimitiveTopology::TriangleList {
        return false;
    }
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(vertices)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return false;
    };
    if vertices
        .iter()
        .any(|point| !Vec3::from_array(*point).is_finite())
    {
        return false;
    }
    let Some(indices) = mesh.indices() else {
        // model_render::part_mesh expands original W3D indexed faces per pass.
        return vertices.len().is_multiple_of(3)
            && vertices
                .chunks_exact(3)
                .any(|points| triangle_area(points[0], points[1], points[2]) > 0.0);
    };
    if !indices.len().is_multiple_of(3) {
        return false;
    }
    let mut visible = false;
    let mut indices = indices.iter();
    while let (Some(a), Some(b), Some(c)) = (indices.next(), indices.next(), indices.next()) {
        let (Some(a), Some(b), Some(c)) = (vertices.get(a), vertices.get(b), vertices.get(c))
        else {
            return false;
        };
        visible |= triangle_area(*a, *b, *c) > 0.0;
    }
    visible
}

fn triangle_area(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> f32 {
    let [a, b, c] = [a, b, c].map(Vec3::from_array);
    (b - a).cross(c - a).length_squared()
}

#[cfg(test)]
mod tests;
