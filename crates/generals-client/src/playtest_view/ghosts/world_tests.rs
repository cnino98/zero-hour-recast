use super::*;
use crate::{model_render, playtest_view::PreparedPart, source_material::mappers::Mappers};
use bevy::{asset::AssetPlugin, ecs::system::RunSystemOnce};
use generals_sim::skirmish::{Faction, Kind, visibility::VisibilityRules};

#[test]
fn retained_native_world_memory_resizes_observers_on_generation_change() {
    let mut memory = Memory {
        players: vec![Some(Entity::PLACEHOLDER), None],
        seen: vec![true; 2],
        generation: 1,
    };
    memory.reset_generation(2, 8);
    assert_eq!(memory.players.len(), 8);
    assert!(memory.players.iter().all(Option::is_none));
    assert_eq!(memory.seen, vec![false; 8]);
    assert!(matches!(
        world_status(Status::Fogged, false, &mut memory.seen[7]),
        Status::Shrouded
    ));
    assert!(matches!(
        world_status(Status::Partial, false, &mut memory.seen[7]),
        Status::Partial
    ));
    assert!(matches!(
        world_status(Status::Fogged, false, &mut memory.seen[7]),
        Status::Fogged
    ));
    assert!(matches!(
        world_status(Status::Shrouded, false, &mut memory.seen[7]),
        Status::Shrouded
    ));
    assert!(!memory.seen[7]);
}

struct Fountain {
    battle: Match,
    target: usize,
    parts: Vec<model_render::Part>,
    mappings: Mappers,
}

fn original_fountain() -> Fountain {
    let (_, mut battle) = crate::cleanup_verification::tests::installed();
    let fixture = crate::playtest::map_fixture::Fixture::load(
        &generals_assets::game_root().unwrap(),
        "maps/tournament city/tournament city.map",
    )
    .unwrap();
    let fountain_type = fixture
        .data
        .types
        .iter()
        .position(|unit| unit.name == "Fountain1")
        .expect("original Fountain ActiveBody joins catalog");
    assert!(matches!(
        fixture.data.types[fountain_type].body_kind,
        generals_sim::skirmish::BodyKind::Active
    ));
    assert!(
        fixture
            .layout
            .neutral_objects
            .iter()
            .any(|object| object.name == "Fountain1")
    );
    assert!(
        !fixture
            .layout
            .world_objects
            .iter()
            .any(|object| object.template == "Fountain1")
    );
    let mut parts = vec![model_render::parts(&fixture.data.models[fountain_type]).unwrap()];
    // Exercise an ordinary unsigned WW3D clock wrap without a separate mapper implementation.
    let mappings = Mappers::new(&mut parts, u32::MAX - 999);
    battle.simulation = fixture.into_simulation().unwrap();
    battle
        .simulation
        .reset(Faction::Usa, Faction::China)
        .unwrap();
    let target = battle
        .simulation
        .entities
        .iter()
        .position(|actor| battle.simulation.catalog[actor.type_index].name == "Fountain1")
        .unwrap();
    assert_ne!(
        battle.simulation.entities[target].owner,
        battle.simulation.neutral_owner(),
        "actual Fountain belongs to the separate authored civilian Player"
    );
    for unit in &mut battle.simulation.catalog {
        unit.sight.clearing_range = 0.0;
    }
    battle
        .simulation
        .configure_visibility(VisibilityRules {
            enable_player_observer: true,
            cell_size: 40.0,
            unlook_persist_frames: 0,
            use_shroud: false,
        })
        .unwrap();
    assert!(matches!(
        battle.simulation.visibility_status(0, target),
        Status::Fogged
    ));
    Fountain {
        battle,
        target,
        parts: parts.remove(0),
        mappings,
    }
}

fn fountain() -> (App, Entity, [f32; 2]) {
    let Fountain {
        battle,
        target,
        parts,
        mappings,
    } = original_fountain();
    let position = battle.simulation.entities[target].position;
    let model_index = battle.simulation.entities[target].type_index;
    let transform = super::super::unit_transform(&battle.simulation, target);
    let generation = battle.generation;
    let spawned = battle.simulation.entities.len();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Mesh>()
        .init_asset::<SourceMaterial>();
    let mut prepared = Vec::new();
    for part in parts {
        let mesh = app
            .world_mut()
            .resource_mut::<Assets<Mesh>>()
            .add(part.mesh);
        let material = app
            .world_mut()
            .resource_mut::<Assets<SourceMaterial>>()
            .add(part.material);
        prepared.push(PreparedPart {
            mesh,
            materials: vec![material],
            order: part.order,
            binding: part.binding.map(std::sync::Arc::new),
            pickable: part.pickable,
            submission: part.submission,
            light_bounds: part.light_bounds,
        });
    }
    let mut models = Vec::new();
    models.resize_with(model_index + 1, Vec::new);
    models[model_index] = prepared;
    app.insert_resource(Geometry {
        models,
        colors: Vec::new(),
        generation: battle.generation,
        spawned,
    })
    .insert_resource(battle)
    .insert_resource(mappings)
    .insert_resource(crate::model_animation::Clock::new())
    .add_systems(Update, (super::super::render, update).chain());
    let root = app
        .world_mut()
        .run_system_once(
            move |mut commands: Commands,
                  geometry: Res<Geometry>,
                  mut meshes: ResMut<Assets<Mesh>>| {
                let root = commands
                    .spawn((
                        UnitVisual {
                            index: target,
                            generation,
                        },
                        transform,
                        Visibility::Visible,
                    ))
                    .id();
                geometry.spawn_unit_parts(
                    &mut commands,
                    root,
                    model_index,
                    None,
                    &mut meshes,
                    &crate::model_animation::Frame {
                        supply: None,
                        meshes: None,
                        height_offset: 0.0,
                    },
                );
                root
            },
        )
        .unwrap();
    (app, root, position)
}

fn primary_material(app: &App, root: Entity) -> Handle<SourceMaterial> {
    app.world()
        .get::<Children>(root)
        .unwrap()
        .iter()
        .find_map(|child| {
            let handle = &app.world().get::<MeshMaterial3d<SourceMaterial>>(child)?.0;
            app.world()
                .resource::<Assets<SourceMaterial>>()
                .get(handle)?
                .mapper
                .filter(|_| {
                    !app.world()
                        .get::<crate::model_render::RenderOrder>(child)
                        .unwrap()
                        .sorted()
                })
                .map(|_| handle.clone())
        })
        .expect("original unsorted Fountain primary LinearOffset material")
}

#[test]
#[ignore = "requires original game installation"]
fn native_fountain_freezes_each_observers_primary_mapper_and_reveal_retires_only_its_memory() {
    let (mut app, root, position) = fountain();
    app.update();
    let memory = app.world().get::<Memory>(root).unwrap();
    let ghosts = [memory.players[0].unwrap(), memory.players[1].unwrap()];
    assert_ne!(ghosts[0], ghosts[1]);
    let handles = ghosts.map(|ghost| primary_material(&app, ghost));
    assert_ne!(handles[0], handles[1]);
    let live = primary_material(&app, root);
    for handle in &handles {
        let materials = app.world().resource::<Assets<SourceMaterial>>();
        let material = materials.get(handle).unwrap();
        assert!(material.mapper.unwrap().freeze_primary);
        assert_eq!(
            material.parameters.uv_transform,
            Vec4::new(1.0, 1.0, 0.0, 0.0)
        );
    }
    assert_eq!(
        app.world().get::<Visibility>(root),
        Some(&Visibility::Hidden)
    );
    let before = app
        .world()
        .resource::<Assets<SourceMaterial>>()
        .get(&handles[1])
        .unwrap()
        .parameters
        .diffuse;
    app.world_mut()
        .resource_mut::<Assets<SourceMaterial>>()
        .get_mut(&live)
        .unwrap()
        .parameters
        .diffuse = Vec4::ZERO;
    let child = app
        .world()
        .get::<Children>(ghosts[0])
        .unwrap()
        .iter()
        .find(|child| {
            app.world()
                .get::<MeshMaterial3d<SourceMaterial>>(*child)
                .is_some_and(|material| material.0 == handles[0])
        })
        .unwrap();
    *app.world_mut().get_mut::<ViewVisibility>(child).unwrap() = ViewVisibility::VISIBLE;
    app.world_mut()
        .run_system_once(crate::source_material::mappers::update)
        .unwrap();
    let materials = app.world().resource::<Assets<SourceMaterial>>();
    assert_eq!(
        materials.get(&handles[0]).unwrap().parameters.uv_transform,
        Vec4::new(1.0, 1.0, 0.0, 0.0)
    );
    assert_ne!(
        materials
            .get(&handles[0])
            .unwrap()
            .parameters
            .detail_uv_transform,
        Vec4::new(1.0, 1.0, 0.0, 0.0)
    );
    assert_eq!(
        materials.get(&handles[1]).unwrap().parameters.diffuse,
        before
    );
    reveal(&mut app, root, position);
    app.update();
    assert!(app.world().get_entity(ghosts[0]).is_err());
    assert!(app.world().get_entity(ghosts[1]).is_ok());
    assert_eq!(
        app.world().get::<Visibility>(root),
        Some(&Visibility::Visible)
    );
    app.world_mut().resource_mut::<Match>().observer_player = Some(1);
    app.update();
    assert_eq!(
        app.world().get::<Visibility>(root),
        Some(&Visibility::Hidden)
    );
    assert_eq!(
        app.world().get::<Visibility>(ghosts[1]),
        Some(&Visibility::Visible)
    );
}

fn reveal(app: &mut App, root: Entity, position: [f32; 2]) {
    let index = app.world().get::<UnitVisual>(root).unwrap().index;
    let mut battle = app.world_mut().resource_mut::<Match>();
    let game = &mut battle.simulation;
    let builder_type = game.type_for(0, Kind::Builder).unwrap();
    game.catalog[builder_type].sight.clearing_range = 200.0;
    let builder = crate::skirmish_verification::friendly_entity(game, Kind::Builder, 0).unwrap();
    game.move_to(builder, [position[0] + 100.0, position[1]])
        .unwrap();
    crate::skirmish_verification::advance_until(
        game,
        6000,
        "ordinary builder reveals native Fountain",
        |game| matches!(game.visibility_status(0, index), Status::Clear),
    )
    .unwrap();
}

#[test]
#[ignore = "requires original game installation"]
fn paused_fountain_keeps_memory_until_first_resumed_client_update() {
    let (mut app, root, position) = fountain();
    app.update();
    let ghost = app.world().get::<Memory>(root).unwrap().players[0].unwrap();
    reveal(&mut app, root, position);
    app.world_mut().resource_mut::<Match>().paused = true;
    app.update();
    assert!(app.world().get_entity(ghost).is_ok());
    assert_eq!(
        app.world().get::<Visibility>(root),
        Some(&Visibility::Hidden)
    );
    app.world_mut().resource_mut::<Match>().paused = false;
    app.update();
    assert!(app.world().get_entity(ghost).is_err());
    assert_eq!(
        app.world().get::<Visibility>(root),
        Some(&Visibility::Visible)
    );
}
