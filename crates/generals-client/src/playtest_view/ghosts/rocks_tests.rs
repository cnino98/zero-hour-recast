use super::*;
use crate::{
    model_render,
    playtest_view::{PreparedPart, WorldObject, WorldObjects},
    source_material::mappers::Mappers,
};
use bevy::{asset::AssetPlugin, ecs::system::RunSystemOnce};
use generals_sim::skirmish::{Faction, Kind, visibility::VisibilityRules};

struct Rock {
    battle: Match,
    object: WorldObject,
    parts: Vec<model_render::Part>,
}

fn original_rock() -> Rock {
    let (assets, mut battle) = crate::cleanup_verification::tests::installed();
    let map = generals_assets::map::MapData::parse(
        &assets
            .read("maps/alpine assault/alpine assault.map")
            .unwrap()
            .bytes,
    )
    .unwrap();
    let fixture = crate::playtest::map_fixture::Fixture::load(
        &generals_assets::game_root().unwrap(),
        "maps/alpine assault/alpine assault.map",
    )
    .unwrap();
    assert!(!fixture.data.types.iter().any(|unit| unit.name == "Rocks4"));
    let mut models = Vec::new();
    let (layout, mut objects) = crate::world_data::load(
        &assets,
        &map.objects,
        fixture.terrain(),
        &fixture.data.types,
        &mut models,
        map.lighting.as_ref().map(|lighting| lighting.time_of_day),
    )
    .unwrap();
    let index = layout
        .world_objects
        .iter()
        .position(|object| object.template == "Rocks4")
        .unwrap();
    let target = objects
        .0
        .iter()
        .position(|object| object.native_object == Some(index))
        .unwrap();
    let object = objects.0.swap_remove(target);
    assert!(!object.tree && object.prop_radius.is_none());
    assert!(
        object.animation.is_none(),
        "original Rocks4 uses ordinary static model parts"
    );
    assert_eq!(fixture.layout.world_objects[index].template, "Rocks4");
    assert_eq!(
        fixture.layout.world_objects[index]
            .position
            .map(f32::to_bits),
        object.position.map(f32::to_bits)
    );
    let parts = model_render::parts(&models[object.model_index]).unwrap();
    assert!(
        parts
            .iter()
            .all(|part| part.texture_mappers.iter().all(Option::is_none))
    );
    battle.simulation = fixture.into_simulation().unwrap();
    battle
        .simulation
        .reset(Faction::Usa, Faction::China)
        .unwrap();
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
        battle.simulation.map_object_visibility(0, index),
        Some((Status::Fogged, true))
    ));
    Rock {
        battle,
        object,
        parts,
    }
}

fn fixture() -> (App, Entity, [f32; 2]) {
    let Rock {
        battle,
        object,
        parts,
    } = original_rock();
    let position = [object.position[0], object.position[1]];
    let model_index = object.model_index;
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Mesh>()
        .init_asset::<SourceMaterial>();
    // Production VisibilityPlugin registers this requirement for static Mesh3d
    // children; MinimalPlugins alone does not install their visibility state.
    app.register_required_components::<Mesh3d, Visibility>();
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
    let shroud = app
        .world_mut()
        .resource_mut::<Assets<SourceMaterial>>()
        .add(crate::source_material::terrain::shroud_material());
    app.insert_resource(Geometry {
        models,
        colors: Vec::new(),
        generation: battle.generation,
        spawned: 0,
    })
    .insert_resource(WorldObjects(vec![object]))
    .insert_resource(battle)
    .insert_resource(Mappers::new(&mut [], 0))
    .add_systems(Update, update);
    app.world_mut()
        .run_system_once(
            move |mut commands: Commands,
                  objects: Res<WorldObjects>,
                  geometry: Res<Geometry>,
                  mut materials: ResMut<Assets<SourceMaterial>>| {
                super::super::spawn_world_objects(
                    &mut commands,
                    &objects,
                    &geometry.models,
                    &mut materials,
                    &shroud,
                );
            },
        )
        .unwrap();
    let root = app
        .world_mut()
        .query_filtered::<Entity, With<NativeWorld>>()
        .single(app.world())
        .unwrap();
    (app, root, position)
}

fn part(app: &App, root: Entity) -> (Handle<Mesh>, Handle<SourceMaterial>) {
    let child = app.world().get::<Children>(root).unwrap()[0];
    (
        app.world().get::<Mesh3d>(child).unwrap().0.clone(),
        app.world()
            .get::<MeshMaterial3d<SourceMaterial>>(child)
            .unwrap()
            .0
            .clone(),
    )
}

#[test]
#[ignore = "requires original game installation"]
fn original_rocks4_native_object_retains_two_private_memories_and_reveals_independently() {
    let (mut app, root, position) = fixture();
    app.update();
    let memory = app.world().get::<Memory>(root).unwrap();
    let ghosts = [memory.players[0].unwrap(), memory.players[1].unwrap()];
    assert_ne!(ghosts[0], ghosts[1]);
    let (mesh, material) = part(&app, root);
    let snapshots = ghosts.map(|ghost| part(&app, ghost));
    assert_eq!(snapshots[0].0, mesh);
    assert_eq!(snapshots[1].0, mesh);
    assert_ne!(snapshots[0].1, material);
    assert_ne!(snapshots[0].1, snapshots[1].1);
    let vertices = app
        .world()
        .resource::<Assets<Mesh>>()
        .get(&mesh)
        .unwrap()
        .count_vertices();
    assert!(vertices >= 3);
    let before = app
        .world()
        .resource::<Assets<SourceMaterial>>()
        .get(&material)
        .unwrap()
        .parameters
        .diffuse;
    app.world_mut()
        .resource_mut::<Assets<SourceMaterial>>()
        .get_mut(&material)
        .unwrap()
        .parameters
        .diffuse
        .x = if before.x == 0.0 { 1.0 } else { 0.0 };

    app.update();
    for (_, frozen) in &snapshots {
        let materials = app.world().resource::<Assets<SourceMaterial>>();
        assert_eq!(materials.get(frozen).unwrap().parameters.diffuse, before);
    }
    let index = app.world().get::<NativeWorld>(root).unwrap().index;
    {
        let mut battle = app.world_mut().resource_mut::<Match>();
        let game = &mut battle.simulation;
        let builder_type = game.type_for(0, Kind::Builder).unwrap();
        game.catalog[builder_type].sight.clearing_range = 200.0;
        let builder =
            crate::skirmish_verification::friendly_entity(game, Kind::Builder, 0).unwrap();
        game.move_to(builder, [position[0] + 100.0, position[1]])
            .unwrap();
        crate::skirmish_verification::advance_until(
            game,
            6000,
            "ordinary builder reveals original Rocks4",
            |game| {
                matches!(
                    game.map_object_visibility(0, index),
                    Some((Status::Clear, _))
                )
            },
        )
        .unwrap();
    }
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
