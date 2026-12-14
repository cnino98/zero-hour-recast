//! Presentation data that cannot be reconstructed from the simulation snapshot.
mod format;
use super::{CameraRig, Match};
use crate::{effects::particles, model_animation, source_audio::SourceAudio};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct View {
    focus: [f32; 2],
    distance: f32,
    yaw: f32,
    pitch: f32,
    motion: super::camera_motion::State,
    initialized: bool,
    promotions_open: bool,
    cloud_offset: [f32; 2],
    audio_random: [u32; 6],
    particles: particles::saved::Saved,
    draw: Vec<u8>,
    input: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
struct Continuation {
    scripts: crate::source_audio::SavedScripts,
    results: crate::playtest_ui::results::saved::Saved,
}

pub(super) fn capture(world: &mut World) -> Result<Vec<u8>, String> {
    let draw = model_animation::saved::capture(world)?;
    let rig = world
        .get_resource::<CameraRig>()
        .ok_or("No gameplay camera to save")?;
    let battle = world.resource::<Match>();
    let continuation = Continuation {
        scripts: world.resource::<SourceAudio>().capture_scripts(battle),
        results: world
            .get_resource::<crate::playtest_ui::ResultsScreen>()
            .map_or_else(Default::default, |screen| screen.capture(battle.generation)),
    };
    let view = View {
        focus: rig.focus.to_array(),
        distance: rig.distance,
        yaw: rig.settings.yaw,
        pitch: rig.settings.pitch,
        motion: rig.motion.clone(),
        initialized: rig.generation == battle.generation,
        promotions_open: battle.promotions_open,
        cloud_offset: world
            .get_resource::<crate::render::source_material::terrain::Noise>()
            .map_or([0.0; 2], |noise| noise.offset.to_array()),
        audio_random: world.resource::<SourceAudio>().saved_random()?,
        particles: particles::saved::Saved::capture(world.resource()),
        draw,
        input: crate::input::saved::capture(world)?,
    };
    format::encode(&view, &continuation)
}

pub(super) fn validate(bytes: &[u8], world: &World) -> Result<(), String> {
    let (view, continuation): (View, Option<Continuation>) = format::decode(bytes)?;
    if let Some(continuation) = continuation {
        let battle = world.resource::<Match>();
        world
            .resource::<SourceAudio>()
            .validate_scripts(&continuation.scripts, battle.simulation.tick)?;
        continuation.results.validate(battle)?;
    }
    if !view.focus.iter().all(|axis| axis.is_finite())
        || !view.yaw.is_finite()
        || !view.distance.is_finite()
        || view.distance <= 0.0
        || !view.pitch.is_finite()
        || !view
            .cloud_offset
            .iter()
            .all(|axis| axis.is_finite() && axis.abs() < 1.0)
        || !view.motion.valid_saved()
    {
        return Err("Invalid saved camera".into());
    }
    view.particles
        .validate(world.resource(), world.resource())?;
    crate::input::saved::validate(&view.input, world)?;
    model_animation::saved::validate(&view.draw, world)
}

pub(super) fn restore(world: &mut World, bytes: &[u8]) -> Result<(), String> {
    let (view, continuation): (View, Option<Continuation>) = format::decode(bytes)?;
    let generation = world.resource::<Match>().generation;
    world.resource_mut::<Match>().promotions_open = view.promotions_open;
    if let Some(mut noise) =
        world.get_resource_mut::<crate::render::source_material::terrain::Noise>()
    {
        noise.offset = Vec2::from_array(view.cloud_offset);
    }
    {
        let mut rig = world.resource_mut::<CameraRig>();
        rig.focus = Vec2::from_array(view.focus);
        rig.distance = view.distance;
        rig.settings.yaw = view.yaw;
        rig.settings.pitch = view.pitch;
        rig.motion = view.motion;
        if view.initialized {
            rig.generation = generation;
        }
    }
    world
        .resource::<SourceAudio>()
        .restore_random(view.audio_random)?;
    if let Some(continuation) = continuation {
        world
            .resource_mut::<SourceAudio>()
            .restore_scripts(continuation.scripts, generation);
        if world.contains_resource::<crate::playtest_ui::ResultsScreen>() {
            world.resource_scope(
                |world, mut screen: Mut<crate::playtest_ui::ResultsScreen>| {
                    screen.restore(continuation.results, generation);
                    screen.refresh_rows(world.resource::<Match>());
                },
            );
        }
    } else {
        world.resource_mut::<SourceAudio>().reset_saved_scripts();
        if let Some(mut screen) = world.get_resource_mut::<crate::playtest_ui::ResultsScreen>() {
            screen.restore(
                crate::playtest_ui::results::saved::Saved::default(),
                generation,
            );
        }
    }
    view.particles
        .restore(&mut world.resource_mut(), generation);
    crate::input::saved::restore(&view.input, world)?;
    model_animation::saved::restore(&view.draw, world)
}
