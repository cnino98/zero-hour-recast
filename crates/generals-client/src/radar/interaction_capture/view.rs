use super::{Check, POWER, Phase};
use crate::{
    capture_framing::AircraftFrame,
    control_bar::UiData,
    input::{CommandMode, Mouse},
    playtest::Match,
    playtest_view::Capture,
    skirmish_verification::require,
    spectre_decals::GridInspection,
};
use bevy::{ecs::system::SystemParam, prelude::*};
use std::error::Error;

type Picture = (
    &'static ImageNode,
    &'static ComputedNode,
    &'static InheritedVisibility,
);
#[derive(SystemParam)]
pub(super) struct View<'w, 's> {
    battle: ResMut<'w, Match>,
    mouse: Res<'w, Mouse>,
    ui: Res<'w, UiData>,
    images: Res<'w, Assets<Image>>,
    edges: Query<'w, 's, Picture, With<crate::radar::EventEdge>>,
    pictures: Query<'w, 's, Picture, Without<crate::radar::EventEdge>>,
    messages: Query<
        'w,
        's,
        (
            &'static Text,
            &'static TextColor,
            &'static ComputedNode,
            &'static InheritedVisibility,
        ),
        With<crate::notifications::Row>,
    >,
    display: Single<'w, 's, Picture, With<crate::radar::Display>>,
    framing: AircraftFrame<'w, 's>,
    grid: GridInspection<'w, 's>,
    time: ResMut<'w, Time<Virtual>>,
    capture: ResMut<'w, Capture>,
    exit: MessageWriter<'w, AppExit>,
}

pub(super) fn inspect(mut check: ResMut<Check>, mut view: View) {
    if !matches!(check.phase, Phase::Alert | Phase::Power) || !view.capture.ready_for_scenario() {
        return;
    }
    let result = if check.phase == Phase::Alert {
        alert(&mut check, &mut view)
    } else {
        power(&mut check, &mut view)
    };
    if let Err(error) = result {
        error!("Original radar proof: {error}");
        check.phase = Phase::Done;
        view.exit.write(AppExit::error());
    }
}

fn alert(check: &mut Check, view: &mut View) -> Result<(), Box<dyn Error>> {
    let game = &view.battle.simulation;
    let scheme = &view.ui.schemes[crate::playtest_ui::control_bar_index(game)];
    let mut current_glow = [false; 2];
    for (index, observed) in current_glow.iter_mut().enumerate() {
        let expected = view.ui.image(&scheme.attack[index]);
        *observed = view.pictures.iter().any(|(image, node, visible)| {
            visible.get()
                && node.size().min_element() > 0.0
                && image.image == expected.image
                && image.rect == expected.rect
                && view.images.get(&image.image).is_some()
        });
        check.glow[index] |= *observed;
    }
    let ring = view
        .edges
        .iter()
        .filter(|(image, node, visible)| {
            visible.get()
                && node.size().min_element() > 0.0
                && image.color.alpha() > 0.0
                && view.images.get(&image.image).is_some_and(|texture| {
                    texture.data.as_deref() == Some(&[255, 0, 0, 255, 255, 128, 128, 255])
                })
        })
        .count();
    let message = view.messages.iter().any(|(text, color, node, visible)| {
        visible.get()
            && node.size().min_element() > 0.0
            && color.0.alpha() > 0.0
            && text.0 == view.ui.label("RADAR:StructureUnderAttack")
    });
    let framed = view.framing.visible(&view.battle, check.scene.structure)?;
    require(
        game.tick <= check.warning.ok_or("source radar warning missing")? + 120,
        &format!(
            "original under-attack feedback expired before native proof: audio={:?}, glow={:?}, current_glow={current_glow:?}, ring={ring}, message={message}, display={}, framed={framed}",
            check.heard,
            check.glow,
            view.display.2.get()
        ),
    )?;
    if !check.heard[..2].iter().all(|heard| *heard)
        || !check.glow.iter().all(|seen| *seen)
        || !current_glow[1]
        || ring == 0
        || !message
        || !view.display.2.get()
        || !framed
    {
        return Ok(());
    }
    view.time.pause();
    view.capture.intermediate("p04-radar-under-attack.png");
    check.phase = Phase::Button;
    println!(
        "Original radar warning: actual weapon damage, {ring} submitted red edges, both original HUD glow states, notification and radar/EVA audio"
    );
    Ok(())
}

fn power(check: &mut Check, view: &mut View) -> Result<(), Box<dyn Error>> {
    if view
        .battle
        .simulation
        .power_cooldown_remaining(check.scene.center, POWER)
        == 0
    {
        return Ok(());
    }
    let game = &view.battle.simulation;
    require(
        matches!(view.mouse.pending_command, CommandMode::Normal),
        "radar power target mode did not clear",
    )?;
    let Some((id, ping)) = game
        .entities
        .iter()
        .enumerate()
        .skip(check.first)
        .find(|(_, actor)| {
            actor.exists() && actor.owner == 0 && actor.type_index == check.scene.ping
        })
    else {
        return Ok(());
    };
    require(
        ping.position.map(f32::to_bits) == check.clicked.map(f32::to_bits),
        "satellite spawned away from actual quantized radar click",
    )?;
    if !check.heard[2]
        || !game.visible_to(0, check.scene.target)
        || !view.grid.visible(id, view.battle.generation)?
        || !view.framing.visible(&view.battle, check.scene.target)?
    {
        return Ok(());
    }
    view.time.pause();
    view.capture.finish_scenario();
    check.phase = Phase::Done;
    println!(
        "Original radar power passed: real button and radar mouse click at {:?}, native Satellite ping {id}, cooldown/reveal/grid/audio",
        check.clicked
    );
    Ok(())
}
