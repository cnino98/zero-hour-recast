//! `GAME_SKIRMISH` uses `MultiPlayerLoadScreen`, including its local-only branch.
use super::{Menu, UiData};
use crate::playtest_ui::{UI_DESIGN_HEIGHT, UI_DESIGN_WIDTH};
use crate::playtest_ui::{at, window_geometry::WindowRect};
use crate::{control_bar::loading::Window as SourceWindow, playtest::startup::Shell};
use bevy::{prelude::*, window::PrimaryWindow};
use generals_sim::skirmish::Faction;

#[derive(Component)]
pub(super) struct Loading;

#[derive(Component)]
pub(super) struct Progress;

#[derive(Resource)]
pub(super) struct Display {
    shown: bool,
    completed: usize,
    size: Vec2,
}

pub(super) fn setup(commands: &mut Commands) {
    commands.insert_resource(Display {
        shown: false,
        completed: usize::MAX,
        size: Vec2::ZERO,
    });
}

const fn template(faction: Faction) -> &'static str {
    if matches!(faction, Faction::Civilian) {
        panic!("local loading screen requires a playable faction");
    }
    faction.player_template()
}

const fn apparent<T: Copy>(
    selected: Option<T>,
    resolved: Option<T>,
    local_ally: bool,
    show_random: bool,
) -> Option<T> {
    if show_random && !local_ally {
        selected
    } else {
        resolved
    }
}

fn ally(menu: &Menu, slot: usize) -> bool {
    menu.opponents[0].difficulty().is_none()
        && (slot == 0 || menu.teams[slot].is_some_and(|team| menu.teams[0] == Some(team)))
}

fn rows(menu: &Menu) -> Vec<usize> {
    (0..menu.opponents.len())
        .filter(|&slot| slot == 0 || menu.opponents[slot].difficulty().is_some())
        .collect()
}

#[cfg(test)]
fn font_pixels(authored_points: f32, width: f32, resolution_adjustment: f32) -> f32 {
    crate::render::fonts::display_pixels(authored_points, width, resolution_adjustment)
}

fn label(commands: &mut Commands, data: &UiData, source: &SourceWindow, value: &str, color: Color) {
    let layout = &source.layout;
    let parent = commands
        .spawn((
            Loading,
            Name::new(format!("MultiplayerLoadScreen.wnd:{}", source.name)),
            WindowRect(layout.area),
            Node {
                align_items: AlignItems::Center,
                justify_content: if layout.centered {
                    JustifyContent::Center
                } else {
                    JustifyContent::FlexStart
                },
                padding: UiRect {
                    left: px(if layout.centered { 5.0 } else { 7.0 }),
                    right: px(if layout.centered { 5.0 } else { 3.0 }),
                    ..default()
                },
                overflow: Overflow::clip(),
                ..at(layout.area)
            },
            ZIndex(74),
        ))
        .id();
    let font = data
        .window_fonts
        .window(&format!("MultiplayerLoadScreen.wnd:{}", source.name));
    let child = commands
        .spawn((
            Text::new(value),
            super::super::FontPoints(font.points),
            font,
            TextFont {
                font_size: FontSize::Px(font.points),
                ..default()
            },
            TextColor(color),
            TextShadow {
                offset: Vec2::ONE,
                color: layout.text_border,
            },
            TextLayout::justify(if layout.wrap_centered {
                Justify::Center
            } else {
                Justify::Left
            }),
            Node {
                max_width: percent(100),
                ..default()
            },
        ))
        .id();
    commands.entity(parent).add_child(child);
}

fn image(commands: &mut Commands, data: &UiData, name: &str, area: Rect, layer: i32) -> Entity {
    commands
        .spawn((
            Loading,
            Name::new(name.to_owned()),
            data.image(name),
            at(area),
            ZIndex(layer),
        ))
        .id()
}

fn backdrop(commands: &mut Commands) {
    // W3DDisplay clears the load frame to black before drawing the WND. The
    // Zero Hour background ends at authored (799, 599), short of the viewport.
    commands.spawn((
        Loading,
        Name::new("Loading frame clear"),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        BackgroundColor(Color::BLACK),
        ZIndex(69),
    ));
}

fn present(
    commands: &mut Commands,
    data: &UiData,
    menu: &Menu,
    slots: &generals_sim::skirmish::ResolvedSlots,
    map: &crate::content::map_selection::MapEntry,
    size: Vec2,
) {
    backdrop(commands);
    let general = &data.loading.generals[template(slots.factions[0])];
    for window in &data.loading.windows {
        let source = &window.layout;
        if window.name == "ParentMultiplayerLoadScreen" {
            let background = image(
                commands,
                data,
                source.image.as_deref().expect("loading background"),
                source.area,
                70,
            );
            commands.entity(background).insert(WindowRect(source.area));
        } else if window.name.is_empty() && !window.see_through {
            commands.spawn((
                Loading,
                WindowRect(source.area),
                at(source.area),
                BackgroundColor(source.background),
                BorderColor::all(source.border),
                ZIndex(71),
            ));
        } else if window.name.ends_with("Title") {
            label(commands, data, window, &source.text, source.text_color);
        }
    }
    let portrait = data.loading.window("LocalGeneralPortrait");
    let portrait_image = image(commands, data, &general.portrait, portrait.layout.area, 73);
    commands
        .entity(portrait_image)
        .insert(WindowRect(portrait.layout.area));
    for (name, value) in [
        ("LocalGeneralName", &general.name),
        ("LocalGeneralFeatures", &general.features),
    ] {
        let source = data.loading.window(name);
        label(commands, data, source, value, source.layout.text_color);
    }
    for (row, slot) in rows(menu).into_iter().enumerate() {
        let color = apparent(
            menu.colors[slot],
            slots.colors[slot],
            ally(menu, slot),
            data.loading.show_random_color,
        )
        .map_or(Color::WHITE, |index| {
            Color::srgb_from_array(data.results.colors[index])
        });
        let name = if slot == 0 && menu.opponents[0].difficulty().is_none() {
            &data.preferences.name
        } else {
            data.label(menu.opponents[slot].label())
        };
        let faction_label = apparent(
            menu.factions[slot],
            Some(slots.factions[slot]),
            ally(menu, slot),
            data.loading.show_random_faction,
        )
        .map_or_else(
            || data.label("GUI:Random"),
            |faction| data.loading.generals[template(faction)].side.as_str(),
        );
        let team = data
            .label(&format!(
                "Team:{}",
                menu.teams[slot].map_or(0, |team| team + 1)
            ))
            .to_owned();
        for (field, value) in [
            ("Player", name),
            ("Side", faction_label),
            ("Team", team.as_str()),
        ] {
            label(
                commands,
                data,
                data.loading.window(&format!("StaticText{field}{row}")),
                value,
                color,
            );
        }
    }
    preview(commands, data, menu, slots, map, size);
}

fn preview(
    commands: &mut Commands,
    data: &UiData,
    menu: &Menu,
    slots: &generals_sim::skirmish::ResolvedSlots,
    map: &crate::content::map_selection::MapEntry,
    size: Vec2,
) {
    let preview = data.loading.window("WinMapPreview").layout.area;
    let scale = size / Vec2::new(UI_DESIGN_WIDTH, UI_DESIGN_HEIGHT);
    let screen = Rect::from_corners((preview.min * scale).trunc(), (preview.max * scale).trunc());
    let fitted = crate::hud::radar::projection::fit(screen, data.map_extent);
    let bounds = Rect::from_corners(fitted.min / scale, fitted.max / scale);
    commands.spawn((
        Loading,
        at(preview),
        BackgroundColor(Color::BLACK),
        ZIndex(71),
    ));
    commands.spawn((
        Loading,
        at(bounds),
        BackgroundColor(Color::srgb_u8(50, 50, 50)),
        ZIndex(72),
    ));
    if let Some(handle) = data.handles.get(&data.map_preview) {
        commands.spawn((
            Loading,
            ImageNode::new(handle.clone()).with_mode(NodeImageMode::Stretch),
            at(bounds),
            ZIndex(73),
        ));
    }
    preview_symbols(commands, data, map, screen, fitted, scale);
    preview_border(commands, data, screen, scale);
    let marker = data.loading.window("ButtonMapStartPosition0");
    let starts = crate::content::map_selection::preview::starts(
        screen,
        data.map_extent,
        &data.map_starts,
        (marker.layout.area.size() * scale).trunc(),
    );
    for (position, area) in starts.into_iter().enumerate() {
        let area = Rect::from_corners(area.min / scale, area.max / scale);
        image(
            commands,
            data,
            marker.layout.image.as_deref().expect("map start image"),
            area,
            75,
        );
        if let Some(slot) = rows(menu).into_iter().find(|&slot| {
            apparent(
                menu.starts[slot],
                slots.start_positions[slot],
                ally(menu, slot),
                data.loading.show_random_start,
            ) == Some(position)
        }) {
            let text = data.label(&format!("NUMBER:{}", slot + 1)).to_owned();
            let parent = commands
                .spawn((
                    Loading,
                    Node {
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..at(area)
                    },
                    ZIndex(76),
                ))
                .id();
            let child = commands
                .spawn((
                    Text::new(text),
                    super::super::FontPoints(marker.layout.font_size),
                    data.window_fonts
                        .window(&format!("MultiplayerLoadScreen.wnd:{}", marker.name)),
                    TextFont {
                        font: data.font_handle.clone().into(),
                        font_size: FontSize::Px(marker.layout.font_size),
                        ..default()
                    },
                    TextColor(marker.layout.text_color),
                    TextShadow {
                        offset: Vec2::ONE,
                        color: marker.layout.text_border,
                    },
                ))
                .id();
            commands.entity(parent).add_child(child);
        }
    }
}

fn preview_symbols(
    commands: &mut Commands,
    data: &UiData,
    map: &crate::content::map_selection::MapEntry,
    screen: Rect,
    fitted: Rect,
    scale: Vec2,
) {
    let local = Rect::from_corners(fitted.min - screen.min, fitted.max - screen.min);
    for (name, positions) in [("TecBuilding", &map.tech), ("Cash", &map.supplies)] {
        for &position in positions.iter().rev() {
            let relative = position / map.extent;
            // Native SUPPLY_TECH_SIZE / 2 is integer 7, not floating 7.5.
            let start = (Vec2::new(relative.x, 1.0 - relative.y) * local.size() - Vec2::splat(7.0)
                + local.min)
                .trunc()
                + screen.min;
            image(
                commands,
                data,
                name,
                Rect::from_corners(start / scale, (start + Vec2::splat(15.0)) / scale),
                74,
            );
        }
    }
    let horizontal = map.extent.x / screen.width() >= map.extent.y / screen.height();
    for edge in [false, true] {
        let (start, end) = if horizontal {
            let y = if edge {
                fitted.max.y + 1.0
            } else {
                fitted.min.y
            };
            (Vec2::new(screen.min.x, y), Vec2::new(screen.max.x, y + 1.0))
        } else {
            let x = if edge {
                fitted.max.x + 1.0
            } else {
                fitted.min.x
            };
            (Vec2::new(x, screen.min.y), Vec2::new(x + 1.0, screen.max.y))
        };
        commands.spawn((
            Loading,
            at(Rect::from_corners(start / scale, end / scale)),
            BackgroundColor(Color::srgb_u8(50, 50, 50)),
            ZIndex(72),
        ));
    }
}

fn preview_border(commands: &mut Commands, data: &UiData, bounds: Rect, scale: Vec2) {
    for (name, bounds) in super::super::preview_border::pieces(bounds) {
        image(
            commands,
            data,
            name,
            Rect::from_corners(bounds.min / scale, bounds.max / scale),
            74,
        );
    }
}

fn progress(commands: &mut Commands, data: &UiData, color: usize, completed: usize, size: Vec2) {
    let source = data.loading.window("ProgressLoad0").layout.area;
    let scale = size / Vec2::new(UI_DESIGN_WIDTH, UI_DESIGN_HEIGHT);
    let origin = (source.min * scale).as_ivec2();
    let extent = (source.size() * scale).as_ivec2();
    let image = format!("LoadingBar_ProgressCenter{color}");
    let image = if data.optional_image(&image).is_some() {
        image.as_str()
    } else {
        "LoadingBar_Progress"
    };
    let tile = data.image_size(image).as_ivec2().x;
    let depowered = data.image_size("LoadingBar_DePowered").as_ivec2().x;
    let percent = i32::try_from(completed.min(100)).expect("bounded load percent");
    let count = (extent.x - 20) / tile;
    let filled = ((extent.x - 20) * percent / 100) / tile;
    for index in 0..count {
        let (name, offset, width) = if index < filled {
            (image, index * tile, tile)
        } else {
            (
                "LoadingBar_DePowered",
                filled * tile + (index - filled) * depowered,
                depowered,
            )
        };
        let start = origin + IVec2::new(10 + offset, 5);
        let end = origin + IVec2::new(10 + offset + width, extent.y - 5);
        let area = Rect::from_corners(start.as_vec2() / scale, end.as_vec2() / scale);
        commands.spawn((Loading, Progress, data.image(name), at(area), ZIndex(74)));
    }
}

pub(super) fn update(
    mut commands: Commands,
    resources: (
        Res<UiData>,
        Res<Menu>,
        Res<Shell>,
        Option<Res<crate::content::map_selection::MapSelection>>,
    ),
    mut display: ResMut<Display>,
    window: Single<&Window, With<PrimaryWindow>>,
    entities: Query<(Entity, Option<&Progress>), With<Loading>>,
) {
    let (data, menu, shell, maps) = resources;
    let window = window.into_inner();
    let size = window.physical_size().as_vec2();
    if !shell.loading() {
        if display.shown {
            for (entity, _) in &entities {
                commands.entity(entity).despawn();
            }
            display.shown = false;
        }
        return;
    }
    let Some(slots) = shell.loading_slots() else {
        return;
    };
    let maps = maps.expect("selected map exists while loading");
    let rebuild = !display.shown || display.size != size;
    if rebuild {
        for (entity, _) in &entities {
            commands.entity(entity).despawn();
        }
        present(
            &mut commands,
            &data,
            &menu,
            slots,
            &maps.maps[maps.current],
            size,
        );
    }
    if rebuild || display.completed != shell.completed() {
        if !rebuild {
            for (entity, progress) in &entities {
                if progress.is_some() {
                    commands.entity(entity).despawn();
                }
            }
        }
        progress(
            &mut commands,
            &data,
            slots.colors[0].expect("local color"),
            shell.completed(),
            size,
        );
    }
    display.shown = true;
    display.completed = shell.completed();
    display.size = size;
}

#[cfg(local_validation)]
pub(super) fn ready(world: &mut World) -> bool {
    if !world.resource::<Shell>().loading() {
        return false;
    }
    let mut query = world.query_filtered::<(&Name, &ComputedNode), With<Loading>>();
    query
        .iter(world)
        .any(|(name, node)| name.as_str() == "MDSkirmishLoadB" && node.size().min_element() > 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playtest_ui::menu::{OpponentSlot, Page};

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/shell/loading/tests/installed_items.rs"
    ));

    #[test]
    fn loading_frame_clear_covers_viewport_across_resize_and_dpi() {
        use bevy::camera::{ComputedCameraValues, RenderTargetInfo};
        use bevy::ecs::system::RunSystemOnce;
        use bevy::window::WindowResolution;

        let (mut app, window, camera) = crate::playtest_ui::window_geometry::tests::scene();
        app.world_mut()
            .run_system_once(|mut commands: Commands| backdrop(&mut commands))
            .unwrap();
        let backing = app
            .world_mut()
            .query_filtered::<Entity, With<Loading>>()
            .single(app.world())
            .unwrap();
        app.world_mut()
            .entity_mut(backing)
            .insert(UiTargetCamera(camera));
        // This is the stock Zero Hour WND background's authored rectangle.
        let art = app
            .world_mut()
            .spawn((
                WindowRect(Rect::new(0.0, 0.0, 799.0, 599.0)),
                Node::default(),
                UiTargetCamera(camera),
            ))
            .id();
        for (width, height, dpi, art_right, art_bottom) in [
            (800, 600, 1.0, 799.0_f32, 599.0_f32),
            (1111, 777, 1.25, 1109.0, 775.0),
            (3600, 2260, 2.0, 3595.0, 2256.0),
            (1600, 1200, 1.5, 1598.0, 1198.0),
        ] {
            let render = UVec2::new(width, height);
            let mut resolution = WindowResolution::new(width, height);
            resolution.set_scale_factor(dpi);
            resolution.set_physical_resolution(width, height);
            app.world_mut()
                .get_mut::<Window>(window)
                .unwrap()
                .resolution = resolution;
            app.world_mut().get_mut::<Camera>(camera).unwrap().computed = ComputedCameraValues {
                target_info: Some(RenderTargetInfo {
                    physical_size: render,
                    scale_factor: dpi,
                }),
                ..default()
            };
            app.update();
            app.update();
            for (entity, expected) in [
                (backing, Rect::from_corners(Vec2::ZERO, render.as_vec2())),
                (art, Rect::new(0.0, 0.0, art_right, art_bottom)),
            ] {
                let node = app.world().get::<ComputedNode>(entity).unwrap();
                let transform = app.world().get::<UiGlobalTransform>(entity).unwrap();
                assert_eq!(
                    Rect::from_center_size(transform.translation, node.size()),
                    expected
                );
            }
            assert_eq!(
                app.world().get::<BackgroundColor>(backing).unwrap().0,
                Color::BLACK
            );
        }
    }

    #[test]
    fn original_loading_fonts_keep_point_truncation_then_gdi_pixel_rounding() {
        assert_eq!(font_pixels(10.0, 800.0, 0.7).to_bits(), 13.0_f32.to_bits());
        assert_eq!(font_pixels(10.0, 1280.0, 0.7).to_bits(), 19.0_f32.to_bits());
        assert_eq!(font_pixels(8.0, 1280.0, 0.7).to_bits(), 15.0_f32.to_bits());
        assert_eq!(font_pixels(20.0, 1920.0, 0.7).to_bits(), 52.0_f32.to_bits());
    }

    #[test]
    fn loading_font_scaling_uses_the_language_adjustment_at_runtime() {
        for (setting, width, expected) in
            [(0, 1280.0, 13.0_f32), (1, 1280.0, 21.0), (1, 640.0, 13.0)]
        {
            let language = generals_assets::content::scan(generals_assets::virtual_assets::Asset {
                path: "data/english/language.ini".into(),
                origin: "loading font regression".into(),
                bytes: format!(
                    "Language\n ResolutionFontSizeMethod = CLASSIC_NO_CEILING\n ResolutionFontAdjustment = {setting}\nEnd\n"
                )
                .into_bytes(),
            })
            .unwrap();
            let adjustment =
                crate::render::fonts::resolution_adjustment(&language.declarations[0].lines)
                    .unwrap();
            assert_eq!(
                font_pixels(10.0, width, adjustment).to_bits(),
                expected.to_bits()
            );
        }
    }

    fn menu() -> Menu {
        Menu {
            page: Page::Skirmish,
            options_open: false,
            factions: vec![None, None, Some(Faction::China), None],
            opponents: vec![
                OpponentSlot::Open,
                OpponentSlot::Closed,
                OpponentSlot::Hard,
                OpponentSlot::Easy,
            ],
            teams: vec![Some(0), None, Some(0), None],
            colors: vec![None; 4],
            starts: vec![None; 4],
            starting_cash: 10000,
            superweapon_restricted: false,
            game_speed: 30,
            open: None,
            confirmation: None,
            capacity: 4,
        }
    }

    #[test]
    fn sparse_loading_rows_follow_lobby_identity_beyond_map_capacity() {
        let mut menu = menu();
        menu.capacity = 2;
        menu.factions.resize(8, None);
        menu.opponents.resize(8, OpponentSlot::Closed);
        menu.teams.resize(8, None);
        menu.colors.resize(8, None);
        menu.starts.resize(8, None);
        menu.opponents.fill(OpponentSlot::Closed);
        menu.opponents[0] = OpponentSlot::Hard;
        menu.opponents[7] = OpponentSlot::Hard;
        assert_eq!(rows(&menu), [0, 7]);
    }

    #[test]
    fn closed_slots_are_compacted_and_random_enemy_choices_stay_hidden() {
        let menu = menu();
        assert_eq!(rows(&menu), [0, 2, 3]);
        assert!(ally(&menu, 0));
        assert!(ally(&menu, 2));
        assert!(!ally(&menu, 3));
        assert!(apparent(None, Some(Faction::Gla), ally(&menu, 3), true).is_none());
        assert!(apparent(None, Some(Faction::Gla), ally(&menu, 0), true) == Some(Faction::Gla));
        assert_eq!(apparent(None, Some(2), ally(&menu, 2), true), Some(2));
        assert_eq!(apparent(Some(1), Some(1), ally(&menu, 3), true), Some(1));
        assert_eq!(apparent(None, Some(2), ally(&menu, 3), false), Some(2));
    }
}
