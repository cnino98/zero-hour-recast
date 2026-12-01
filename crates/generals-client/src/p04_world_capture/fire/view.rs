//! Actual attached ember particles, native motion and retirement in the submitted scene.
use super::{Check, Phase};
use crate::{
    capture_framing,
    particles::ParticleInspection,
    playtest::Match,
    playtest_view::{Capture, WorldCamera},
    skirmish_verification::require,
};
use bevy::{ecs::system::SystemParam, prelude::*};
use std::error::Error;

#[derive(SystemParam)]
pub(super) struct View<'w, 's> {
    battle: ResMut<'w, Match>,
    particles: ParticleInspection<'w, 's>,
    trees: crate::tree_buffer::verification::Frame<'w, 's>,
    framing: capture_framing::AircraftFrame<'w, 's>,
    camera: Single<'w, 's, (&'static Camera, &'static GlobalTransform), With<WorldCamera>>,
    time: ResMut<'w, Time<Virtual>>,
    capture: ResMut<'w, Capture>,
    exit: MessageWriter<'w, AppExit>,
}

pub(super) fn inspect(mut check: ResMut<Check>, mut view: View) {
    if !matches!(
        check.phase,
        Phase::Birth | Phase::Motion | Phase::Drain | Phase::Crush | Phase::Stump
    ) || !view.capture.ready_for_scenario()
    {
        return;
    }
    if let Err(error) = inspect_frame(&mut check, &mut view) {
        error!("Original tree ember proof: {error}");
        check.phase = Phase::Done;
        view.exit.write(AppExit::error());
    }
}

fn inspect_frame(check: &mut Check, view: &mut View) -> Result<(), Box<dyn Error>> {
    let game = &view.battle.simulation;
    require(
        matches!(check.phase, Phase::Crush | Phase::Stump)
            || game.tick <= check.began + check.limit,
        "original tree/ember lifecycle exceeded authored duration bounds",
    )?;
    match check.phase {
        Phase::Birth => capture_birth(check, view)?,
        Phase::Motion => capture_motion(check, view)?,
        Phase::Drain => {
            if check.trees.iter().any(|&id| game.entities[id].aflame())
                || game.entities.iter().skip(check.born_after).any(|entity| {
                    entity.exists() && game.catalog[entity.type_index].name == "BurningEmber"
                })
                || !view
                    .particles
                    .original_system_retired("BurningEmberTrail", view.battle.generation)
            {
                return Ok(());
            }
            require(
                check.trees.iter().all(|&id| game.entities[id].smoldering()),
                "original GenericTrees did not retain their burned state",
            )?;
            require(
                view.framing.visible(&view.battle, check.actor)?,
                "paid Dragon left the rendered source scene",
            )?;
            view.battle
                .simulation
                .move_to(check.actor, [check.point[0] - 40.0, check.point[1]])?;
            check.frame = view.battle.simulation.tick;
            check.phase = Phase::Crush;
        }
        Phase::Crush | Phase::Stump => capture_stump(check, view)?,
        _ => {}
    }
    Ok(())
}

fn capture_birth(check: &mut Check, view: &mut View) -> Result<(), Box<dyn Error>> {
    let game = &view.battle.simulation;
    let generation = view.battle.generation;
    if !check.sounds.iter().all(|heard| *heard)
        || !check.trees.iter().all(|&id| game.entities[id].aflame())
        || !view.framing.visible(&view.battle, check.actor)?
    {
        return Ok(());
    }
    for &tree in &check.trees {
        if !view.framing.visible(&view.battle, tree)? {
            return Ok(());
        }
    }
    for &tree in &check.trees {
        if !view
            .particles
            .drawable_state(tree, "FireTreeSmall", generation)?
            && !view
                .particles
                .drawable_state(tree, "FireTreeSmaller", generation)?
        {
            return Ok(());
        }
    }
    let Some(viewport) = view.framing.uncovered_viewport() else {
        return Ok(());
    };
    for id in check.born_after..game.entities.len() {
        if !game.entities[id].exists()
            || game.catalog[game.entities[id].type_index].name != "BurningEmber"
        {
            continue;
        }
        let Some(sample) = view.particles.drawable_sample(
            id,
            "BurningEmberTrail",
            generation,
            ((view.camera.0, view.camera.1), viewport),
        )?
        else {
            continue;
        };
        check.ember = Some(id);
        check.particle = Some(sample);
        check.position = game.object_position(id).map(f32::to_bits);
        check.frame = game.tick;
        view.battle.simulation.stop(check.actor)?;
        view.time.pause();
        view.capture.intermediate("p04-tree-fire-embers-before.png");
        check.phase = Phase::ResumeFirst;
        println!(
            "Original ember first visible sample: object={id} frame={} position={:?} particle={sample:?}",
            check.frame, check.position
        );
        break;
    }
    Ok(())
}

fn capture_motion(check: &mut Check, view: &mut View) -> Result<(), Box<dyn Error>> {
    let game = &view.battle.simulation;
    if game.tick < check.frame + 2 {
        return Ok(());
    }
    let id = check.ember.ok_or("first source ember missing")?;
    require(
        game.entities[id].exists(),
        "source ember retired before its motion sample",
    )?;
    let Some(viewport) = view.framing.uncovered_viewport() else {
        return Ok(());
    };
    let Some(sample) = view.particles.drawable_sample(
        id,
        "BurningEmberTrail",
        view.battle.generation,
        ((view.camera.0, view.camera.1), viewport),
    )?
    else {
        return Ok(());
    };
    let first = check
        .particle
        .ok_or("first original particle mesh sample missing")?;
    require(
        sample.0 == first.0 && sample.1 != first.1,
        "source ember trail mesh did not advance for the same real emitter",
    )?;
    require(
        game.object_position(id).map(f32::to_bits) != check.position,
        "ordinary OCL ember Physics remained stationary",
    )?;
    view.time.pause();
    view.capture.intermediate("p04-tree-fire-embers-after.png");
    check.phase = Phase::ResumeSecond;
    println!(
        "Original ember advanced sample: object={id} frame={} position={:?} particle={sample:?}",
        game.tick,
        game.object_position(id)
    );
    Ok(())
}

fn capture_stump(check: &mut Check, view: &mut View) -> Result<(), Box<dyn Error>> {
    let game = &view.battle.simulation;
    require(
        game.tick < check.frame + 3000,
        "paid Dragon topple/stump lifecycle timed out",
    )?;
    if check.stump.is_none() {
        check.stump = game.entities.iter().enumerate().find_map(|(id, actor)| {
            (game.catalog[actor.type_index].name == "TreeSpruceStump"
                && (Vec2::from_array(actor.position) - Vec2::from_array(check.point))
                    .length_squared()
                    < 900.0)
                .then_some(id)
        });
        if check.stump.is_some() {
            check.stump_created = game.tick;
            check.phase = Phase::Stump;
        }
    }
    let Some(stump) = check.stump else {
        return Ok(());
    };
    let Some(viewport) = view.framing.uncovered_viewport() else {
        return Ok(());
    };
    let Some(above) = view.trees.stump(&view.battle, stump, viewport)? else {
        return Ok(());
    };
    require(
        game.tick >= check.stump_created + 510,
        "original stump17-second slow death skipped",
    )?;
    require(
        !game.entities[stump].exists(),
        "optimized stump preceded actual Drawable deletion",
    )?;
    view.time.pause();
    view.capture.finish_scenario();
    check.phase = Phase::Done;
    println!(
        "Original Tournament Plains fire/topple passed: paid Dragon real Fire Wall click, both original flames, moving ember trail, retirement, ordinary crush, source stump slow death and exactly-once tree buffer insertion; stump above terrain={above}"
    );
    Ok(())
}
