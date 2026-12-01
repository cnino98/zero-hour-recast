use crate::{
    particles::Particles, playtest::Match, source_material::SourceMaterial, terrain::Terrain,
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
        crate::source_material::terrain::STATIC_SCORCH
    } else {
        crate::source_material::terrain::SCORCH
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

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::asset::AssetPlugin;

    fn app() -> App {
        let (assets, battle) = crate::cleanup_verification::tests::installed();
        let map = generals_assets::map::MapData::parse(
            &assets.read(crate::playtest::MAP_NAME).unwrap().bytes,
        )
        .unwrap();
        let terrain = Terrain::new(map.heightmap, map.tiles, true, true).unwrap();
        let mut particles = Particles::draw_order_fixture(&[]);
        particles.scorches.add([100.0, 100.0, 0.0], 16.0, 1);
        particles.scorches.placed.add([150.0, 150.0, 0.0], 24.0, 3);
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<SourceMaterial>();
        particles.scorches.texture = Some(
            app.world_mut()
                .resource_mut::<Assets<Image>>()
                .add(Image::default()),
        );
        app.insert_resource(battle)
            .insert_resource(terrain)
            .insert_resource(particles)
            .add_systems(Update, update);
        app
    }

    #[test]
    #[ignore = "requires original game installation"]
    fn populated_scorch_clear_and_resume_never_uploads_empty_geometry() {
        let mut app = app();
        app.update();
        let entity = app
            .world_mut()
            .query::<EntityRef>()
            .iter(app.world())
            .find(|entity| entity.get::<Visual>().is_some_and(|visual| !visual.placed))
            .unwrap()
            .id();
        let handle = app.world().get::<Visual>(entity).unwrap().mesh.clone();
        let static_entity = app
            .world_mut()
            .query::<EntityRef>()
            .iter(app.world())
            .find(|entity| entity.get::<Visual>().is_some_and(|visual| visual.placed))
            .unwrap()
            .id();
        let static_handle = app
            .world()
            .get::<Visual>(static_entity)
            .unwrap()
            .mesh
            .clone();
        let static_before = app
            .world()
            .resource::<Assets<Mesh>>()
            .get(&static_handle)
            .unwrap()
            .clone();
        assert!(
            static_before
                .indices()
                .is_some_and(|indices| !indices.is_empty())
        );
        let before = app
            .world()
            .resource::<Assets<Mesh>>()
            .get(&handle)
            .unwrap()
            .clone();
        assert!(before.count_vertices() > 0);
        app.world_mut().resource_mut::<Particles>().scorches.clear();
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(entity).unwrap(),
            Visibility::Hidden
        );
        assert_eq!(
            *app.world().get::<Visibility>(static_entity).unwrap(),
            Visibility::Visible
        );
        let static_after = app
            .world()
            .resource::<Assets<Mesh>>()
            .get(&static_handle)
            .unwrap();
        assert_eq!(static_after.indices(), static_before.indices());
        assert_eq!(
            static_after.attribute(Mesh::ATTRIBUTE_POSITION),
            static_before.attribute(Mesh::ATTRIBUTE_POSITION)
        );
        let retained = app.world().resource::<Assets<Mesh>>().get(&handle).unwrap();
        assert_eq!(retained.indices(), before.indices());
        assert_eq!(
            retained.attribute(Mesh::ATTRIBUTE_POSITION),
            before.attribute(Mesh::ATTRIBUTE_POSITION),
        );
        app.world_mut()
            .resource_mut::<Particles>()
            .scorches
            .add([200.0, 200.0, 0.0], 24.0, 2);
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(entity).unwrap(),
            Visibility::Visible
        );
        assert_eq!(app.world().get::<Visual>(entity).unwrap().mesh, handle);
        let resumed = app.world().resource::<Assets<Mesh>>().get(&handle).unwrap();
        assert!(resumed.count_vertices() > 0);
        assert_ne!(
            resumed.attribute(Mesh::ATTRIBUTE_POSITION),
            before.attribute(Mesh::ATTRIBUTE_POSITION),
        );
    }
    #[test]
    #[ignore = "requires original game installation"]
    fn reloaded_original_atlas_rebinds_both_cached_scorch_materials() {
        let mut app = app();
        app.update();
        let old = app
            .world()
            .resource::<Particles>()
            .scorches
            .texture
            .clone()
            .unwrap();
        app.world_mut().resource_mut::<Particles>().scorches.image = Some(Image::default());
        app.update();
        let new = app
            .world()
            .resource::<Particles>()
            .scorches
            .texture
            .clone()
            .unwrap();
        assert_ne!(old, new);
        let mut query = app.world_mut().query::<&Visual>();
        let materials = app.world().resource::<Assets<SourceMaterial>>();
        let mut found = [false; 2];
        for visual in query.iter(app.world()) {
            assert_eq!(
                materials.get(&visual.material).unwrap().texture.as_ref(),
                Some(&new)
            );
            found[usize::from(visual.placed)] = true;
        }
        assert_eq!(found, [true; 2]);
    }
}
