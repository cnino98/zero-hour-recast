//! SH `GameClient::update` and `W3DGhostObject::snapShot`, before drawable update.
pub mod saved;
use super::{Geometry, UnitVisual};
use crate::{
    model_animation::AnimatedPart,
    models::model_render::RenderOrder,
    playtest::Match,
    render::sorted_view::{RenderInstance, submission::ModelSubmission},
    render::source_material::SourceMaterial,
    world::light_environment::{Bounds, DrawPose},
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
    pub(crate) index: usize,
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
    Option<&'static crate::effects::physical_debris::Draw>,
    Option<&'static crate::render::sorted_view::SourceScale>,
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
    Option<&'static crate::models::model_render::RigidMesh>,
);

#[derive(bevy::ecs::system::SystemParam)]
pub struct SnapshotResources<'w> {
    geometry: Res<'w, Geometry>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<SourceMaterial>>,
    mappers: Res<'w, crate::render::source_material::mappers::Mappers>,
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
    timings: Option<Res<crate::render::render_performance::Timings>>,
) {
    let _span = timings.map(|timings| timings.into_inner().span("ghost_snapshots"));
    let battle = battle.into_inner();
    let viewer = battle.viewed_player();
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
    for (root, visual, native, transform, pose, physical, scale, children, memory, mut visible) in
        &mut roots
    {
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
                physical.and_then(crate::effects::physical_debris::Draw::snapshot_transform),
                scale,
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
    physical: Option<crate::effects::physical_debris::FrozenTransform>,
    scale: Option<&crate::render::sorted_view::SourceScale>,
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
    if let Some(physical) = physical {
        commands.entity(entity).insert(physical);
    }
    if let Some(scale) = scale {
        commands
            .entity(entity)
            .insert(crate::render::sorted_view::SourceScale(scale.0));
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
    for (mesh, material, transform, visible, order, layers, animated, submission, bounds, rigid) in
        drawable_parts
    {
        // Only private deformed instance vertices need copying. Original
        // immutable geometry and texture handles remain shared.
        let original = rigid.is_some()
            || animated.is_none_or(|part| {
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
        if let Some(rigid) = rigid {
            child.insert(*rigid);
            if let Some(submission) = submission {
                child.insert(submission.mesh.bounds);
            }
        }
        if let Some(submission) = submission {
            child.insert(submission.clone());
        }
        if let Some(bounds) = bounds {
            child.insert(*bounds);
        }
    }
}

#[cfg(all(test, local_validation))]
mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_view/ghosts/tests.rs"
    ));
}

#[cfg(test)]
mod world_tests;

#[cfg(all(test, local_validation))]
mod rocks_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_view/ghosts/rocks_tests.rs"
    ));
}

#[cfg(all(test, local_validation))]
mod topple_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_view/ghosts/topple_tests.rs"
    ));
}
