//! SH `GameClient::update` and `W3DGhostObject::snapShot`, before drawable update.
use super::{Geometry, UnitVisual};
use crate::{
    light_environment::{Bounds, DrawPose},
    model_animation::AnimatedPart,
    model_render::RenderOrder,
    playtest::Match,
    sorted_view::{RenderInstance, submission::ModelSubmission},
    source_material::SourceMaterial,
};
use bevy::{camera::visibility::RenderLayers, prelude::*};
use generals_sim::skirmish::visibility::Status;

#[derive(Component)]
pub struct Memory {
    players: Vec<Option<Entity>>,
    seen: Vec<bool>,
    generation: u32,
}

impl Memory {
    fn reset_generation(&mut self, generation: u32, players: usize) {
        if self.generation == generation {
            return;
        }
        // The ghost sweep retires old generations before roots are processed.
        self.players.clear();
        self.players.resize_with(players, || None);
        self.seen = vec![false; players];
        self.generation = generation;
    }
}

#[derive(Component)]
pub struct NativeWorld {
    index: usize,
}

impl NativeWorld {
    pub(super) const fn new(index: usize) -> Self {
        Self { index }
    }
}

#[derive(Component)]
pub struct Ghost {
    original: Entity,
    owner: usize,
    generation: u32,
}

pub(super) fn showing(memory: Option<&Memory>, viewer: usize) -> bool {
    memory
        .and_then(|memory| memory.players.get(viewer))
        .is_some_and(Option::is_some)
}

type Root = (
    Entity,
    Option<&'static UnitVisual>,
    Option<&'static NativeWorld>,
    &'static Transform,
    Option<&'static DrawPose>,
    Option<&'static Children>,
    Option<&'static mut Memory>,
    &'static mut Visibility,
);
type Part = (
    &'static Mesh3d,
    &'static MeshMaterial3d<SourceMaterial>,
    &'static Transform,
    &'static Visibility,
    &'static RenderOrder,
    &'static RenderLayers,
    Option<&'static AnimatedPart>,
    Option<&'static ModelSubmission>,
    Option<&'static Bounds>,
);

#[derive(bevy::ecs::system::SystemParam)]
pub struct SnapshotResources<'w> {
    geometry: Res<'w, Geometry>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<SourceMaterial>>,
    mappers: Res<'w, crate::source_material::mappers::Mappers>,
}

type Roots<'w, 's> =
    Query<'w, 's, Root, (Without<Ghost>, Or<(With<UnitVisual>, With<NativeWorld>)>)>;
type Parts<'w, 's> =
    Query<'w, 's, Part, (Without<Ghost>, Without<UnitVisual>, Without<NativeWorld>)>;

pub fn update(
    mut commands: Commands,
    battle: Res<Match>,
    mut resources: SnapshotResources,
    mut roots: Roots,
    parts: Parts,
    mut ghosts: Query<(Entity, &Ghost, &mut Visibility), Without<UnitVisual>>,
) {
    let battle = battle.into_inner();
    let viewer = battle.observer_player.unwrap_or(0);
    let track_all = battle.simulation.player_observer_enabled();
    for (entity, ghost, mut visible) in &mut ghosts {
        if ghost.generation != battle.generation || roots.get(ghost.original).is_err() {
            commands.entity(entity).despawn();
        } else {
            visible.set_if_neq(if battle.started && ghost.owner == viewer {
                Visibility::Visible
            } else {
                Visibility::Hidden
            });
        }
    }
    if !battle.started || battle.paused {
        return;
    }
    for (root, visual, native, transform, pose, children, memory, mut visible) in &mut roots {
        if visual.is_some_and(|visual| visual.generation != battle.generation) {
            continue;
        }
        let game = &battle.simulation;
        let actor = visual.map(|visual| &game.entities[visual.index]);
        if actor.is_some_and(|actor| !game.catalog[actor.type_index].sight.immobile) {
            continue;
        }
        let mut fresh = memory.is_none().then(|| Memory {
            players: (0..game.players.len()).map(|_| None).collect(),
            seen: vec![false; game.players.len()],
            generation: battle.generation,
        });
        let memory = memory.map_or_else(
            || fresh.as_mut().expect("new ghost memory"),
            Mut::into_inner,
        );
        memory.reset_generation(battle.generation, game.players.len());
        let mut world_visible = true;
        for owner in 0..game.slots.len() {
            if owner != 0 && !track_all {
                continue;
            }
            let Some(status) = root_status(game, visual, native, owner, &mut memory.seen[owner])
            else {
                continue;
            };
            if native.is_some() && owner == viewer {
                world_visible = matches!(status, Status::Clear | Status::Partial);
            }
            if !matches!(status, Status::Fogged) {
                if let Some(ghost) = memory.players[owner].take() {
                    commands.entity(ghost).despawn();
                }
                continue;
            }
            if memory.players[owner].is_some()
                || actor.is_some_and(generals_sim::skirmish::Entity::drawable_effectively_hidden)
            {
                continue;
            }
            let Some(children) = children else { continue };
            let drawable_parts: Vec<_> = children
                .iter()
                .filter_map(|child| parts.get(child).ok())
                .collect();
            if drawable_parts.is_empty() {
                continue;
            }
            let ghost = snapshot_root(
                &mut commands,
                Ghost {
                    original: root,
                    owner,
                    generation: battle.generation,
                },
                *transform,
                pose,
                owner == viewer,
            );
            snapshot_parts(&mut commands, &mut resources, ghost, drawable_parts);
            memory.players[owner] = Some(ghost);
        }
        if native.is_some() {
            visible.set_if_neq(if world_visible {
                Visibility::Visible
            } else {
                Visibility::Hidden
            });
        }
        if showing(Some(memory), viewer) {
            *visible = Visibility::Hidden;
        }
        if let Some(fresh) = fresh {
            commands.entity(root).insert(fresh);
        }
    }
}

fn root_status(
    game: &generals_sim::skirmish::Skirmish,
    visual: Option<&UnitVisual>,
    native: Option<&NativeWorld>,
    owner: usize,
    seen: &mut bool,
) -> Option<Status> {
    if let Some(visual) = visual {
        Some(match game.visibility_status(owner, visual.index) {
            Status::Clear => Status::Clear,
            Status::Partial => Status::Partial,
            Status::Fogged => Status::Fogged,
            Status::Shrouded => Status::Shrouded,
        })
    } else {
        let (status, neutral) =
            game.map_object_visibility(owner, native.expect("native world root").index)?;
        Some(world_status(status, neutral, seen))
    }
}

const fn world_status(status: Status, neutral: bool, seen: &mut bool) -> Status {
    match status {
        Status::Shrouded => {
            *seen = false;
            Status::Shrouded
        }
        Status::Clear | Status::Partial => {
            *seen = true;
            status
        }
        Status::Fogged if neutral || *seen => Status::Fogged,
        Status::Fogged => Status::Shrouded,
    }
}

fn snapshot_root(
    commands: &mut Commands,
    ghost: Ghost,
    transform: Transform,
    pose: Option<&DrawPose>,
    visible: bool,
) -> Entity {
    let entity = commands
        .spawn((
            ghost,
            transform,
            if visible {
                Visibility::Visible
            } else {
                Visibility::Hidden
            },
        ))
        .id();
    if let Some(pose) = pose {
        commands.entity(entity).insert(*pose);
    }
    entity
}

fn snapshot_parts(
    commands: &mut Commands,
    resources: &mut SnapshotResources,
    ghost: Entity,
    drawable_parts: Vec<bevy::ecs::query::QueryItem<'_, '_, Part>>,
) {
    let SnapshotResources {
        geometry,
        meshes,
        materials,
        mappers,
    } = resources;
    let instance = RenderInstance::new();
    for (mesh, material, transform, visible, order, layers, animated, submission, bounds) in
        drawable_parts
    {
        // Only private deformed instance vertices need copying. Original
        // immutable geometry and texture handles remain shared.
        let original = animated.is_none_or(|part| {
            geometry.models[part.model]
                .iter()
                .any(|source| source.mesh == mesh.0)
        });
        let mesh = if original {
            mesh.0.clone()
        } else {
            let mesh = meshes.get(&mesh.0).expect("live drawable mesh").clone();
            meshes.add(mesh)
        };
        let mut frozen = materials
            .get(&material.0)
            .expect("live drawable material")
            .clone();
        mappers.ghost_material(&mut frozen, order.sorted());
        let material = materials.add(frozen);
        let visible =
            if submission.is_some_and(|submission| submission.mesh.name.contains("muzzlefx")) {
                Visibility::Hidden
            } else {
                *visible
            };
        let mut child = commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(material),
            *transform,
            visible,
            *order,
            layers.clone(),
            instance.clone(),
            ChildOf(ghost),
        ));
        if let Some(submission) = submission {
            child.insert(submission.clone());
        }
        if let Some(bounds) = bounds {
            child.insert(*bounds);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::lifetime_tests::{game, lifetime_fixture, private_mesh, root, script_kill};
    use super::*;
    use bevy::{ecs::system::RunSystemOnce, mesh::VertexAttributeValues};
    use generals_sim::skirmish::{Faction, Kind, visibility::VisibilityRules};

    #[ignore = "requires original game installation"]
    #[test]
    fn initially_fogged_original_provider_and_garrison_construct_then_snapshot_in_first_client_frame()
     {
        let (mut app, targets) = initial_fogged_fixture();
        app.update();
        for id in targets {
            let original = root(&mut app, id).unwrap();
            let memory = app.world().get::<Memory>(original).unwrap();
            let ghost = memory.players[0].expect("initial explored neutral snapshot");
            assert!(!app.world().get::<Children>(ghost).unwrap().is_empty());
            assert_eq!(
                app.world().get::<Visibility>(ghost),
                Some(&Visibility::Visible)
            );
            assert_eq!(
                app.world().get::<Visibility>(original),
                Some(&Visibility::Hidden)
            );
            assert!(
                !app.world()
                    .get::<crate::model_animation::Players>(original)
                    .unwrap()
                    .0
                    .is_empty()
            );
        }
    }

    fn initial_fogged_fixture() -> (App, [usize; 2]) {
        use crate::model_animation;
        use bevy::asset::AssetPlugin;
        let (assets, mut battle, _) =
            crate::cleanup_verification::tests::installed_with_layout(|layout| {
                for (name, script_name, x) in [
                    ("TechOilDerrick", "InitialFogProvider", 900.0),
                    ("CivilianBunker01", "InitialFogGarrison", 1200.0),
                ] {
                    let index = layout.neutral_objects.len();
                    layout
                        .neutral_objects
                        .push(generals_sim::skirmish::NeutralObject {
                            time: None,
                            weather: None,
                            enabled: None,
                            powered: None,
                            unsellable: None,
                            initial_health: None,
                            attitude: None,
                            recruitable: None,
                            original_team: "team".into(),
                            script_name: Some(script_name.into()),
                            name: name.into(),
                            position: [x, 900.0, 0.0],
                            angle: 0.0,
                            script_targetable: true,
                            indestructible: false,
                            selectable: None,
                        });
                    layout
                        .world_object_order
                        .push(generals_sim::skirmish::MapWorldPlacement::Neutral(index));
                }
            });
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
        let targets = ["InitialFogProvider", "InitialFogGarrison"]
            .map(|name| battle.simulation.named_map_object(name).unwrap());
        for &id in &targets {
            assert!(matches!(
                battle.simulation.visibility_status(0, id),
                Status::Fogged
            ));
        }
        let mut models = Vec::new();
        let mut animations =
            model_animation::load(&assets, &mut models, &battle.simulation.catalog).unwrap();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<SourceMaterial>();
        let material = app
            .world_mut()
            .resource_mut::<Assets<SourceMaterial>>()
            .add(SourceMaterial::new(
                [1.0; 3],
                [1.0; 3],
                [0.0; 3],
                1.0,
                AlphaMode::Opaque,
                false,
            ));
        let geometry = super::super::animation_fixture::geometry_materials(
            &models,
            &mut app.world_mut().resource_mut::<Assets<Mesh>>(),
            &vec![material; 17],
        );
        animations.retain_models(models, 123);
        app.insert_resource(geometry)
            .insert_resource(animations)
            .insert_resource(battle)
            .insert_resource(model_animation::Clock::new())
            .insert_resource(crate::source_material::mappers::Mappers::new(&mut [], 0))
            .add_systems(
                Update,
                (
                    super::super::render,
                    model_animation::initialize,
                    update,
                    model_animation::update,
                )
                    .chain(),
            );
        (app, targets)
    }

    fn ghost_mesh(world: &World, root: Entity, owner: usize) -> Handle<Mesh> {
        let ghost = world.get::<Memory>(root).unwrap().players[owner].unwrap();
        let child = world.get::<Children>(ghost).unwrap()[0];
        world.get::<Mesh3d>(child).unwrap().0.clone()
    }

    fn vertices(world: &World, mesh: &Handle<Mesh>) -> Vec<[f32; 3]> {
        let VertexAttributeValues::Float32x3(values) = world
            .resource::<Assets<Mesh>>()
            .get(mesh)
            .unwrap()
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
        else {
            panic!("original position format")
        };
        values.clone()
    }

    fn assert_snapshot_materials(
        world: &World,
        original: Entity,
        live_material: &Handle<SourceMaterial>,
    ) {
        let memory = world.get::<Memory>(original).unwrap();
        for (owner, opacity) in [(0, 1.0_f32), (1, 0.4_f32)] {
            let snapshot = memory.players[owner].unwrap();
            let part = world.get::<Children>(snapshot).unwrap()[0];
            let handle = &world.get::<MeshMaterial3d<SourceMaterial>>(part).unwrap().0;
            assert_ne!(*handle, *live_material);
            assert_eq!(
                world
                    .resource::<Assets<SourceMaterial>>()
                    .get(handle)
                    .unwrap()
                    .parameters
                    .opacity
                    .to_bits(),
                opacity.to_bits()
            );
        }
    }

    fn observed_fixture() -> (App, usize, Vec<usize>, Entity, AssetId<Mesh>, Entity) {
        let mut app = lifetime_fixture(|layout| {
            let index = layout.neutral_objects.len();
            layout
                .neutral_objects
                .push(generals_sim::skirmish::NeutralObject {
                    time: None,
                    weather: None,
                    enabled: None,
                    powered: None,
                    unsellable: None,
                    initial_health: None,
                    attitude: None,
                    recruitable: None,
                    original_team: "teamplayer1".into(),
                    script_name: Some("GhostTarget".into()),
                    name: "ChinaCommandCenter".into(),
                    position: [1000.0, 1000.0, 0.0],
                    angle: 0.0,
                    script_targetable: true,
                    indestructible: false,
                    selectable: None,
                });
            layout
                .world_object_order
                .push(generals_sim::skirmish::MapWorldPlacement::Neutral(index));
        });
        let (target, scouts) = {
            let mut game = game(&mut app);
            game.reset(Faction::Usa, Faction::China).unwrap();
            let target = game.named_map_object("GhostTarget").unwrap();
            let scouts: Vec<_> = (0..2)
                .map(|owner| {
                    game.entities
                        .iter()
                        .position(|actor| {
                            actor.owner == owner
                                && game.catalog[actor.type_index].kind == Kind::Builder
                        })
                        .unwrap()
                })
                .collect();
            for unit in &mut game.catalog {
                unit.sight.clearing_range = 0.0;
            }
            for &scout in &scouts {
                let kind = game.entities[scout].type_index;
                game.catalog[kind].sight.clearing_range = 300.0;
                game.entities[scout].position = game.entities[target].position;
            }
            game.configure_visibility(VisibilityRules {
                enable_player_observer: true,
                cell_size: 40.0,
                unlook_persist_frames: 0,
                use_shroud: false,
            })
            .unwrap();
            (target, scouts)
        };
        app.world_mut().resource_mut::<Match>().started = true;
        app.update();
        let original = root(&mut app, target).unwrap();
        let mesh = private_mesh(&mut app, original);
        // Treat this as a private deformed instance, as real animated parts are.
        let child = app.world().get::<Children>(original).unwrap()[0];
        let binding = std::sync::Arc::new(crate::model_render::PartBinding {
            vertex_material: 0,
            mesh: 0,
            linear_mapper: None,
            pass: 0,
            vertices: vec![0, 1, 2],
        });
        app.world_mut()
            .entity_mut(child)
            .insert(AnimatedPart { model: 0, binding });
        (app, target, scouts, original, mesh, child)
    }

    #[ignore = "requires original game installation"]
    #[test]
    fn each_observer_retains_own_frozen_geometry_then_reveal_retires_only_its_snapshot() {
        let (mut app, target, scouts, original, mesh, child) = observed_fixture();
        app.world_mut().run_system_once(update).unwrap();
        {
            let mut game = game(&mut app);
            game.entities[scouts[0]].position = [0.0, 0.0];
            for _ in 0..3 {
                game.step();
            }
            assert!(matches!(game.visibility_status(0, target), Status::Fogged));
            assert!(matches!(game.visibility_status(1, target), Status::Clear));
        }
        app.world_mut().run_system_once(update).unwrap();
        let first = ghost_mesh(app.world(), original, 0);
        let live_material = app
            .world()
            .get::<MeshMaterial3d<SourceMaterial>>(child)
            .unwrap()
            .0
            .clone();
        app.world_mut()
            .resource_mut::<Assets<SourceMaterial>>()
            .get_mut(&live_material)
            .unwrap()
            .parameters
            .opacity = 0.4;
        app.world_mut()
            .resource_mut::<Assets<Mesh>>()
            .get_mut(mesh)
            .unwrap()
            .insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[9.0, 2.0, 3.0]; 3]);
        {
            let mut game = game(&mut app);
            game.entities[scouts[1]].position = [0.0, 0.0];
            for _ in 0..3 {
                game.step();
            }
            assert!(matches!(game.visibility_status(1, target), Status::Fogged));
        }
        app.world_mut().run_system_once(update).unwrap();
        let second = ghost_mesh(app.world(), original, 1);
        assert_ne!(first, second);
        assert_snapshot_materials(app.world(), original, &live_material);
        assert_eq!(vertices(app.world(), &first), vec![[0.0; 3]; 3]);
        assert_eq!(vertices(app.world(), &second), vec![[9.0, 2.0, 3.0]; 3]);
        {
            let mut game = game(&mut app);
            script_kill(&mut game, "GhostTarget");
            assert!(!game.entities[target].exists());
        }
        app.update();
        assert_eq!(root(&mut app, target), Some(original));
        for owner in [1, 0, 1] {
            app.world_mut().resource_mut::<Match>().observer_player = Some(owner);
            app.world_mut().run_system_once(update).unwrap();
            let memory = app.world().get::<Memory>(original).unwrap();
            for player in 0..2 {
                assert_eq!(
                    *app.world()
                        .get::<Visibility>(memory.players[player].unwrap())
                        .unwrap(),
                    if player == owner {
                        Visibility::Visible
                    } else {
                        Visibility::Hidden
                    }
                );
            }
        }
        {
            let mut game = game(&mut app);
            game.entities[scouts[0]].position = game.entities[target].position;
            for _ in 0..3 {
                game.step();
            }
        }
        app.world_mut().run_system_once(update).unwrap();
        let memory = app.world().get::<Memory>(original).unwrap();
        assert!(memory.players[0].is_none());
        assert!(memory.players[1].is_some());
    }
}

#[cfg(test)]
mod world_tests;

#[cfg(test)]
mod rocks_tests;
