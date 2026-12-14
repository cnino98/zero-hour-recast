//! `ControlBar` scheme moves the original `MoneyDisplay` static window.
use crate::{control_bar::UiData, playtest::Match, playtest_ui::window_geometry::WindowRect};
use bevy::prelude::*;

#[derive(Component)]
pub struct MoneyField;

pub(super) fn update_window(
    battle: Option<Res<Match>>,
    data: Res<UiData>,
    labels: Query<&ChildOf, With<MoneyField>>,
    mut windows: Query<&mut WindowRect>,
) {
    let Some(battle) = battle.filter(|battle| battle.in_game()) else {
        return;
    };
    let data = data.into_inner();
    let bounds = data.schemes[crate::playtest_ui::control_bar_index(&battle.simulation)].money;
    for parent in &labels {
        if let Ok(mut source) = windows.get_mut(parent.parent())
            && source.0 != bounds
        {
            source.0 = bounds;
        }
    }
}
