//! Original `LeftHUD` radar: native terrain samples, shroud, blips and pointer commands.
use crate::content::world_data::SOURCE_TO_RENDER;
use crate::playtest_ui::{UI_DESIGN_HEIGHT, UI_DESIGN_WIDTH};
use generals_assets::HeightMap;

use crate::{
    control_bar::UiData,
    input::{CommandMode, Mouse},
    playtest::{CameraRig, Match},
    playtest_ui::Layer,
    world::terrain::Terrain,
};
use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    window::PrimaryWindow,
};
use generals_assets::{map::PolygonTrigger, virtual_assets::VirtualAssets};
use generals_sim::skirmish::visibility::{RadarPriority, Status};
use num_traits::ToPrimitive;
use std::error::Error;

// W3DRadar terrain, shroud and blip texture raster, independent of screen size.
pub const RASTER_SIZE: u16 = 128;
pub const LAST_RASTER_PIXEL: u16 = RASTER_SIZE - 1;

#[cfg(local_validation)]
pub mod bridge_destruction_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/radar/bridge_destruction_capture.rs"
    ));
}
mod bridges;
mod events;
mod heroes;
#[cfg(local_validation)]
pub mod interaction_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/radar/interaction_capture.rs"
    ));
}
pub use heroes::update as hero_update;
pub mod projection;
mod shroud;
mod view_box;
#[cfg(local_validation)]
pub use events::Edge as EventEdge;
pub use events::update as event_update;
pub use view_box::update as view_box;

#[derive(Resource)]
pub struct Radar {
    terrain: Vec<u8>,
    bridges: bridges::Paint,
    overlay: Vec<u8>,
    pixels: Vec<u8>,
    colors: Vec<[u8; 3]>,
    world: Vec2,
    average_z: f32,
    image: Option<Handle<Image>>,
    generation: Option<u32>,
    last_overlay: Option<u64>,
    viewer: Option<usize>,
    shroud: shroud::Paint,
    events: events::Events,
}

#[derive(Component)]
pub struct Display;

impl Radar {
    pub(crate) fn upgrade(&mut self, position: [f32; 3], frame: u64, generation: u32) {
        self.events.reset(generation);
        self.events
            .upgrade(Vec2::new(position[0], position[1]), self.world, frame);
    }
    pub(crate) fn battle_plan(
        &mut self,
        position: [f32; 3],
        frame: u64,
        generation: u32,
        owner: usize,
        colors: &[Option<usize>],
    ) {
        self.events.reset(generation);
        let color = colors
            .get(owner)
            .copied()
            .flatten()
            .and_then(|index| self.colors.get(index))
            .copied()
            .unwrap_or([255; 3]);
        self.events.battle_plan(
            Vec2::new(position[0], position[1]),
            self.world,
            frame,
            color,
        );
    }
    pub(crate) fn construction(&mut self, position: [f32; 3], frame: u64, generation: u32) {
        self.events.reset(generation);
        self.events
            .construction(Vec2::new(position[0], position[1]), self.world, frame);
    }

    pub(crate) fn information(&mut self, position: [f32; 3], frame: u64, generation: u32) {
        self.events.reset(generation);
        self.events
            .information(Vec2::new(position[0], position[1]), self.world, frame);
    }

    pub(crate) fn infiltration(&mut self, position: [f32; 3], frame: u64, generation: u32) {
        self.events.reset(generation);
        self.events
            .infiltrate(Vec2::new(position[0], position[1]), self.world, frame);
    }

    pub fn load(
        assets: &VirtualAssets,
        terrain: &Terrain,
        polygons: &[PolygonTrigger],
    ) -> Result<Self, Box<dyn Error>> {
        let samples = terrain.radar_samples(assets, polygons)?;
        let pixels = samples.initial_pixels(polygons)?;
        let average_z = samples.average;
        let colors = crate::playtest_view::player_colors(assets)?
            .into_iter()
            .map(|color| color.map(|value| byte(value * 255.0)))
            .collect();
        Ok(Self {
            terrain: pixels,
            bridges: bridges::Paint::with_samples(samples),
            overlay: vec![0; usize::from(RASTER_SIZE).pow(2) * 4],
            pixels: vec![0; usize::from(RASTER_SIZE).pow(2) * 4],
            colors,
            world: Vec2::new(f32::from(terrain.width), f32::from(terrain.height))
                * HeightMap::CELL_SIZE,
            average_z,
            image: None,
            generation: None,
            last_overlay: None,
            viewer: None,
            shroud: shroud::Paint::new(),
            events: events::Events::new(),
        })
    }
}

pub fn setup(
    mut commands: Commands,
    mut radar: ResMut<Radar>,
    data: Res<UiData>,
    mut images: ResMut<Assets<Image>>,
) {
    let data = data.into_inner();
    view_box::setup(&mut commands, &mut images);
    events::setup(&mut commands, &mut images, data);
    let mut image = Image::new(
        Extent3d {
            width: u32::from(RASTER_SIZE),
            height: u32::from(RASTER_SIZE),
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        radar.terrain.clone(),
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::linear();
    let image = images.add(image);
    radar.image = Some(image.clone());
    let area = data.windows["ControlBar.wnd:LeftHUD"];
    commands.spawn((
        Display,
        Layer::Game,
        ImageNode::new(image).with_mode(NodeImageMode::Stretch),
        node(area),
        ZIndex(2),
    ));
}

fn node(area: Rect) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: percent(area.min.x / 8.0),
        top: percent(area.min.y / 6.0),
        width: percent(area.width() / 8.0),
        height: percent(area.height() / 6.0),
        ..default()
    }
}

// SH GameUtility::localPlayerHasRadar uses the local observer even while following
// a combat player; the selected player still controls radar shroud and blips.
fn has_local_radar(battle: &Match) -> bool {
    let owner = if battle.observing_from_start() {
        battle.simulation.observer_viewer()
    } else {
        0
    };
    battle.simulation.has_radar(owner)
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct RadarView<'w, 's> {
    scripts: Option<Res<'w, crate::world::shell_presentation::Settings>>,
    data: Res<'w, UiData>,
    window: Single<'w, 's, &'static Window, With<PrimaryWindow>>,
}

pub fn update(
    mut radar: ResMut<Radar>,
    view: RadarView,
    battle: ResMut<Match>,
    results: Res<crate::playtest_ui::ResultsScreen>,
    controls: Option<Res<crate::playtest_ui::replay_controls::Controls>>,
    mut images: ResMut<Assets<Image>>,
    mut display: Single<(&mut Node, &mut Visibility), With<Display>>,
) {
    let RadarView {
        scripts,
        data,
        window,
    } = view;
    let battle = battle.into_inner();
    let data = data.into_inner();
    let results = results.into_inner();
    let window = window.into_inner();
    let viewed = battle.viewed_player();
    let visible = battle.started
        && !results.scores()
        // ToggleControlBar hides LeftHUD. This system runs after generic layer
        // visibility and must not re-show the radar while the bar is hidden.
        && controls
            .map(Res::into_inner)
            .is_none_or(crate::playtest_ui::replay_controls::Controls::bar_visible)
        && scripts.is_none_or(|s| s.enabled(crate::world::shell_presentation::Switch::Radar))
        && has_local_radar(battle);
    let game = &mut battle.simulation;
    radar.refresh_bridge_terrain(game, battle.generation);
    display.1.set_if_neq(if visible {
        Visibility::Visible
    } else {
        Visibility::Hidden
    });
    if !visible {
        return;
    }
    let bounds = area(data, window, radar.world);
    display.0.set_if_neq(Node {
        position_type: PositionType::Absolute,
        left: px(bounds.min.x),
        top: px(bounds.min.y),
        width: px(bounds.width()),
        height: px(bounds.height()),
        ..default()
    });
    let radar = radar.as_mut();
    radar
        .shroud
        .refresh(game, viewed, battle.generation, radar.world);
    if radar.generation != Some(battle.generation)
        || radar.viewer != Some(viewed)
        || (game.tick.is_multiple_of(6) && radar.last_overlay != Some(game.tick))
    {
        radar.generation = Some(battle.generation);
        radar.last_overlay = Some(game.tick);
        radar.viewer = Some(viewed);
        radar.refresh_objects(game, viewed);
    }
    let Some(handle) = radar.image.as_ref() else {
        return;
    };
    for y in 0..RASTER_SIZE {
        for x in 0..RASTER_SIZE {
            let index = (usize::from(LAST_RASTER_PIXEL - y) * usize::from(RASTER_SIZE)
                + usize::from(x))
                * 4;
            let factor = u16::from(radar.shroud.factor(x, y));
            let color = if radar.overlay[index + 3] != 0 {
                [
                    radar.overlay[index],
                    radar.overlay[index + 1],
                    radar.overlay[index + 2],
                ]
            } else {
                radar.bridges.terrain_color(&radar.terrain, index)
            };
            for (channel, value) in color.into_iter().enumerate() {
                radar.pixels[index + channel] =
                    u8::try_from(u16::from(value) * factor / 255).expect("radar blend");
            }
            radar.pixels[index + 3] = 255;
        }
    }
    upload(&mut images, handle, &radar.pixels);
}

fn upload(images: &mut Assets<Image>, handle: &Handle<Image>, pixels: &[u8]) {
    if images
        .get(handle)
        .is_some_and(|image| image.data.as_deref() != Some(pixels))
    {
        images
            .get_mut(handle)
            .expect("existing radar image")
            .data
            .as_mut()
            .expect("CPU radar texture")
            .copy_from_slice(pixels);
    }
}

impl Radar {
    fn refresh_objects(&mut self, game: &generals_sim::skirmish::Skirmish, viewed: usize) {
        self.overlay.fill(0);
        // Radar lists prepend newly registered objects; local list draws last.
        for local in [false, true] {
            let mut ordered: Vec<_> = game.entities.iter().enumerate().rev().collect();
            ordered.sort_by_key(|(_, actor)| {
                priority(&game.catalog[actor.type_index].sight.radar_priority)
            });
            for (id, actor) in ordered {
                let unit = &game.catalog[actor.type_index];
                if !actor.alive()
                    || (actor.owner == viewed) != local
                    || matches!(unit.sight.radar_priority, RadarPriority::None)
                    || (matches!(unit.sight.radar_priority, RadarPriority::LocalUnit)
                        && actor.owner != viewed)
                    || !matches!(
                        game.visibility_status(viewed, id),
                        Status::Clear | Status::Partial
                    )
                {
                    continue;
                }
                let color = game
                    .player_colors
                    .get(game.apparent_disguise_owner(id, viewed))
                    .copied()
                    .flatten()
                    .and_then(|color| self.colors.get(color))
                    .copied()
                    .unwrap_or([255; 3]);
                let point = Vec2::from_array(actor.position) / self.world * f32::from(RASTER_SIZE);
                let Some([x, y]) = pixel(point) else {
                    continue;
                };
                for [column, row] in [[x, y], [x, y + 1], [x + 1, y + 1], [x + 1, y]] {
                    if column < RASTER_SIZE && row < RASTER_SIZE {
                        let index = (usize::from(LAST_RASTER_PIXEL - row)
                            * usize::from(RASTER_SIZE)
                            + usize::from(column))
                            * 4;
                        self.overlay[index..index + 4]
                            .copy_from_slice(&[color[0], color[1], color[2], 255]);
                    }
                }
            }
        }
    }
}

const fn priority(priority: &RadarPriority) -> u8 {
    match priority {
        RadarPriority::None => 0,
        RadarPriority::Structure => 1,
        RadarPriority::Unit => 2,
        RadarPriority::LocalUnit => 3,
    }
}

pub fn input(
    view: RadarView,
    controls: Option<Res<crate::playtest_ui::replay_controls::Controls>>,
    mut battle: ResMut<Match>,
    mut pointer: ResMut<Mouse>,
    mut rig: ResMut<CameraRig>,
    radar: Res<Radar>,
    buttons: Res<ButtonInput<MouseButton>>,
) {
    let RadarView {
        scripts,
        data,
        window,
    } = view;
    let radar = radar.into_inner();
    let data = data.into_inner();
    let window = window.into_inner();
    let buttons = buttons.into_inner();
    if controls
        .map(Res::into_inner)
        .is_some_and(|controls| !controls.bar_visible())
        || !battle.in_game()
        || battle.paused
        || battle.simulation.end_game_at.is_some()
        || scripts.is_some_and(|s| !s.enabled(crate::world::shell_presentation::Switch::Radar))
        || !has_local_radar(&battle)
        || buttons.pressed(MouseButton::Middle)
    {
        return;
    }
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    let Some(point) = radar.mouse_world(data, window, cursor) else {
        return;
    };
    let left = buttons.just_pressed(MouseButton::Left);
    let right = buttons.just_pressed(MouseButton::Right);
    if !left && !right {
        return;
    }
    let look = battle.selected.is_empty()
        || (pointer.alternate_mouse() && left)
        || (!pointer.alternate_mouse() && right);
    if look {
        rig.focus = point * SOURCE_TO_RENDER;
        return;
    }
    if !battle.local_player_active() {
        return;
    }
    if matches!(
        pointer.pending_command,
        CommandMode::Power {
            target_object: false,
            ..
        }
    ) {
        let height = battle.simulation.ground_height(point.to_array());
        crate::input::targeted_power(&mut battle, &mut pointer, point.extend(height), None);
        return;
    }
    if matches!(pointer.pending_command, CommandMode::Rally) {
        let height = battle.simulation.ground_height(point.to_array());
        crate::input::rally_order(&mut battle, &mut pointer, point.extend(height));
        return;
    }
    let ids = battle.selected.clone();
    let response = crate::source_audio::VoiceRequest::new(
        &battle.simulation,
        &ids,
        crate::source_audio::Voice::Move,
        false,
    );
    let succeeded = if matches!(pointer.pending_command, CommandMode::AttackMove) {
        let mut success = false;
        for id in ids {
            success |= battle.simulation.attack_move(id, point.to_array()).is_ok();
        }
        success
    } else if matches!(pointer.pending_command, CommandMode::Normal) {
        battle
            .simulation
            .group_move_to(&ids, point.to_array(), false)
            .is_ok()
    } else {
        false
    };
    if succeeded {
        pointer.voices.push(response);
        pointer.move_hints.push(point.to_array());
        pointer.pending_command = CommandMode::Normal;
    }
}

impl Radar {
    pub fn mouse_world(&self, data: &UiData, window: &Window, cursor: Vec2) -> Option<Vec2> {
        projection::mouse_world(
            cursor * window.scale_factor(),
            full_area(data, window),
            self.world,
        )
    }
}

fn area(data: &UiData, window: &Window, world: Vec2) -> Rect {
    let full = full_area(data, window);
    let fitted = projection::fit(
        Rect::from_corners(full.min + Vec2::ONE, full.max - Vec2::ONE),
        world,
    );
    Rect::from_corners(
        fitted.min / window.scale_factor(),
        fitted.max / window.scale_factor(),
    )
}

fn full_area(data: &UiData, window: &Window) -> Rect {
    let source = data.windows["ControlBar.wnd:LeftHUD"];
    let scale = Vec2::new(
        window.width() / UI_DESIGN_WIDTH,
        window.height() / UI_DESIGN_HEIGHT,
    ) * window.scale_factor();
    Rect::from_corners((source.min * scale).trunc(), (source.max * scale).trunc())
}

fn pixel(point: Vec2) -> Option<[u16; 2]> {
    if point.min_element() < 0.0 || point.max_element() >= f32::from(RASTER_SIZE) {
        return None;
    }
    Some([u16::from(byte(point.x)), u16::from(byte(point.y))])
}

pub fn byte(value: f32) -> u8 {
    // Both radar coordinates and channels truncate fractional values.
    value.clamp(0.0, f32::from(u8::MAX)).to_u8().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::asset::{AssetApp, AssetPlugin};

    #[test]
    fn raster_bytes_truncate_at_every_channel_boundary_and_saturate() {
        for channel in 1..=u8::MAX {
            let threshold = f32::from(channel);
            assert_eq!(byte(threshold.next_down()), channel - 1);
            assert_eq!(byte(threshold), channel);
        }
        assert_eq!(byte(-1.0), 0);
        assert_eq!(byte(f32::NAN), 0);
        assert_eq!(byte(f32::INFINITY), 255);
    }

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/radar/visibility_tests.rs"
    ));

    #[test]
    fn unchanged_radar_pixels_do_not_upload_but_blip_and_fog_changes_do() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>();
        let original = [100, 80, 60, 255, 0, 0, 0, 255];
        let image = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(Image::new(
                Extent3d {
                    width: 2,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                original.to_vec(),
                TextureFormat::Rgba8Unorm,
                RenderAssetUsages::default(),
            ));
        app.update();
        app.world_mut()
            .resource_mut::<Messages<AssetEvent<Image>>>()
            .clear();
        for pixels in [
            original,
            [255, 0, 0, 255, 0, 0, 0, 255],
            [127, 0, 0, 255, 0, 0, 0, 255],
        ] {
            let changed = app
                .world()
                .resource::<Assets<Image>>()
                .get(&image)
                .unwrap()
                .data
                .as_deref()
                != Some(pixels.as_slice());
            upload(&mut app.world_mut().resource_mut(), &image, &pixels);
            app.update();
            let events = app
                .world_mut()
                .resource_mut::<Messages<AssetEvent<Image>>>()
                .drain()
                .filter(|event| matches!(event, AssetEvent::Modified { id } if *id == image.id()))
                .count();
            assert_eq!(events, usize::from(changed));
            assert_eq!(
                app.world()
                    .resource::<Assets<Image>>()
                    .get(&image)
                    .unwrap()
                    .data
                    .as_deref(),
                Some(pixels.as_slice())
            );
            upload(&mut app.world_mut().resource_mut(), &image, &pixels);
            app.update();
            assert!(
                !app.world_mut()
                    .resource_mut::<Messages<AssetEvent<Image>>>()
                    .drain()
                    .any(|event| matches!(event, AssetEvent::Modified { .. }))
            );
        }
    }
}
