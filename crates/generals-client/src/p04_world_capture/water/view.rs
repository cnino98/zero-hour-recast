use super::{Check, Phase};
use crate::{
    capture_framing,
    playtest::Match,
    playtest_view::{Capture, WorldCamera},
    water_view::WaterVisual,
};
use bevy::{
    camera::visibility::RenderLayers, ecs::system::SystemParam, mesh::VertexAttributeValues,
    prelude::*,
};
use std::error::Error;

pub(super) struct Sample {
    surface: Vec<[u32; 3]>,
    shore: Vec<[u32; 5]>,
    visible_water: usize,
    visible_shore: usize,
}
#[derive(SystemParam)]
pub(super) struct View<'w, 's> {
    battle: Res<'w, Match>,
    framing: capture_framing::AircraftFrame<'w, 's>,
    camera: Single<'w, 's, (&'static Camera, &'static GlobalTransform), With<WorldCamera>>,
    water: Query<
        'w,
        's,
        (
            &'static Mesh3d,
            &'static GlobalTransform,
            &'static InheritedVisibility,
            &'static ViewVisibility,
            &'static RenderLayers,
        ),
        With<WaterVisual>,
    >,
    meshes: Res<'w, Assets<Mesh>>,
    capture: ResMut<'w, Capture>,
    exit: MessageWriter<'w, AppExit>,
}

pub(super) fn inspect(mut check: ResMut<Check>, mut view: View) {
    if !matches!(check.phase, Phase::Before | Phase::High | Phase::Low) {
        return;
    }
    if !view.capture.ready_for_scenario() {
        return;
    }
    if let Err(error) = inspect_frame(&mut check, &mut view) {
        error!("P04 rendered water proof: {error}");
        view.exit.write(AppExit::error());
        check.phase = Phase::Done;
    }
}

fn inspect_frame(check: &mut Check, view: &mut View) -> Result<(), Box<dyn Error>> {
    if !inspect_actor_framing(check, view)? {
        return Ok(());
    }
    let Some(sample) = sample(view)? else {
        return Ok(());
    };
    if sample.surface.is_empty() {
        return Ok(());
    }
    let level = if matches!(check.phase, Phase::High) {
        55.0
    } else {
        7.0
    };
    // Native feathering can only lower drawTrapezoidWater by at most one
    // source unit; scrolling UVs alone must not pass the height proof.
    let heights = ((level - 1.0) * 0.1)..=(level * 0.1);
    if sample
        .surface
        .iter()
        .any(|vertex| !heights.contains(&f32::from_bits(vertex[1])))
    {
        return Err(
            "rendered source water vertices do not match the authored height endpoint".into(),
        );
    }
    match check.phase {
        Phase::Before => {
            if !sample.shore.is_empty() {
                return Err(
                    "initial water below all original terrain unexpectedly has shore tiles".into(),
                );
            }
            check.sample = Some(sample);
            view.capture.intermediate("p04-water-before.png");
            check.phase = Phase::ResumeRise;
        }
        Phase::High => {
            let before = check
                .sample
                .as_ref()
                .ok_or("water proof has no initial rendered vertices")?;
            if sample.surface == before.surface || sample.shore == before.shore {
                return Err(
                    "source water rise did not change actual surface/shore vertices".into(),
                );
            }
            if sample.visible_water < 3 || sample.visible_shore == 0 {
                return Ok(());
            }
            println!(
                "P04 water rendered frame={} surface_vertices={} shore_vertices={} visible_water={} visible_shore={} victim_health={}",
                view.battle.simulation.tick,
                sample.surface.len(),
                sample.shore.len(),
                sample.visible_water,
                sample.visible_shore,
                view.battle.simulation.entities[check.victim].health
            );
            view.capture.intermediate("p04-water-raised.png");
            check.phase = Phase::ResumeFall;
        }
        Phase::Low => {
            if !sample.shore.is_empty() {
                return Err("lowered water retained obsolete shoreline geometry".into());
            }
            println!(
                "P04 water lowered frame={} surface_vertices={} victim_health={}",
                view.battle.simulation.tick,
                sample.surface.len(),
                view.battle.simulation.entities[check.victim].health
            );
            view.capture.finish_scenario();
            check.phase = Phase::Done;
        }
        _ => {}
    }
    Ok(())
}

fn inspect_actor_framing(check: &Check, view: &View) -> Result<bool, Box<dyn Error>> {
    for id in [check.mover, check.victim] {
        if !view.battle.simulation.entities[id].exists() {
            return Err("authored water actor was destroyed".into());
        }
        if !view.battle.simulation.visible_to(0, id) {
            return Ok(false);
        }
        if !view.framing.visible(&view.battle, id)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn sample(view: &View) -> Result<Option<Sample>, Box<dyn Error>> {
    let Some(viewport) = view.framing.uncovered_viewport() else {
        return Ok(None);
    };
    let mut sample = Sample {
        surface: Vec::new(),
        shore: Vec::new(),
        visible_water: 0,
        visible_shore: 0,
    };
    for (handle, transform, inherited, visible, layers) in &view.water {
        let mesh = view
            .meshes
            .get(&handle.0)
            .ok_or("water pass lost its actual mesh")?;
        let Some(VertexAttributeValues::Float32x3(vertices)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return Err("water pass lacks actual position vertices".into());
        };
        let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            return Err("water pass lacks source shoreline coordinates".into());
        };
        let surface = layers.intersects(&RenderLayers::layer(6));
        // Layer5 also owns the fixed full-screen stencil quad, not shoreline geometry.
        if !surface
            && vertices
                .iter()
                .all(|point| point.iter().all(|value| value.abs() <= 1.0))
        {
            continue;
        }
        for (vertex, uv) in vertices.iter().zip(uv) {
            let point = transform.transform_point(Vec3::from_array(*vertex));
            let bits = point.to_array().map(f32::to_bits);
            if surface {
                sample.surface.push(bits);
            } else {
                sample
                    .shore
                    .push([bits[0], bits[1], bits[2], uv[0].to_bits(), uv[1].to_bits()]);
            }
            if !inherited.get() || !visible.get() {
                continue;
            }
            let Ok(pixel) = view.camera.0.world_to_viewport(view.camera.1, point) else {
                continue;
            };
            if !viewport.contains(pixel) {
                continue;
            }
            let world = [point.x * 10.0, -point.z * 10.0];
            if !matches!(
                view.battle.simulation.visibility_cell(0, world),
                generals_sim::skirmish::visibility::Status::Clear
            ) {
                continue;
            }
            if surface {
                if point.y * 10.0 > view.battle.simulation.ground_height(world) {
                    sample.visible_water += 1;
                }
            } else if (0.0..1.0).contains(&uv[0]) {
                sample.visible_shore += 1;
            }
        }
    }
    Ok(Some(sample))
}
