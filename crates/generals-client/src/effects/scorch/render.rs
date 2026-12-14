use crate::{
    effects::particles::Particles, playtest::Match, render::source_material::SourceMaterial,
    world::terrain::Terrain,
};
use bevy::{
    camera::{
        primitives::{Aabb, MeshAabb},
        visibility::RenderLayers,
    },
    ecs::system::SystemParam,
    prelude::*,
};

#[derive(Component)]
pub struct Visual {
    pub(super) mesh: Handle<Mesh>,
    pub(super) material: Handle<SourceMaterial>,
    pub(super) placed: bool,
}

#[derive(SystemParam)]
pub struct Art<'w> {
    images: ResMut<'w, Assets<Image>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<SourceMaterial>>,
}

pub fn update(
    mut commands: Commands,
    mut particles: ResMut<Particles>,
    battle: Res<Match>,
    terrain: Res<Terrain>,
    mut art: Art,
    mut visuals: Query<(&Visual, &mut Visibility, &mut Aabb)>,
) {
    let battle = battle.into_inner();
    let terrain_changed = terrain.is_changed();
    let terrain = terrain.into_inner();
    let data = &mut particles.scorches;
    let texture_changed = data.image.is_some();
    if let Some(image) = data.image.take() {
        data.texture = Some(art.images.add(image));
    }
    let texture = data.texture.as_ref();
    let color = data.color;
    for placed in [true, false] {
        let marks = if placed {
            &mut data.placed
        } else {
            &mut data.marks
        };
        let mut mesh =
            (marks.dirty || terrain_changed).then(|| terrain.scorch_mesh(&marks.entries, color));
        marks.dirty = false;
        if let Some(mesh) = &mesh {
            marks.index_count = mesh.indices().map_or(0, bevy::mesh::Indices::len);
        }
        let visible = battle.started && marks.index_count > 0;
        let mut found = false;
        for (visual, mut visibility, mut bounds) in &mut visuals {
            if visual.placed != placed {
                continue;
            }
            found = true;
            if texture_changed && let Some(mut material) = art.materials.get_mut(&visual.material) {
                material.texture = texture.cloned();
            }
            visibility.set_if_neq(if visible {
                Visibility::Visible
            } else {
                Visibility::Hidden
            });
            // Empty source buffers submit nothing while retaining their GPU allocations.
            if marks.index_count > 0
                && let Some(mesh) = mesh.take()
            {
                if let Some(new_bounds) = mesh.compute_aabb() {
                    *bounds = new_bounds;
                }
                if let Some(mut current) = art.meshes.get_mut(&visual.mesh) {
                    *current = mesh;
                }
            }
        }
        if !found
            && marks.index_count > 0
            && let Some(mesh) = mesh.take()
        {
            spawn(&mut commands, texture, &mut art, mesh, visible, placed);
        }
    }
}

fn spawn(
    commands: &mut Commands,
    texture: Option<&Handle<Image>>,
    art: &mut Art,
    mesh: Mesh,
    visible: bool,
    placed: bool,
) {
    let Some(texture) = texture else {
        return;
    };
    let Some(bounds) = mesh.compute_aabb() else {
        return;
    };
    let mesh = art.meshes.add(mesh);
    let mut material =
        SourceMaterial::new([0.0; 3], [0.0; 3], [0.0; 3], 1.0, AlphaMode::Blend, false);
    material.parameters.vertex_diffuse = 4;
    material.parameters.shroud_mode = 1;
    material.texture = Some(texture.clone());
    let material = art.materials.add(material);
    let layer = if placed {
        crate::render::source_material::terrain::STATIC_SCORCH
    } else {
        crate::render::source_material::terrain::SCORCH
    };
    commands.spawn((
        Visual {
            mesh: mesh.clone(),
            material: material.clone(),
            placed,
        },
        Mesh3d(mesh),
        MeshMaterial3d(material),
        Transform::IDENTITY,
        bounds,
        if visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        },
        RenderLayers::from_layers(&[layer]),
    ));
}

#[cfg(all(test, local_validation))]
mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/scorch/render/tests.rs"
    ));
}
