//! `SpecialAbilityUpdate` cash theft uses two original world-space floating texts.
use super::{Floating, Match, UiData};
use crate::content::world_data::SOURCE_TO_RENDER;
use bevy::{prelude::*, ui::FocusPolicy};

pub(super) fn record(commands: &mut Commands, battle: &Match, ui: &UiData) {
    use generals_sim::skirmish::special_ability::FeedbackEffect;
    for event in &battle.simulation.presentation.ability_feedback {
        if let FeedbackEffect::CashStolen(amount) | FeedbackEffect::PowerCashStolen(amount) =
            event.effect
            && event.frame == battle.simulation.tick
        {
            cash_theft_positions(
                commands,
                battle,
                ui,
                event.frame,
                [event.source_position, event.target_position],
                amount,
            );
        }
    }
}

pub fn cash_theft(
    commands: &mut Commands,
    battle: &Match,
    ui: &UiData,
    frame: u64,
    source: usize,
    target: usize,
    amount: u32,
) {
    cash_theft_positions(
        commands,
        battle,
        ui,
        frame,
        [
            battle.simulation.object_position(source),
            battle.simulation.object_position(target),
        ],
        amount,
    );
}

fn cash_theft_positions(
    commands: &mut Commands,
    battle: &Match,
    ui: &UiData,
    frame: u64,
    positions: [[f32; 3]; 2],
    amount: u32,
) {
    for (point, label, height, color) in [
        (positions[0], "GUI:AddCash", 20.0, [0.0, 1.0, 0.0]),
        (positions[1], "GUI:LoseCash", 30.0, [1.0, 0.0, 0.0]),
    ] {
        commands.spawn((
            Floating {
                color,
                generation: battle.generation,
                started: frame,
                last_update: frame.saturating_sub(1),
                frames: 0,
                alpha: 255,
                position: Vec3::new(point[0], point[2] + height, -point[1]) * SOURCE_TO_RENDER,
                map_position: [point[0], point[1]],
            },
            Text::new(ui.label(label).replacen("%d", &amount.to_string(), 1)),
            TextFont {
                font: FontSource::Handle(ui.serif_handle.clone()),
                ..default()
            },
            TextColor(Color::srgb(color[0], color[1], color[2])),
            TextShadow {
                offset: Vec2::ONE,
                color: Color::BLACK,
            },
            Node {
                position_type: PositionType::Absolute,
                ..default()
            },
            FocusPolicy::Pass,
            ZIndex(3),
        ));
    }
}

#[cfg(all(test, local_validation))]
mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/income/lotus/tests.rs"
    ));
}
