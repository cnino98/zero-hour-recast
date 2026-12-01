//! Actual original model vertices through production capture and camera systems.
use super::*;
use crate::{model_render, playtest_view::WorldCamera};
use bevy::{
    camera::{CameraProjection, ComputedCameraValues, RenderTargetInfo},
    ecs::system::RunSystemOnce,
    mesh::VertexAttributeValues,
    window::{PrimaryWindow, WindowResolution},
};
use generals_assets::{map::MapData, virtual_assets::VirtualAssets};

#[ignore = "requires original game installation and declared P04 observer fixture"]
#[test]
fn original_money_crates_each_fit_without_changing_camera_optics() {
    let (mut app, assets, camera, viewport) = scene(Mode::Crates);
    let rig = app.world().resource::<CameraRig>();
    let original = [
        rig.settings.max_height,
        rig.settings.pitch,
        rig.settings.yaw,
    ]
    .map(f32::to_bits);
    let check = app.world().resource::<Check>();
    assert_eq!(check.groups.len(), MONEY_IMAGES.len() + 3);
    assert_eq!(check.groups[4].image, "p04-salvage.png");
    assert_eq!(check.groups[5].image, ambient::IMAGE);
    assert_eq!(check.groups[6].image, "p04-static-scorch.png");
    let ids: Vec<_> = check.groups[..4]
        .iter()
        .map(|group| {
            let [Target::Actor(id)] = group.targets.as_slice() else {
                panic!("one original crate per view")
            };
            *id
        })
        .collect();
    let game = &app.world().resource::<Match>().simulation;
    let expected: Vec<_> = game
        .entities
        .iter()
        .enumerate()
        .filter_map(|(id, actor)| {
            matches!(
                game.catalog[actor.type_index].name.as_str(),
                "100DollarCrate" | "1000DollarCrate"
            )
            .then_some(id)
        })
        .collect();
    assert_eq!(ids, expected);
    // Reproduce the original four-object camera, which cropped the fourth crate.
    let mut low = Vec3::splat(f32::INFINITY);
    let mut high = Vec3::splat(f32::NEG_INFINITY);
    for &id in &ids {
        let position = Vec3::from_array(game.object_position(id));
        low = low.min(position);
        high = high.max(position);
    }
    app.world_mut().resource_mut::<Check>().focus = ((low + high) * 0.5).to_array();
    app.world_mut().run_schedule(Update);
    assert!(!viewport.contains(body_bounds(&mut app, &assets, camera, ids[3]).max));
    for (group, id) in ids.into_iter().enumerate() {
        app.world_mut().resource_mut::<Check>().group = group;
        let point = focus(
            app.world().resource::<Check>(),
            app.world().resource::<Scene>(),
            app.world().resource::<Match>(),
        );
        app.world_mut().resource_mut::<Check>().focus = point;
        app.world_mut().run_schedule(Update);
        let bounds = body_bounds(&mut app, &assets, camera, id);
        assert!(
            viewport.contains(bounds.min) && viewport.contains(bounds.max),
            "group={group} bounds={bounds:?}"
        );
        assert!(bounds.size().cmpgt(Vec2::ONE).all());
        let rig = app.world().resource::<CameraRig>();
        assert_eq!(
            [rig.distance, rig.settings.pitch, rig.settings.yaw].map(f32::to_bits),
            original
        );
    }
}

#[ignore = "requires original game installation and declared P04 water fixture"]
#[test]
fn original_water_actors_fit_before_rise_and_after_fall_with_retained_move_goal() {
    let (mut app, assets, camera, viewport) = scene(Mode::Water);
    let rig = app.world().resource::<CameraRig>();
    let original = [
        rig.settings.max_height,
        rig.settings.pitch,
        rig.settings.yaw,
    ]
    .map(f32::to_bits);
    let game = &mut app.world_mut().resource_mut::<Match>().simulation;
    let mover = game.named_map_object("P04WaterMover").unwrap();
    let victim = game.named_map_object("P04WaterVictim").unwrap();
    let health = game.entities[victim].health;
    let water_height = |game: &generals_sim::skirmish::Skirmish| {
        game.water_polygons()
            .iter()
            .find(|p| p.name() == "Default Water")
            .unwrap()
            .points()[0][2]
    };
    let requested = [900.0, 700.0];
    let mut accepted_goal = None;
    for tick in [110, 150, 180] {
        let game = &mut app.world_mut().resource_mut::<Match>().simulation;
        while game.tick < tick || tick == 180 && water_height(game) != 7 {
            assert!(game.tick < tick + 5);
            game.step();
        }
        assert_eq!(water_height(game), if tick == 150 { 55 } else { 7 });
        assert_eq!(
            game.entities[victim].health.to_bits(),
            (health - if tick == 110 { 0.0 } else { 7.0 }).to_bits()
        );
        if tick == 110 {
            let map = MapData::parse(&assets.read(Mode::Water.map_name()).unwrap().bytes).unwrap();
            let mut old = map
                .objects
                .iter()
                .find(|object| object.waypoint_name() == Some("P04WaterFocus"))
                .unwrap()
                .position;
            let mut rig = app.world_mut().remove_resource::<CameraRig>().unwrap();
            let terrain = app.world().resource::<Terrain>();
            let ground = terrain.sample(Vec2::new(old[0], old[1]) * 0.1) * 10.0;
            old[2] += ground;
            capture_framing::focus_on(&mut rig, terrain, old);
            app.insert_resource(rig);
            app.world_mut()
                .run_system_once(crate::playtest::update_camera)
                .unwrap();
            assert!(body_bounds(&mut app, &assets, camera, mover).max.y > viewport.max.y - 12.0);
        }
        app.world_mut().run_schedule(Update);
        for id in [mover, victim] {
            let bounds = body_bounds(&mut app, &assets, camera, id);
            assert!(
                bounds.min.cmpge(viewport.min + Vec2::splat(12.0)).all()
                    && bounds.max.cmple(viewport.max - Vec2::splat(12.0)).all()
                    && bounds.size().cmpge(Vec2::new(16.0, 12.0)).all(),
                "tick={tick} id={id} bounds={bounds:?}"
            );
        }
        assert_midpoint_is_unclamped(&app, camera, viewport, [mover, victim]);
        let game = &mut app.world_mut().resource_mut::<Match>().simulation;
        if tick == 110 {
            game.move_to(mover, requested).unwrap();
            // AIPathfind::adjustCoordToCell: this direct-object command has no
            // single-unit AIGroup exemption; cell (90, 70) centers at (905, 705).
            let goal = game.entities[mover].ai_goal_position();
            assert_eq!(goal[..2], [905.0, 705.0]);
            assert!(matches!(game.entities[mover].ai.order,
                generals_sim::skirmish::Order::Move(point) if point.map(f32::to_bits) == [905.0_f32, 705.0].map(f32::to_bits)));
            accepted_goal = Some(goal.map(f32::to_bits));
        }
        assert_eq!(
            Some(game.entities[mover].ai_goal_position().map(f32::to_bits)),
            accepted_goal
        );
        let rig = app.world().resource::<CameraRig>();
        assert_eq!(
            [rig.distance, rig.settings.pitch, rig.settings.yaw].map(f32::to_bits),
            original
        );
    }
}

fn assert_midpoint_is_unclamped(app: &App, camera: Entity, viewport: Rect, ids: [usize; 2]) {
    let game = &app.world().resource::<Match>().simulation;
    let positions = ids.map(|id| Vec3::from_array(game.object_position(id)));
    let midpoint = (positions[0] + positions[1]) * 0.5;
    let world = app.world().get::<GlobalTransform>(camera).unwrap();
    let camera = app.world().get::<Camera>(camera).unwrap();
    let pixel = camera
        .world_to_viewport(world, Vec3::new(midpoint.x, midpoint.z, -midpoint.y) * 0.1)
        .unwrap();
    // The ordinary map-edge clamp must not defeat this capture pan.
    assert!(
        pixel.distance(viewport.center()) < 0.1,
        "frame={} midpoint={pixel:?} uncovered={viewport:?} focus={:?}",
        game.tick,
        app.world().resource::<CameraRig>().focus,
    );
}

fn scene(mode: Mode) -> (App, VirtualAssets, Entity, Rect) {
    let root = generals_assets::game_root().unwrap();
    let assets = crate::content_overlay::assets(&root, None).unwrap();
    let map = MapData::parse(&assets.read(mode.map_name()).unwrap().bytes).unwrap();
    let settings = crate::world_data::camera_settings(&assets, &root).unwrap();
    let terrain = Terrain::new(
        map.heightmap,
        map.tiles,
        settings.adjust_cliffs,
        settings.three_way_blends,
    )
    .unwrap();
    let fixture = crate::playtest::map_fixture::Fixture::load(&root, mode.map_name()).unwrap();
    let mut game = fixture.into_simulation().unwrap();
    if matches!(mode, Mode::Crates) {
        let map = MapData::parse(&assets.read(mode.map_name()).unwrap().bytes).unwrap();
        game.configure_opponent(
            crate::opponent_data::load(&assets, &map).unwrap(),
            1,
            OpponentDifficulty::Easy,
        )
        .unwrap();
    }
    let ui = crate::control_bar::load(&assets, &game.catalog, &root.join("UserData/Options.ini"))
        .unwrap();
    let mut app = App::new();
    app.insert_resource(crate::particles::load(&assets, &game.catalog).unwrap());
    app.insert_resource(
        crate::source_audio::load(&assets, &game.catalog, &root.join("UserData/Options.ini"))
            .unwrap(),
    );
    app.init_resource::<Time<Virtual>>();
    if matches!(mode, Mode::Water) {
        app.insert_resource(water::Scene::load(&map.objects).unwrap());
    } else {
        app.insert_resource(Scene::load(&map.objects, &terrain).unwrap());
    }
    let mut battle = Match {
        simulation: game,
        observer_player: None,
        observer_look_at_player: None,
        observer_players: Vec::new(),
        commands: crate::input::commands::Queue::default(),
        selected: Vec::new(),
        logic_selection: Vec::new(),
        placing: None,
        started: true,
        paused: false,
        promotions_open: false,
        generation: 1,
        opponent_difficulty: None,
        opponent_faction: Faction::China,
        game_speed: 30,
    };
    prepare(&mut app, &mut battle, mode).unwrap();
    app.insert_resource(battle);
    app.insert_resource(CameraRig {
        focus: Vec2::ZERO,
        distance: settings.max_height,
        generation: 1,
        settings,
    });
    app.insert_resource(terrain);
    let (camera, viewport) = install_view(&mut app, ui.schemes[0].area);
    register(&mut app, mode);
    app.add_systems(Update, crate::playtest::update_camera);
    (app, assets, camera, viewport)
}

fn install_view(app: &mut App, area: Rect) -> (Entity, Rect) {
    app.init_resource::<Assets<Mesh>>();
    app.init_resource::<Assets<crate::source_material::SourceMaterial>>();
    app.world_mut().spawn((
        Window {
            resolution: WindowResolution::new(640, 400),
            ..default()
        },
        PrimaryWindow,
    ));
    let scale = Vec2::new(640.0 / 800.0, 400.0 / 600.0);
    let minimum = (area.min * scale).round();
    let maximum = (area.max * scale).round();
    app.world_mut().spawn((
        crate::playtest_ui::Picture::Bar,
        ComputedNode {
            size: maximum - minimum,
            ..default()
        },
        UiGlobalTransform::from_translation((minimum + maximum) * 0.5),
        InheritedVisibility::VISIBLE,
    ));
    let camera = app
        .world_mut()
        .spawn((
            Camera::default(),
            Transform::default(),
            GlobalTransform::default(),
            Projection::Perspective(PerspectiveProjection::default()),
            WorldCamera,
        ))
        .id();
    let viewport = Rect::new(0.0, 0.0, 640.0, minimum.y);
    assert_eq!(viewport.max.y.to_bits(), 272.0_f32.to_bits());
    (camera, viewport)
}

fn body_bounds(app: &mut App, assets: &VirtualAssets, camera: Entity, id: usize) -> Rect {
    let clip_from_view = {
        let mut projection = app.world_mut().get_mut::<Projection>(camera).unwrap();
        let Projection::Perspective(projection) = &mut *projection else {
            panic!("original perspective camera")
        };
        // CameraPlugin applies the viewport aspect to the production projection.
        projection.update(640.0, 320.0);
        projection.get_clip_from_view()
    };
    let viewport = app
        .world()
        .get::<Camera>(camera)
        .unwrap()
        .viewport
        .as_ref()
        .unwrap()
        .physical_size;
    app.world_mut().get_mut::<Camera>(camera).unwrap().computed = ComputedCameraValues {
        clip_from_view,
        target_info: Some(RenderTargetInfo {
            physical_size: UVec2::new(640, 400),
            scale_factor: 1.0,
        }),
        ..default()
    };
    assert_eq!(viewport, UVec2::new(640, 320));
    let world = GlobalTransform::from(*app.world().get::<Transform>(camera).unwrap());
    // Device-free equivalent of transform propagation before the next camera read.
    app.world_mut().entity_mut(camera).insert(world);
    let game = &app.world().resource::<Match>().simulation;
    let name = &game.catalog[game.entities[id].type_index].name;
    let (files, _) =
        crate::skirmish_data::source_files::effective(assets, &[name.as_str()]).unwrap();
    let object = crate::skirmish_data::definition(&files, "Object", name).unwrap();
    let model = crate::skirmish_data::normal_model(assets, object).unwrap();
    let (p, b) = game.object_transform(id);
    let actor = Mat4::from_cols(
        Vec4::new(b[0][0], b[2][0], -b[1][0], 0.0),
        Vec4::new(b[0][2], b[2][2], -b[1][2], 0.0),
        Vec4::new(-b[0][1], -b[2][1], b[1][1], 0.0),
        Vec4::new(p[0] * 0.1, p[2] * 0.1, -p[1] * 0.1, 1.0),
    );
    let camera = app.world().get::<Camera>(camera).unwrap();
    let mut bounds = Rect {
        min: Vec2::splat(f32::INFINITY),
        max: Vec2::splat(f32::NEG_INFINITY),
    };
    for part in model_render::parts(&model).unwrap() {
        if part.material.parameters.opacity <= 0.0 {
            continue;
        }
        let Some(VertexAttributeValues::Float32x3(vertices)) =
            part.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("original model vertices")
        };
        for point in vertices {
            let pixel = camera
                .world_to_viewport(&world, actor.transform_point(Vec3::from_array(*point)))
                .unwrap();
            bounds.min = bounds.min.min(pixel);
            bounds.max = bounds.max.max(pixel);
        }
    }
    assert!(bounds.min.is_finite() && bounds.max.is_finite());
    bounds
}
