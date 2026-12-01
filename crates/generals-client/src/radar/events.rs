//! Original 64-entry Radar event ring and W3D generic triangle drawing.
use super::{Display, Radar, area, projection};
use crate::{control_bar::UiData, playtest::Match, playtest_ui::Layer, source_audio::SourceAudio};
use bevy::{
    asset::RenderAssetUsages,
    ecs::system::SystemParam,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    ui::FocusPolicy,
    window::PrimaryWindow,
};
use generals_sim::skirmish::visibility::AttackKind;
use std::collections::BTreeSet;

#[derive(PartialEq)]
enum Kind {
    Construction,
    Information,
    Infiltration,
    UnderAttack,
    Upgrade,
    BattlePlan([u8; 3]),
    StealthDiscovered,
    StealthNeutralized,
}

struct Event {
    created: u64,
    active: bool,
    radar: Vec2,
    world: Vec2,
    sound_played: bool,
    kind: Kind,
}
pub(super) struct Events {
    slots: [Option<Event>; 64],
    next: usize,
    generation: Option<u32>,
    seen_attacks: BTreeSet<(u64, u64)>,
    seen_detection: BTreeSet<(u64, usize, usize)>,
    glow_remaining: u16,
    glow_enabled: bool,
}
impl Events {
    pub(super) fn new() -> Self {
        Self {
            slots: std::array::from_fn(|_| None),
            next: 0,
            generation: None,
            seen_attacks: BTreeSet::new(),
            seen_detection: BTreeSet::new(),
            glow_remaining: 0,
            glow_enabled: true,
        }
    }
    pub(super) fn reset(&mut self, generation: u32) {
        if self.generation != Some(generation) {
            self.slots.iter_mut().for_each(|slot| *slot = None);
            self.next = 0;
            self.seen_attacks.clear();
            self.seen_detection.clear();
            self.glow_remaining = 0;
            self.glow_enabled = true;
            self.generation = Some(generation);
        }
    }
    pub(super) fn upgrade(&mut self, point: Vec2, world: Vec2, frame: u64) {
        self.create(point, world, frame, Kind::Upgrade);
    }
    pub(super) fn battle_plan(&mut self, point: Vec2, world: Vec2, frame: u64, color: [u8; 3]) {
        self.create(point, world, frame, Kind::BattlePlan(color));
    }
    pub(super) fn infiltrate(&mut self, point: Vec2, world: Vec2, frame: u64) {
        self.create(point, world, frame, Kind::Infiltration);
    }
    pub(super) fn information(&mut self, point: Vec2, world: Vec2, frame: u64) {
        self.create(point, world, frame, Kind::Information);
    }
    pub(super) fn construction(&mut self, point: Vec2, world: Vec2, frame: u64) {
        self.create(point, world, frame, Kind::Construction);
    }
    fn attack(&mut self, point: Vec2, world: Vec2, frame: u64) -> bool {
        let accepted = self.try_event(point, world, frame, Kind::UnderAttack);
        if accepted {
            self.glow_remaining = 150;
            self.glow_enabled = false;
        }
        accepted
    }
    const fn advance_glow(&mut self) {
        if self.glow_remaining == 0 {
            return;
        }
        self.glow_remaining -= 1;
        if self.glow_remaining == 0 {
            self.glow_enabled = true;
        } else if self.glow_remaining.is_multiple_of(15) {
            self.glow_enabled = !self.glow_enabled;
        }
    }
    fn try_event(&mut self, point: Vec2, world: Vec2, frame: u64, kind: Kind) -> bool {
        // PRESERVE_RADAR_WARNING_SUPPRESSION=1 makes attack suppression map-wide.
        // All other tryEvent call sites use the source's 250-world-unit radius.
        if self.slots.iter().flatten().any(|event| {
            event.kind == kind
                && (matches!(kind, Kind::UnderAttack)
                    || event.world.distance_squared(point) <= 250.0 * 250.0)
                && frame.saturating_sub(event.created) < 300
        }) {
            return false;
        }
        self.create(point, world, frame, kind);
        true
    }
    fn create(&mut self, point: Vec2, world: Vec2, frame: u64, kind: Kind) {
        self.slots[self.next] = Some(Event {
            created: frame,
            active: true,
            world: point,
            radar: (point / (world / 128.0))
                .trunc()
                .clamp(Vec2::ZERO, Vec2::splat(127.0)),
            sound_played: false,
            kind,
        });
        self.next = (self.next + 1) % self.slots.len();
    }
    fn play_sounds(&mut self, audio: &mut SourceAudio) {
        for event in self.slots.iter_mut().flatten().filter(|event| event.active) {
            if !event.sound_played {
                audio.ui("RadarEvent");
                event.sound_played = true;
            }
        }
    }

    fn expire(&mut self, frame: u64) {
        for slot in &mut self.slots {
            // Radar::update uses > dieFrame and ignores zero createFrame.
            if slot
                .as_ref()
                .is_some_and(|event| event.created != 0 && frame > event.created + 120)
            {
                slot.as_mut().expect("expired radar event").active = false;
            }
        }
    }
}
#[derive(Component)]
pub struct Edge {
    slot: usize,
    side: usize,
    gradient: Handle<Image>,
}
#[derive(Component)]
struct Clip;
#[derive(Component)]
struct Glow;
pub(super) fn setup(commands: &mut Commands, images: &mut Assets<Image>, data: &UiData) {
    commands.spawn((
        Glow,
        Layer::Game,
        data.image(&data.schemes[0].attack[0]),
        super::node(data.schemes[0].attack_area),
        ZIndex(6),
    ));
    let parent = commands
        .spawn((
            Clip,
            Layer::Game,
            Node {
                overflow: Overflow::clip(),
                ..default()
            },
            Visibility::Hidden,
            FocusPolicy::Pass,
            ZIndex(5),
        ))
        .id();
    let make_image = |pixels| {
        let mut image = Image::new(
            Extent3d {
                width: 2,
                height: 1,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            pixels,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        image.sampler = ImageSampler::linear();
        image
    };
    for slot in 0..64 {
        let image = images.add(make_image(vec![0, 255, 255, 255, 128, 255, 255, 255]));
        for side in 0..3 {
            commands.spawn((
                Edge {
                    slot,
                    side,
                    gradient: image.clone(),
                },
                Layer::Game,
                ImageNode::new(image.clone()).with_mode(NodeImageMode::Stretch),
                Node::default(),
                UiTransform::default(),
                Visibility::Hidden,
                FocusPolicy::Pass,
                ZIndex(5),
                ChildOf(parent),
            ));
        }
    }
}

type EdgeView = (
    &'static Edge,
    &'static mut Node,
    &'static mut UiTransform,
    &'static mut ImageNode,
    &'static mut Visibility,
);
type ClipView = (&'static mut Node, &'static mut Visibility);

type ClipOutput<'w, 's> = Single<'w, 's, ClipView, (With<Clip>, Without<Display>, Without<Glow>)>;
type EdgeOutput<'w, 's> = Query<'w, 's, EdgeView, (Without<Display>, Without<Clip>, Without<Glow>)>;
type GlowOutput<'w, 's> = Single<
    'w,
    's,
    (&'static mut Node, &'static mut ImageNode),
    (With<Glow>, Without<Clip>, Without<Display>),
>;

#[derive(SystemParam)]
pub struct Output<'w, 's> {
    parent: ClipOutput<'w, 's>,
    edges: EdgeOutput<'w, 's>,
    glow: GlowOutput<'w, 's>,
    audio: ResMut<'w, SourceAudio>,
    images: ResMut<'w, Assets<Image>>,
    messages: Option<ResMut<'w, crate::notifications::Notifications>>,
}

pub fn update(
    mut radar: ResMut<Radar>,
    battle: Res<Match>,
    data: Res<UiData>,
    window: Single<&Window, With<PrimaryWindow>>,
    display: Single<&Visibility, With<Display>>,
    output: Output,
) {
    let Output {
        mut parent,
        mut edges,
        mut glow,
        mut audio,
        mut images,
        mut messages,
    } = output;
    let window = window.into_inner();
    let battle = battle.into_inner();
    let data = data.into_inner();
    let display = display.into_inner();
    let factor = window.scale_factor();
    let logical = area(data, window, radar.world);
    let bounds = Rect::from_corners(logical.min * factor, logical.max * factor);
    radar.events.reset(battle.generation);
    radar.events.expire(battle.simulation.tick);
    let world = radar.world;
    attack_feedback(
        &mut radar.events,
        world,
        battle,
        data,
        &mut audio,
        messages.as_deref_mut(),
    );
    detection_feedback(
        &mut radar.events,
        world,
        battle,
        data,
        &mut audio,
        messages.as_deref_mut(),
    );
    radar.events.advance_glow();
    let scheme = &data.schemes[crate::playtest_ui::control_bar_index(&battle.simulation)];
    glow.0.set_if_neq(super::node(scheme.attack_area));
    let image = data.image(&scheme.attack[usize::from(!radar.events.glow_enabled)]);
    if glow.1.image != image.image || glow.1.rect != image.rect {
        *glow.1 = image;
    }
    let visible = battle.started && *display == Visibility::Visible;
    parent.0.set_if_neq(clip_node(logical));
    *parent.1 = if visible {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    if visible {
        radar.events.play_sounds(&mut audio);
    }
    for (edge, mut node, mut transform, mut image, mut visibility) in &mut edges {
        *visibility = Visibility::Hidden;
        if !visible {
            continue;
        }
        let Some(event) = radar.events.slots[edge.slot]
            .as_ref()
            .filter(|event| event.active)
        else {
            continue;
        };
        let (points, alpha) = triangle(event.radar, event.created, battle.simulation.tick, bounds);
        let Some([start, end]) =
            projection::clip([points[edge.side], points[(edge.side + 1) % 3]], bounds)
        else {
            continue;
        };
        let start = (start - bounds.min) / factor;
        let end = (end - bounds.min) / factor;
        let delta = end - start;
        if delta.length_squared() == 0.0 {
            continue;
        }
        let rect =
            Rect::from_center_size((start + end) * 0.5, Vec2::new(delta.length(), 1.0 / factor));
        *node = Node {
            position_type: PositionType::Absolute,
            left: px(rect.min.x),
            top: px(rect.min.y),
            width: px(rect.width()),
            height: px(rect.height()),
            ..default()
        };
        transform.rotation = Rot2::radians(delta.y.atan2(delta.x));
        let colors = colors(&event.kind);
        let texture = images.get(&edge.gradient).expect("radar event gradient");
        if texture.data.as_deref() != Some(colors.as_slice()) {
            images
                .get_mut(&edge.gradient)
                .expect("radar event gradient")
                .data = Some(colors.to_vec());
        }
        image.image = edge.gradient.clone();
        image.color = Color::srgba_u8(255, 255, 255, alpha);
        *visibility = Visibility::Visible;
    }
}

fn clip_node(logical: Rect) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(logical.min.x),
        top: px(logical.min.y),
        width: px(logical.width()),
        height: px(logical.height()),
        overflow: Overflow::clip(),
        ..default()
    }
}

fn attack_feedback(
    events: &mut Events,
    world: Vec2,
    battle: &Match,
    data: &UiData,
    audio: &mut SourceAudio,
    mut messages: Option<&mut crate::notifications::Notifications>,
) {
    events
        .seen_attacks
        .retain(|&(frame, _)| frame + 1 >= battle.simulation.tick);
    for event in &battle.simulation.presentation.radar_attack_events {
        if !events.seen_attacks.insert((event.frame, event.serial))
            // SH Object::attemptDamage checks isLocallyControlled, not isLocallyViewed.
            || event.owner != 0
        {
            continue;
        }
        if events.attack(
            Vec2::new(event.position[0], event.position[1]),
            world,
            event.frame,
        ) {
            let label = match event.kind {
                AttackKind::Unit => "RADAR:UnitUnderAttack",
                AttackKind::Harvester => "RADAR:HarvesterUnderAttack",
                AttackKind::Structure => "RADAR:StructureUnderAttack",
                AttackKind::Other => "RADAR:UnderAttack",
            };
            if let Some(messages) = messages.as_deref_mut() {
                messages.add(data.label(label).to_owned(), event.frame);
            }
            audio.radar_attack_warning(
                &event.kind,
                event.owner,
                battle
                    .simulation
                    .allied(battle.observer_player.unwrap_or(0), event.owner),
            );
        }
    }
}

fn detection_feedback(
    events: &mut Events,
    world: Vec2,
    battle: &Match,
    data: &UiData,
    audio: &mut SourceAudio,
    mut messages: Option<&mut crate::notifications::Notifications>,
) {
    events
        .seen_detection
        .retain(|&(frame, _, _)| frame + 1 >= battle.simulation.tick);
    for event in &battle.simulation.presentation.stealth_events {
        let generals_sim::skirmish::stealth::Event::Detection {
            detector,
            target,
            frame,
            detector_owner,
            target_owner,
            position,
            opposed,
        } = event
        else {
            continue;
        };
        if !events.seen_detection.insert((*frame, *detector, *target)) || !*opposed {
            continue;
        }
        let viewer = battle.observer_player.unwrap_or(0);
        let discovered = *detector_owner == viewer;
        if !discovered && *target_owner != viewer {
            continue;
        }
        let unit = &battle.simulation.catalog[battle.simulation.entities[*target].type_index];
        let mine = unit
            .kind_of
            .iter()
            .any(|flag| matches!(flag.as_str(), "MINE" | "BOOBY_TRAP" | "DEMOTRAP"));
        let kind = if discovered {
            Kind::StealthDiscovered
        } else {
            Kind::StealthNeutralized
        };
        let point = Vec2::new(position[0], position[1]);
        let feedback = if discovered || mine {
            events.try_event(point, world, *frame, kind)
        } else {
            events.create(point, world, *frame, kind);
            true
        };
        if feedback {
            if let Some(messages) = messages.as_deref_mut() {
                messages.add(
                    data.label(if discovered {
                        "MESSAGE:StealthDiscovered"
                    } else {
                        "MESSAGE:StealthNeutralized"
                    })
                    .to_owned(),
                    *frame,
                );
            }
            audio.radar_detection_warning(
                battle.simulation.entities[*target].type_index,
                discovered,
            );
        }
    }
}

fn colors(kind: &Kind) -> [u8; 8] {
    let [first, second] = match kind {
        Kind::Construction => [[128, 128, 255], [128, 255, 255]],
        Kind::Information => [[255, 255, 0], [255, 255, 128]],
        Kind::Infiltration => [[0, 255, 255], [128, 255, 255]],
        Kind::UnderAttack => [[255, 0, 0], [255, 128, 128]],
        Kind::Upgrade => [[128, 0, 64], [255, 185, 220]],
        Kind::BattlePlan(color) => [
            *color,
            color.map(|channel| channel - super::byte(f32::from(channel) * 0.75)),
        ],
        Kind::StealthDiscovered | Kind::StealthNeutralized => [[0, 255, 0], [0, 128, 0]],
    };
    [
        first[0], first[1], first[2], 255, second[0], second[1], second[2], 255,
    ]
}

fn triangle(center: Vec2, created: u64, frame: u64, bounds: Rect) -> ([Vec2; 3], u8) {
    let age = u16::try_from(frame.saturating_sub(created).min(u64::from(u16::MAX)))
        .expect("bounded radar event age");
    let fraction = f32::from(age) / 45.0;
    let size = (bounds.width().trunc() / 2.0 * (1.0 - fraction))
        .trunc()
        .max(6.0);
    let rotation = std::f32::consts::TAU * fraction;
    let points = [
        0.0,
        std::f32::consts::TAU / 3.0,
        -std::f32::consts::TAU / 3.0,
    ]
    .map(|angle| {
        let angle = angle - rotation;
        let point = (center + Vec2::new(angle.cos(), angle.sin()) * size).trunc();
        bounds.min + (Vec2::new(point.x, 127.0 - point.y) * bounds.size().trunc() / 128.0).trunc()
    });
    let alpha = if age <= 105 {
        255
    } else {
        super::byte(255.0 * (1.0 - f32::from(age - 105) / 15.0))
    };
    (points, alpha)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    #[test]
    #[ignore = "requires original game installation"]
    fn observed_enemy_does_not_replace_local_owner_under_attack_admission() {
        use generals_sim::skirmish::visibility::AttackWarning;
        let (assets, mut battle) = crate::cleanup_verification::tests::installed();
        battle.observer_player = Some(1);
        let options = generals_assets::game_root()
            .unwrap()
            .join("UserData/Options.ini");
        let ui = crate::control_bar::load(&assets, &battle.simulation.catalog, &options).unwrap();
        let mut audio =
            crate::source_audio::load(&assets, &battle.simulation.catalog, &options).unwrap();
        let mut events = Events::new();
        for (serial, owner) in [1, 0].into_iter().enumerate() {
            battle
                .simulation
                .presentation
                .radar_attack_events
                .push(AttackWarning {
                    frame: battle.simulation.tick,
                    serial: u64::try_from(serial).unwrap(),
                    owner,
                    position: [[100.0, 100.0, 0.0], [300.0, 100.0, 0.0]][owner],
                    kind: AttackKind::Structure,
                });
        }
        attack_feedback(
            &mut events,
            Vec2::splat(1000.0),
            &battle,
            &ui,
            &mut audio,
            None,
        );
        let accepted: Vec<_> = events.slots.iter().flatten().collect();
        assert_eq!(accepted.len(), 1);
        assert_eq!(accepted[0].world, Vec2::splat(100.0));
        assert!(accepted[0].kind == Kind::UnderAttack);
        assert_eq!(events.glow_remaining, 150);
    }

    fn scaled_marker_world() -> (World, Rect) {
        let (assets, mut battle) = crate::cleanup_verification::tests::installed();
        let map = generals_assets::map::MapData::parse(
            &assets.read(crate::playtest::MAP_NAME).unwrap().bytes,
        )
        .unwrap();
        let terrain = crate::terrain::Terrain::new(map.heightmap, map.tiles, true, true).unwrap();
        let options = generals_assets::game_root()
            .unwrap()
            .join("UserData/Options.ini");
        let ui = crate::control_bar::load(&assets, &battle.simulation.catalog, &options).unwrap();
        let audio =
            crate::source_audio::load(&assets, &battle.simulation.catalog, &options).unwrap();
        let mut radar = Radar::load(&assets, &terrain, &map.triggers).unwrap();
        battle.started = true;
        battle.simulation.tick = 12;
        let frame = battle.simulation.tick;
        radar.events.reset(battle.generation);
        radar
            .events
            .infiltrate(radar.world * 0.5, radar.world, frame - 12);
        let mut window = Window::default();
        window.resolution.set_scale_factor_override(Some(2.0));
        let logical = area(&ui, &window, radar.world);
        let mut world = World::new();
        world.insert_resource(battle);
        world.insert_resource(ui);
        world.insert_resource(audio);
        world.insert_resource(radar);
        world.insert_resource(Assets::<Image>::default());
        world.spawn((window, PrimaryWindow));
        world.run_system_once(super::super::setup).unwrap();
        *world
            .query_filtered::<&mut Visibility, With<Display>>()
            .single_mut(&mut world)
            .unwrap() = Visibility::Visible;
        world.run_system_once(update).unwrap();
        (world, logical)
    }
    #[ignore = "requires original game installation"]
    #[test]
    fn marker_update_keeps_rotated_lines_local_to_clipped_radar_at_double_scale() {
        let (mut world, logical) = scaled_marker_world();
        let mut map = world.query_filtered::<&ImageNode, With<Display>>();
        // W3DRadar fits the world aspect once, then stretches its 128-square
        // texture across those bounds shared by events and the view rectangle.
        assert_eq!(
            map.single(&world).unwrap().image_mode,
            NodeImageMode::Stretch
        );
        let mut parents = world.query_filtered::<&Node, With<Clip>>();
        let parent = parents.single(&world).unwrap();
        assert_eq!(parent.left, px(logical.min.x));
        assert_eq!(parent.top, px(logical.min.y));
        assert_eq!(parent.width, px(logical.width()));
        assert_eq!(parent.height, px(logical.height()));
        assert_eq!(parent.overflow, Overflow::clip());
        let mut lines = world
            .query_filtered::<(&Node, &UiTransform, &Visibility, &ChildOf, &ImageNode), With<Edge>>(
            );
        let mut visible = 0;
        let mut long_lines = 0;
        for (node, transform, visibility, parent, image) in lines.iter(&world) {
            if *visibility != Visibility::Visible {
                continue;
            }
            visible += 1;
            assert!(world.get::<Clip>(parent.parent()).is_some());
            let (Val::Px(left), Val::Px(top), Val::Px(width), Val::Px(height)) =
                (node.left, node.top, node.width, node.height)
            else {
                panic!("radar line must use pixel coordinates")
            };
            // Auto preserves the two-pixel texture's aspect and extracts only
            // a two-pixel dash. Stretch must fill the original line rectangle.
            assert_eq!(image.image_mode, NodeImageMode::Stretch);
            assert_eq!(height.to_bits(), 0.5_f32.to_bits());
            if width > 1.0 {
                long_lines += 1;
            }
            let center = Vec2::new(width.mul_add(0.5, left), height.mul_add(0.5, top));
            let delta = transform.rotation * Vec2::new(width * 0.5, 0.0);
            for point in [center - delta, center + delta] {
                // Rotation reconstructs the clipped endpoints within float rounding.
                assert!(point.cmpge(Vec2::splat(-0.0001)).all());
                assert!(point.cmple(logical.size() + Vec2::splat(0.0001)).all());
            }
        }
        assert!(visible > 0);
        assert!(long_lines > 0);
    }
    #[test]
    fn infiltration_outside_map_clamps_to_original_radar_boundary() {
        let mut events = Events::new();
        events.infiltrate(Vec2::new(-20.0, 1040.0), Vec2::splat(1000.0), 2);
        assert_eq!(
            events.slots[0].as_ref().unwrap().radar,
            Vec2::new(0.0, 127.0)
        );
    }

    #[ignore = "requires original game installation"]
    #[test]
    fn same_frame_capture_warnings_each_create_one_marker_across_repeated_client_updates() {
        let (mut world, _) = scaled_marker_world();
        let root = generals_assets::game_root().unwrap();
        let assets = generals_assets::virtual_assets::VirtualAssets::for_zero_hour(
            root.join("GameData/Command and Conquer Generals"),
            root.join("GameData/Command and Conquer Generals Zero Hour"),
        )
        .unwrap();
        world.insert_resource(crate::notifications::load(&assets).unwrap());
        let before = world
            .resource::<Radar>()
            .events
            .slots
            .iter()
            .flatten()
            .count();
        let mut battle = world.resource_mut::<Match>();
        let frame = battle.simulation.tick;
        for ordinal in [100, 101] {
            battle.simulation.presentation.capture_events.push(
                generals_sim::skirmish::CaptureEvent {
                    object: 0,
                    target: 0,
                    owner: 0,
                    frame,
                    ordinal,
                    effect: generals_sim::skirmish::CaptureEffect::Infiltrated([100.0, 100.0, 0.0]),
                },
            );
        }
        let mut schedule = Schedule::default();
        schedule.add_systems(crate::hijacker_feedback::record);
        schedule.run(&mut world);
        schedule.run(&mut world);
        assert_eq!(
            world
                .resource::<Radar>()
                .events
                .slots
                .iter()
                .flatten()
                .count(),
            before + 2
        );
    }
    #[test]
    fn under_attack_warning_remains_suppressed_after_visual_expiry_until_exact_ten_seconds() {
        let mut events = Events::new();
        assert!(events.attack(Vec2::splat(20.0), Vec2::splat(1280.0), 10));
        events.expire(131);
        assert!(!events.slots[0].as_ref().unwrap().active);
        // Selected PRESERVE_RADAR_WARNING_SUPPRESSION=1 is map-wide.
        assert!(!events.attack(Vec2::splat(1200.0), Vec2::splat(1280.0), 309));
        assert!(events.attack(Vec2::splat(1200.0), Vec2::splat(1280.0), 310));
        events.reset(2);
        assert!(events.attack(Vec2::splat(20.0), Vec2::splat(1280.0), 12));
    }
    #[test]
    fn stealth_feedback_suppresses_nearby_same_kind_but_not_distant_or_other_kind() {
        let mut events = Events::new();
        let world = Vec2::splat(3000.0);
        assert!(events.try_event(Vec2::splat(500.0), world, 10, Kind::StealthDiscovered));
        events.expire(131);
        assert!(!events.try_event(Vec2::new(750.0, 500.0), world, 309, Kind::StealthDiscovered));
        assert!(events.try_event(Vec2::new(751.0, 500.0), world, 309, Kind::StealthDiscovered));
        assert!(events.try_event(Vec2::splat(500.0), world, 309, Kind::StealthNeutralized));
        assert!(events.try_event(Vec2::splat(500.0), world, 310, Kind::StealthDiscovered));
    }
    #[test]
    fn original_attack_glow_starts_highlighted_toggles_each_fifteen_updates_and_stops_at_150() {
        let mut events = Events::new();
        assert!(events.attack(Vec2::ZERO, Vec2::splat(1000.0), 10));
        assert!(!events.glow_enabled);
        for _ in 0..14 {
            events.advance_glow();
        }
        assert!(!events.glow_enabled);
        events.advance_glow();
        assert!(events.glow_enabled);
        for _ in 0..15 {
            events.advance_glow();
        }
        assert!(!events.glow_enabled);
        for _ in 0..120 {
            events.advance_glow();
        }
        assert!(events.glow_enabled);
        assert_eq!(events.glow_remaining, 0);
        assert_eq!(
            colors(&Kind::BattlePlan([255, 128, 1])),
            [255, 128, 1, 255, 64, 32, 1, 255]
        );
    }
    #[test]
    fn ring_replaces_oldest_at_sixty_four_and_exact_deadline_stays_active() {
        let mut events = Events::new();
        events.reset(7);
        for frame in 1..=65 {
            events.infiltrate(Vec2::splat(500.0), Vec2::splat(1000.0), frame);
        }
        assert_eq!(events.slots.iter().flatten().count(), 64);
        assert_eq!(events.slots[0].as_ref().unwrap().created, 65);
        events.expire(122);
        assert_eq!(events.slots.iter().flatten().count(), 64);
        events.expire(123);
        assert_eq!(
            events
                .slots
                .iter()
                .flatten()
                .filter(|event| event.active)
                .count(),
            63
        );
        events.reset(8);
        assert!(events.slots.iter().all(Option::is_none));
        assert_eq!(events.next, 0);
    }
    #[test]
    fn marker_clips_original_integer_vertices_and_fades_only_during_last_half_second() {
        let bounds = Rect::new(100.0, 200.0, 228.0, 328.0);
        let (points, alpha) = triangle(Vec2::splat(64.0), 10, 10, bounds);
        assert_eq!(points[0], Vec2::new(228.0, 263.0));
        assert_eq!(alpha, 255);
        for side in 0..3 {
            let line = projection::clip([points[side], points[(side + 1) % 3]], bounds).unwrap();
            assert!(
                line.into_iter()
                    .all(|point| point.cmpge(bounds.min).all() && point.cmple(bounds.max).all())
            );
        }
        assert_eq!(triangle(Vec2::splat(64.0), 10, 115, bounds).1, 255);
        assert_eq!(triangle(Vec2::splat(64.0), 10, 116, bounds).1, 238);
        assert_eq!(triangle(Vec2::splat(64.0), 10, 130, bounds).1, 0);
    }
}
