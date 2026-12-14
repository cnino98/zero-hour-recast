use super::*;
use crate::render::sorted_view::submission::MeshRegistration;
use bevy::{
    asset::RenderAssetUsages,
    camera::primitives::Aabb,
    math::Affine3A,
    mesh::{Indices, PrimitiveTopology},
};

fn triangle() -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
    )
}

#[test]
fn fountain_accepts_expanded_and_indexed_triangles_but_rejects_invalid_geometry() {
    assert!(has_triangle(&triangle()));
    for indices in [Indices::U16(vec![0, 1, 2]), Indices::U32(vec![2, 1, 0])] {
        assert!(has_triangle(&triangle().with_inserted_indices(indices)));
    }
    for indices in [
        vec![],
        vec![0, 1],
        vec![0, 1, 3],
        vec![0, 0, 0],
        vec![0, 1, 2, 0, 1, 3],
    ] {
        assert!(!has_triangle(
            &triangle().with_inserted_indices(Indices::U32(indices))
        ));
    }
    for positions in [
        vec![],
        vec![[0.0; 3]; 2],
        vec![[0.0; 3]; 3],
        vec![[0.0; 3], [1.0, 0.0, 0.0], [f32::NAN, 1.0, 0.0]],
    ] {
        assert!(!has_triangle(
            &triangle().with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        ));
    }
    let lines = Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default())
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        );
    assert!(!has_triangle(&lines));
}

fn registration() -> Arc<MeshRegistration> {
    Arc::new(MeshRegistration {
        name: "FountainWater".into(),
        house_color: false,
        bounds: Aabb::from_min_max(Vec3::ZERO, Vec3::ONE),
        scene_bounds: Aabb::from_min_max(Vec3::ZERO, Vec3::ONE),
        scene_sphere: bevy::camera::primitives::Sphere {
            center: Vec3::ZERO.into(),
            radius: 0.866_025_4,
        },
        sphere_radius: 1.0,
        sphere_center: Vec3::ZERO,
        vertices: 3,
        indices: 3,
        skin: false,
    })
}

#[test]
fn fountain_correlates_cloned_snapshot_geometry_by_original_part_and_pass() {
    let mut meshes = Assets::<Mesh>::default();
    let live_mesh = meshes.add(triangle());
    // snapshot_parts copies private deformed vertices, but clones the original
    // submission with its shared WW3D mesh registration.
    let snapshot_mesh = meshes.add(meshes.get(&live_mesh).unwrap().clone());
    let live = ModelSubmission {
        rigid_model_world: None,
        mesh: registration(),
        color: [0; 3],
        bound_transform: Affine3A::IDENTITY,
        mesh_order: 0,
        subobject_order: 0,
        pass: 0,
        polygon_order: 0,
        shader: [0; 16],
        vertex_material: vec![0],
    };
    let snapshot = live.clone();
    assert_ne!(snapshot_mesh, live_mesh);
    assert!(same_part(&snapshot, &live));
    let mut moved = live.clone();
    moved.bound_transform = Affine3A::from_translation(Vec3::X);
    assert!(same_part(&snapshot, &moved));
    for changed in 0..5 {
        let mut other = live.clone();
        match changed {
            0 => other.mesh = registration(),
            1 => other.mesh_order = 1,
            2 => other.subobject_order = 1,
            3 => other.pass = 1,
            _ => other.polygon_order = 1,
        }
        assert!(!same_part(&snapshot, &other));
    }
}
