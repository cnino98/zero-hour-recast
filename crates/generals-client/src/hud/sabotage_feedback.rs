//! Saboteur crate client callbacks: selection flash, radar warning and cash text.
use crate::{
    control_bar::UiData, hud::income, hud::notifications::Notifications, hud::radar::Radar,
    hud::selection_feedback::Feedback, playtest::Match, source_audio::SourceAudio,
};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use generals_sim::skirmish::sabotage::Effect;
use std::collections::BTreeSet;

#[derive(Default)]
pub struct State {
    generation: Option<u32>,
    seen: BTreeSet<(u64, usize)>,
}

#[cfg(all(test, local_validation))]
mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/sabotage_feedback/tests.rs"
    ));
}

#[derive(SystemParam)]
pub struct Resources<'w> {
    ui: Res<'w, UiData>,
    feedback: ResMut<'w, Feedback>,
    radar: ResMut<'w, Radar>,
    messages: ResMut<'w, Notifications>,
    audio: ResMut<'w, SourceAudio>,
}

pub fn record(
    mut commands: Commands,
    battle: Res<Match>,
    resources: Resources,
    mut state: Local<State>,
) {
    let Resources {
        ui,
        mut feedback,
        mut radar,
        mut messages,
        mut audio,
    } = resources;
    let battle = battle.into_inner();
    let ui = ui.into_inner();
    if state.generation != Some(battle.generation) {
        state.seen.clear();
        state.generation = Some(battle.generation);
    }
    if !battle.started || battle.paused {
        return;
    }
    let game = &battle.simulation;
    state.seen.retain(|&(frame, source)| {
        game.presentation
            .sabotage_events
            .iter()
            .any(|event| event.frame == frame && event.source == source)
    });
    let viewed = battle.viewed_player();
    for event in &game.presentation.sabotage_events {
        if !state.seen.insert((event.frame, event.source)) {
            continue;
        }
        let target = &game.entities[event.target];
        let source = &game.entities[event.source];
        let effect = &game.catalog[source.type_index].behavior.sabotage[event.module].effect;
        // tryInfiltrationEvent's warning/message occur even without functioning radar.
        if target.owner == viewed {
            radar.infiltration(
                game.object_position(event.target),
                event.frame,
                battle.generation,
            );
            messages.add(ui.label("RADAR:Infiltration").to_owned(), event.frame);
            audio.infiltration_warning();
        }
        // Fake buildings return before doSabotageFeedbackFX's selection flash.
        if !matches!(effect, Effect::FakeBuilding) {
            feedback.flash_as_selected(battle, event.target);
        }
        if matches!(effect, Effect::SupplyCenter { .. }) && event.cash > 0 {
            income::cash_theft(
                &mut commands,
                battle,
                ui,
                event.frame,
                event.source,
                event.target,
                event.cash,
            );
        }
    }
}
