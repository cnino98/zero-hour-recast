use super::*;
#[cfg(local_validation)]
use crate::playtest_view;
#[cfg(local_validation)]
use crate::render::source_material::SourceMaterial;
#[cfg(local_validation)]
use crate::world::terrain::Terrain;
#[cfg(local_validation)]
use bevy::asset::AssetPlugin;
#[cfg(local_validation)]
use bevy::transform::TransformSystems;
#[cfg(local_validation)]
use generals_sim::skirmish::Faction;
#[cfg(local_validation)]
use generals_sim::skirmish::Kind;
#[cfg(local_validation)]
use generals_sim::skirmish::Skirmish;
#[cfg(local_validation)]
use generals_sim::skirmish::physical_ocl::List;

#[test]
fn physical_matrix_keeps_native_axis_conversion_and_nonorthogonal_basis() {
    let position = [100.0, 200.0, 30.0];
    let basis = [[0.0, -1.0, 0.25], [1.0, 0.0, -0.125], [0.0625, 0.0, 1.0]];
    let transform = source_transform(position, basis);
    for point in [
        [0.0; 3],
        [10.0, 0.0, 0.0],
        [0.0, 20.0, 0.0],
        [0.0, 0.0, 40.0],
    ] {
        let source: [f32; 3] = std::array::from_fn(|axis| {
            let products =
                std::array::from_fn::<_, 3, _>(|column| basis[axis][column] * point[column]);
            position[axis] + (products[0] + products[1] + products[2])
        });
        let actual =
            transform.transform_point(Vec3::new(point[0] * 0.1, point[2] * 0.1, -point[1] * 0.1));
        let expected = [source[0] * 0.1, source[2] * 0.1, -source[1] * 0.1];
        assert_eq!(
            actual.to_array().map(f32::to_bits),
            expected.map(f32::to_bits)
        );
    }
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/physical_debris/tests/installed_items.rs"
));

#[test]
fn independent_snapshot_preserves_nonorthogonal_world_and_child_matrices_after_propagation() {
    let matrix = Mat4::from_cols_array(&[
        1.0, 0.125, 0.0, 0.0, 0.25, 0.75, -0.125, 0.0, 0.0625, 0.0, 1.125, 0.0, 10.0, 20.0, -30.0,
        1.0,
    ]);
    let draw = Draw(
        Some(GlobalTransform::from(matrix)),
        animation::Playback::new(),
    );
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin))
        .add_systems(
            PostUpdate,
            transform_frozen.after(bevy::transform::TransformSystems::Propagate),
        );
    let root = app
        .world_mut()
        .spawn((
            Transform::from_xyz(10.0, 20.0, -30.0),
            draw.snapshot_transform().unwrap(),
        ))
        .id();
    let child = app
        .world_mut()
        .spawn((ChildOf(root), Transform::from_xyz(2.0, 3.0, 4.0)))
        .id();
    for _ in 0..3 {
        app.update();
        assert_eq!(
            app.world()
                .get::<GlobalTransform>(root)
                .unwrap()
                .to_matrix()
                .to_cols_array()
                .map(f32::to_bits),
            matrix.to_cols_array().map(f32::to_bits),
        );
        // Independently expand the three columns against the child translation.
        let position = app
            .world()
            .get::<GlobalTransform>(child)
            .unwrap()
            .translation();
        assert_eq!(position, Vec3::new(13.0, 22.5, -25.875));
        app.world_mut()
            .get_mut::<Transform>(root)
            .unwrap()
            .translation
            .x += 1.0;
    }
}
