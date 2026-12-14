//! `InGameUI::drawPlayerInfoList`. Intrinsic grid tracks use each column's widest value.
use super::{Face, Group, text};
use crate::playtest_ui::{observer::player_color, results::player_name};
use crate::{
    control_bar::UiData, playtest::Match, render::frame_stats::style::income,
    settings::options_preferences::Preferences,
};
use bevy::{prelude::*, window::PrimaryWindow};

const HEADINGS: [(&str, &str); 5] = [
    ("Team", "T"),
    ("Money", "$"),
    ("MoneyPerMinute", "+"),
    ("Rank", "*"),
    ("Xp", "XP"),
];
#[derive(Component)]
pub(in crate::render::frame_stats) struct Cell {
    owner: usize,
    column: usize,
    label: bool,
}
#[derive(Default)]
pub(in crate::render::frame_stats) struct Roster {
    parent: Option<Entity>,
    owners: Vec<usize>,
    income: bool,
}
type PlayerCells<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Cell,
        &'static mut Text,
        &'static mut TextColor,
        &'static mut Node,
    ),
>;
#[derive(bevy::ecs::system::SystemParam, Clone, Copy)]
pub(in crate::render::frame_stats) struct Panels<'w, 's> {
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    panels: Query<'w, 's, (Entity, &'static Group, &'static Face)>,
}
pub(in crate::render::frame_stats) fn update(
    mut commands: Commands,
    battle: Option<Res<Match>>,
    data: Res<UiData>,
    prefs: Option<Res<Preferences>>,
    display: Panels,
    mut cells: PlayerCells,
    mut roster: Local<Roster>,
) {
    let Panels { windows, panels } = display;
    let data = data.into_inner();
    let prefs = prefs.map(Res::into_inner);
    let Some(battle) = battle
        .map(Res::into_inner)
        .filter(|b| b.in_game() && !b.local_player_active())
    else {
        return;
    };
    let Some((panel, _, face)) = panels.iter_inner().find(|(_, g, _)| **g == Group::Players) else {
        return;
    };
    let Ok(window) = windows.single_inner() else {
        return;
    };
    let show_income = prefs.is_some_and(Preferences::show_money_per_minute);
    let occupied = battle
        .simulation
        .slots
        .iter()
        .enumerate()
        .filter(|(_, slot)| slot.occupied)
        .map(|(i, _)| i);
    if roster.parent != Some(panel)
        || roster.owners.iter().copied().ne(occupied.clone())
        || roster.income != show_income
    {
        for (entity, ..) in &cells {
            commands.entity(entity).despawn();
        }
        roster.owners.clear();
        roster.owners.extend(occupied);
        roster.parent = Some(panel);
        roster.income = show_income;
        roster.spawn_cells(&mut commands, panel, face, data);
    }
    let points = Group::Players.points(prefs);
    let scale = window.scale_factor();
    let height = face.height(data.window_fonts.policy.pixels(
        points,
        true,
        window.physical_size().as_vec2(),
        1.0,
    ));
    let gap = (height * 0.5).round() / scale;
    for (_, cell, mut text, mut color, mut node) in &mut cells {
        let owner = cell.owner;
        if !roster.owners.contains(&owner) {
            continue;
        }
        let name = cell.column == HEADINGS.len();
        let player = &battle.simulation.players[owner];
        let value = if cell.label {
            let (key, fallback) = HEADINGS[cell.column];
            data.labels
                .get(&format!("gui:playerinfolistlabel{key}").to_ascii_lowercase())
                .map_or(fallback, String::as_str)
                .to_owned()
        } else {
            match cell.column {
                0 => battle.simulation.slots[owner]
                    .team
                    .map_or(0, |i| i + 1)
                    .to_string(),
                1 => player.cash.to_string(),
                2 => income(player.cash_per_minute()),
                3 => player.rank.to_string(),
                4 => player.skill_points.to_string(),
                _ => player_name(battle, data, owner).to_owned(),
            }
        };
        text.reborrow()
            .map_unchanged(|t| &mut t.0)
            .set_if_neq(value);
        color.set_if_neq(TextColor(if cell.label {
            data.hud.label_color
        } else if name {
            player_color(battle, data, owner)
        } else {
            data.hud.players.color
        }));
        node.reborrow()
            .map_unchanged(|n| &mut n.padding.right)
            .set_if_neq(px(if cell.label || name { 0.0 } else { gap }));
    }
}

impl Roster {
    fn spawn_cells(&self, commands: &mut Commands, panel: Entity, face: &Face, data: &UiData) {
        for (index, &owner) in self.owners.iter().enumerate() {
            let row = GridPlacement::start(i16::try_from(index + 1).expect("player slot"));
            let mut col = 1;
            for field in 0..=HEADINGS.len() {
                if field == 2 && !self.income {
                    continue;
                }
                let name = field == HEADINGS.len();
                for &label in if name {
                    &[false][..]
                } else {
                    &[true, false][..]
                } {
                    commands.spawn((
                        Cell {
                            owner,
                            column: field,
                            label,
                        },
                        text(
                            Group::Players,
                            &face.font,
                            data.hud.players.color,
                            data.hud.players.shadow,
                        ),
                        Node {
                            grid_row: row,
                            grid_column: GridPlacement::start(col),
                            justify_self: if name {
                                JustifySelf::Start
                            } else {
                                JustifySelf::Stretch
                            },
                            ..default()
                        },
                        BackgroundColor(data.hud.player_background),
                        ChildOf(panel),
                    ));
                    col += 1;
                }
            }
        }
    }
}

// drawPlayerInfoList uses integer division, leaving the extra odd pixel below
// the anchor. A percentage translation would put every row on a half pixel.
pub(super) fn top(anchor: f32, rows: usize, line_height: f32) -> f32 {
    let rows = f32::from(u16::try_from(rows).expect("native player count"));
    anchor - (rows * line_height * 0.5).trunc()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::{ComputedCameraValues, RenderTargetInfo};

    #[test]
    fn odd_observer_table_uses_integer_native_center_across_dpi() {
        let (mut app, window, camera) = crate::playtest_ui::window_geometry::tests::scene();
        let table = app
            .world_mut()
            .spawn((Node::default(), UiTargetCamera(camera)))
            .id();
        // Independently fixed physical font cell: seven rows of 15 px. Native
        // baseY=300 subtracts integer 105/2=52, producing top248 and bottom353.
        for dpi in [1.0_f32, 1.25, 2.0, 1.0] {
            let mut resolution = bevy::window::WindowResolution::new(800, 600);
            resolution.set_scale_factor(dpi);
            resolution.set_physical_resolution(800, 600);
            app.world_mut()
                .get_mut::<Window>(window)
                .unwrap()
                .resolution = resolution;
            app.world_mut().get_mut::<Camera>(camera).unwrap().computed = ComputedCameraValues {
                target_info: Some(RenderTargetInfo {
                    physical_size: UVec2::new(800, 600),
                    scale_factor: dpi,
                }),
                ..default()
            };
            *app.world_mut().get_mut::<Node>(table).unwrap() = Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(top(300.0, 7, 15.0) / dpi),
                width: px(100.0 / dpi),
                height: px(105.0 / dpi),
                ..default()
            };
            app.update();
            app.update();
            let node = app.world().get::<ComputedNode>(table).unwrap();
            let transform = app.world().get::<UiGlobalTransform>(table).unwrap();
            assert_eq!(
                Rect::from_center_size(transform.translation, node.size()),
                Rect::new(0.0, 248.0, 100.0, 353.0)
            );
        }
    }
}
