//! Inspect actual frozen drawable roots, submitted meshes and material ownership.
use super::{Check, Phase};
use crate::{
    playtest::Match,
    playtest_view::{Capture, UnitVisual, ghosts::Ghost},
    source_material::SourceMaterial,
};
use bevy::{ecs::system::SystemParam, mesh::VertexAttributeValues, prelude::*};
use std::{
    error::Error,
    hash::{DefaultHasher, Hash, Hasher},
};

struct Part {
    entity: Entity,
    mesh: AssetId<Mesh>,
    material: AssetId<SourceMaterial>,
    pose: [u32; 16],
    vertices: u64,
    opacity: u32,
}
pub(super) struct Snapshot {
    root: Entity,
    parts: Vec<Part>,
}
type GhostRoot = (
    Entity,
    &'static Children,
    &'static GlobalTransform,
    &'static InheritedVisibility,
);
type DrawPart = (
    &'static Mesh3d,
    &'static MeshMaterial3d<SourceMaterial>,
    &'static GlobalTransform,
    &'static InheritedVisibility,
    &'static ViewVisibility,
);
#[derive(SystemParam)]
pub(super) struct View<'w, 's> {
    battle: Res<'w, Match>,
    ghosts: Query<'w, 's, GhostRoot, With<Ghost>>,
    originals: Query<'w, 's, (&'static UnitVisual, &'static InheritedVisibility)>,
    parts: Query<'w, 's, DrawPart>,
    meshes: Res<'w, Assets<Mesh>>,
    materials: Res<'w, Assets<SourceMaterial>>,
    capture: ResMut<'w, Capture>,
    exit: MessageWriter<'w, AppExit>,
}

pub(super) fn inspect(mut check: ResMut<Check>, mut view: View) {
    if check.click.is_some() || !view.capture.ready_for_scenario() {
        return;
    }
    if let Err(error) = inspect_frame(&mut check, &mut view) {
        error!("Observer memory rendered proof: {error}");
        check.phase = Phase::Done;
        view.exit.write(AppExit::error());
    }
}

fn inspect_frame(check: &mut Check, view: &mut View) -> Result<(), Box<dyn Error>> {
    match check.phase {
        Phase::FirstImage if view.battle.observer_player == Some(1) => {
            let Some(snapshot) = view.snapshot(check)? else {
                return Ok(());
            };
            require_hidden_original(check, view)?;
            check.first = Some(snapshot);
            view.capture.intermediate("observer-memory-player1.png");
            check.phase = Phase::WaitFirst;
            println!(
                "Custom observer memory: viewer1 frozen original command center rendered after hidden ordinary sale"
            );
        }
        Phase::SecondImage if view.battle.observer_player == Some(2) => {
            let Some(snapshot) = view.snapshot(check)? else {
                return Ok(());
            };
            let first = check
                .first
                .as_ref()
                .ok_or("first viewer snapshot was not rendered")?;
            if first.root == snapshot.root {
                return Err("observers shared a snapshot root".into());
            }
            view.frozen(first)?;
            require_hidden_original(check, view)?;
            check.second = Some(snapshot);
            view.capture.intermediate("observer-memory-player2.png");
            check.phase = Phase::WaitSecond;
            println!(
                "Custom observer memory: real Back/player2 input selected an independent surviving frozen snapshot"
            );
        }
        Phase::Final if view.battle.observer_player == Some(1) => {
            let first = check.first.as_ref().ok_or("first snapshot missing")?;
            if view.ghosts.get(first.root).is_ok() {
                return Ok(());
            }
            let second = check.second.as_ref().ok_or("second snapshot missing")?;
            view.frozen(second)?;
            if view.ghosts.get(second.root)?.3.get() {
                return Err("other viewer's retained ghost rendered in revealed viewer1".into());
            }
            if view.snapshot(check)?.is_some() {
                return Err("revealed destroyed command center still rendered a ghost".into());
            }
            require_hidden_original(check, view)?;
            view.capture.finish_scenario();
            check.phase = Phase::Done;
            println!(
                "Custom observer memory passed: ordinary scout reveal retired only viewer1; viewer2 geometry, pose and private material opacity survived unchanged"
            );
        }
        _ => {}
    }
    Ok(())
}

fn require_hidden_original(check: &Check, view: &View) -> Result<(), Box<dyn Error>> {
    if view.battle.simulation.entities[check.target].exists() {
        return Err("snapshot proof target was not actually sold and destroyed".into());
    }
    if view
        .originals
        .iter()
        .any(|(visual, visible)| visual.index == check.target && visible.get())
    {
        return Err("live original leaked through observer memory".into());
    }
    Ok(())
}

impl View<'_, '_> {
    fn snapshot(&self, check: &Check) -> Result<Option<Snapshot>, Box<dyn Error>> {
        let expected = Vec2::new(check.focus[0], check.focus[1]) * 0.1;
        let Some((root, children, _, _)) = self.ghosts.iter().find(|(_, _, pose, visible)| {
            let point = pose.translation();
            visible.get() && Vec2::new(point.x, -point.z).distance_squared(expected) < 0.01
        }) else {
            return Ok(None);
        };
        let mut submitted = false;
        let mut parts = Vec::new();
        for child in children.iter() {
            let (mesh, material, pose, inherited, visible) = self.parts.get(child)?;
            if !inherited.get() {
                continue;
            }
            submitted |= visible.get();
            if self
                .materials
                .get(&material.0)
                .ok_or("snapshot material missing")?
                .parameters
                .opacity
                <= 0.0
            {
                return Err(
                    "remembered sold building inherited invisible live material opacity".into(),
                );
            }
            parts.push(Part {
                entity: child,
                mesh: mesh.0.id(),
                material: material.0.id(),
                pose: pose.to_matrix().to_cols_array().map(f32::to_bits),
                vertices: vertex_hash(self.meshes.get(&mesh.0).ok_or("snapshot mesh missing")?)?,
                opacity: self
                    .materials
                    .get(&material.0)
                    .ok_or("snapshot material missing")?
                    .parameters
                    .opacity
                    .to_bits(),
            });
        }
        if !submitted || parts.is_empty() {
            return Ok(None);
        }
        Ok(Some(Snapshot { root, parts }))
    }

    fn frozen(&self, snapshot: &Snapshot) -> Result<(), Box<dyn Error>> {
        self.ghosts.get(snapshot.root)?;
        for saved in &snapshot.parts {
            let (mesh, material, pose, _, _) = self.parts.get(saved.entity)?;
            if mesh.0.id() != saved.mesh
                || material.0.id() != saved.material
                || pose.to_matrix().to_cols_array().map(f32::to_bits) != saved.pose
                || vertex_hash(
                    self.meshes
                        .get(&mesh.0)
                        .ok_or("retained ghost mesh missing")?,
                )? != saved.vertices
                || self
                    .materials
                    .get(&material.0)
                    .ok_or("retained ghost material missing")?
                    .parameters
                    .opacity
                    .to_bits()
                    != saved.opacity
            {
                return Err(
                    "hidden observer snapshot changed geometry, pose or private material".into(),
                );
            }
        }
        Ok(())
    }
}

fn vertex_hash(mesh: &Mesh) -> Result<u64, Box<dyn Error>> {
    let Some(VertexAttributeValues::Float32x3(vertices)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return Err("original snapshot lacks source positions".into());
    };
    let mut hash = DefaultHasher::new();
    for point in vertices {
        point.map(f32::to_bits).hash(&mut hash);
    }
    Ok(hash.finish())
}
