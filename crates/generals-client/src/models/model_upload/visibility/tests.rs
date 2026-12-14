use super::*;
use bevy::{camera::visibility::SetViewVisibility, ecs::system::RunSystemOnce, render::MainWorld};

fn world() -> World {
    let mut world = World::new();
    world.init_resource::<MainWorld>();
    world.init_resource::<References>();
    world.init_resource::<Deferred>();
    world.init_resource::<ExtractedAssets<RenderMesh>>();
    world.insert_resource(ModelMeshes(BTreeSet::new()));
    let mut extract = Schedule::new(ExtractSchedule);
    extract.add_systems((super::super::extract_models, extract_references));
    world.add_schedule(extract);
    world
}

#[test]
fn shared_unmarked_visibility_flushes_latest_mesh_before_allocation() {
    let mut world = world();
    let mut assets = Assets::<Mesh>::default();
    let handle = assets.add(super::super::tests::triangle());
    let id = handle.id();
    let ordinary = {
        let mut main = world.resource_mut::<MainWorld>();
        main.spawn((
            Mesh3d(handle.clone()),
            crate::render::sorted_view::SortedBatch,
            ViewVisibility::default(),
        ));
        main.spawn((Mesh3d(handle), ViewVisibility::default())).id()
    };
    world.run_schedule(ExtractSchedule);
    let changed = super::super::tests::triangle()
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[7.0, -0.0, 13.0]; 3]);
    let expected = changed.create_packed_vertex_buffer_data();
    {
        let mut extracted = world.resource_mut::<ExtractedAssets<RenderMesh>>();
        extracted.extracted.push((id, changed));
        extracted.added.insert(id);
        extracted.modified.insert(id);
    }
    world.run_system_once(defer_invisible).unwrap();
    let extracted = world.resource::<ExtractedAssets<RenderMesh>>();
    assert!(extracted.extracted.is_empty());
    assert!(!extracted.added.contains(&id));
    assert!(!extracted.modified.contains(&id));
    world.run_system_once(restore_markers).unwrap();
    assert!(
        world
            .resource::<ExtractedAssets<RenderMesh>>()
            .added
            .contains(&id)
    );
    world.insert_resource(ExtractedAssets::<RenderMesh>::default());
    world
        .resource_mut::<MainWorld>()
        .get_mut::<ViewVisibility>(ordinary)
        .unwrap()
        .set_visible();
    world.run_schedule(ExtractSchedule);
    world.run_system_once(defer_invisible).unwrap();
    let extracted = world.resource::<ExtractedAssets<RenderMesh>>();
    assert_eq!(extracted.extracted.len(), 1);
    assert_eq!(
        extracted.extracted[0].1.create_packed_vertex_buffer_data(),
        expected
    );
    assert!(extracted.added.contains(&id));
    assert!(extracted.modified.contains(&id));
    assert!(world.resource::<Deferred>().meshes.is_empty());
}

#[test]
fn unused_removal_discards_hidden_payload_without_hiding_allocator_retirement() {
    let mut world = world();
    let mut assets = Assets::<Mesh>::default();
    let handle = assets.add(super::super::tests::triangle());
    let id = handle.id();
    world.resource_mut::<MainWorld>().spawn((
        Mesh3d(handle),
        crate::render::sorted_view::SortedBatch,
        ViewVisibility::default(),
    ));
    world.run_schedule(ExtractSchedule);
    world
        .resource_mut::<ExtractedAssets<RenderMesh>>()
        .extracted
        .push((id, super::super::tests::triangle()));
    world.run_system_once(defer_invisible).unwrap();
    assert!(world.resource::<Deferred>().meshes.contains_key(&id));
    world.run_system_once(restore_markers).unwrap();
    world
        .resource_mut::<ExtractedAssets<RenderMesh>>()
        .removed
        .insert(id);
    world.run_system_once(defer_invisible).unwrap();
    assert!(world.resource::<Deferred>().meshes.is_empty());
    assert!(
        world
            .resource::<ExtractedAssets<RenderMesh>>()
            .removed
            .contains(&id)
    );
}

#[test]
fn hidden_pending_mesh_flushes_when_shared_skinning_or_source_classification_changes() {
    for skinned in [false, true] {
        let mut world = world();
        let mut assets = Assets::<Mesh>::default();
        let mesh = super::super::tests::triangle();
        let expected = mesh.create_packed_vertex_buffer_data();
        let handle = assets.add(mesh.clone());
        let id = handle.id();
        let entity = world
            .resource_mut::<MainWorld>()
            .spawn((
                Mesh3d(handle),
                crate::render::sorted_view::SortedBatch,
                ViewVisibility::default(),
            ))
            .id();
        world.run_schedule(ExtractSchedule);
        world
            .resource_mut::<ExtractedAssets<RenderMesh>>()
            .extracted
            .push((id, mesh));
        world.run_system_once(defer_invisible).unwrap();
        world.run_system_once(restore_markers).unwrap();
        assert!(world.resource::<Deferred>().meshes.contains_key(&id));
        if skinned {
            world
                .resource_mut::<MainWorld>()
                .entity_mut(entity)
                .insert(SkinnedMesh {
                    inverse_bindposes: default(),
                    joints: Vec::new(),
                });
        } else {
            world
                .resource_mut::<MainWorld>()
                .entity_mut(entity)
                .remove::<crate::render::sorted_view::SortedBatch>();
        }
        world.insert_resource(ExtractedAssets::<RenderMesh>::default());
        world.run_schedule(ExtractSchedule);
        world.run_system_once(defer_invisible).unwrap();
        let extracted = world.resource::<ExtractedAssets<RenderMesh>>();
        assert_eq!(extracted.extracted.len(), 1);
        assert_eq!(
            extracted.extracted[0].1.create_packed_vertex_buffer_data(),
            expected
        );
        assert!(extracted.added.contains(&id));
        assert!(extracted.modified.contains(&id));
        assert!(world.resource::<Deferred>().meshes.is_empty());
        assert!(!world.resource::<References>().visible.contains(&id));
    }
}

#[test]
fn hidden_morph_payload_keeps_ordinary_allocator_and_preparation_markers() {
    let mut world = world();
    let mut assets = Assets::<Mesh>::default();
    let mut mesh = super::super::tests::triangle();
    mesh.set_morph_targets(vec![
        bevy::mesh::morph::MorphAttributes::new(
            Vec3::X,
            Vec3::ZERO,
            Vec3::ZERO
        );
        3
    ]);
    let handle = assets.add(mesh.clone());
    let id = handle.id();
    world.resource_mut::<MainWorld>().spawn((
        Mesh3d(handle),
        crate::render::sorted_view::SortedBatch,
        ViewVisibility::default(),
    ));
    world.run_schedule(ExtractSchedule);
    let mut extracted = ExtractedAssets::<RenderMesh>::default();
    extracted.extracted.push((id, mesh));
    extracted.added.insert(id);
    extracted.modified.insert(id);
    world.insert_resource(extracted);
    world.run_system_once(defer_invisible).unwrap();
    let extracted = world.resource::<ExtractedAssets<RenderMesh>>();
    assert_eq!(extracted.extracted.len(), 1);
    assert!(extracted.extracted[0].1.has_morph_targets());
    assert!(extracted.added.contains(&id));
    assert!(extracted.modified.contains(&id));
    assert!(world.resource::<Deferred>().meshes.is_empty());
}
