use super::*;

fn mesh(attributes: u32) -> generals_assets::w3d::Mesh {
    generals_assets::w3d::Mesh {
        name: "synthetic shadow topology".into(),
        bone_name: None,
        attributes,
        sort_level: 0,
        subobject_order: 0,
        bounds: generals_assets::w3d::Bounds {
            min: [0.; 3],
            max: [1.; 3],
        },
        sphere_center: [0.; 3],
        sphere_radius: 1.,
        bound_transform: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0.; 3]],
        positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
        indices: vec![0, 1, 2],
        normals: None,
        materials: None,
        deformation: None,
    }
}

#[test]
fn hidden_last_lod_topology_remains_eligible_when_first_lod_leaf_is_visible() {
    let low = mesh(generals_assets::w3d::MESH_FLAG_HIDDEN);
    assert!(admitted(&low, true));
    assert!(!admitted(&low, false));
    let skin = mesh(generals_assets::w3d::GEOMETRY_TYPE_SKIN);
    assert!(!admitted(&skin, true));
    assert!(admitted(&skin, false));
}

#[test]
fn cached_infinite_light_volume_ignores_small_rotation_and_horizontal_motion() {
    let rows = [Vec3::X, Vec3::Y, Vec3::Z];
    let position = Vec3::new(100., 100., 10.);
    let light = Vec3::new(-5000., -5000., 7071.);
    let volume = Volume {
        rows,
        position,
        light,
        triangles: Vec::new(),
    };
    assert!(!volume.rebuild(rows, position + Vec3::X * 100., light));
    assert!(!volume.rebuild(rows, position + Vec3::Z * 0.05, light));
    assert!(volume.rebuild(rows, position + Vec3::Z * 0.11, light));
    let rotated = |degrees: f32| {
        Mat3::from_rotation_z(degrees.to_radians())
            .transpose()
            .to_cols_array_2d()
            .map(Vec3::from_array)
    };
    assert!(!volume.rebuild(rotated(0.1), position, light));
    assert!(volume.rebuild(rotated(0.3), position, light));
}

#[test]
fn static_baked_and_live_rigid_shadow_geometry_use_the_same_bone_affine_once() {
    use bevy::math::Affine3A;
    let root = Affine3A::from_translation(Vec3::new(20., 30., 40.));
    let bone = Affine3A::from_mat3_translation(
        Mat3::from_cols(Vec3::Y, -Vec3::X, Vec3::Z),
        Vec3::new(2., 3., 4.),
    );
    let point = Vec3::new(5., 7., 11.);
    let expected = Vec3::new(15., 38., 55.);
    assert_eq!(
        mesh_world(root, false, bone).transform_point3(point),
        expected
    );
    assert_eq!(
        mesh_world(root * bone, true, bone).transform_point3(point),
        expected
    );
}

#[test]
fn immobile_padding_uses_native_scene_box_not_tight_visible_triangles() {
    let mut model = generals_assets::w3d::Model::null();
    model.bounds = generals_assets::w3d::Bounds {
        min: [0.; 3],
        max: [1.; 3],
    };
    model.scene_bounds = generals_assets::w3d::Bounds {
        min: [-30., -20., -10.],
        max: [30., 20., 50.],
    };
    let actual = root_bounds(&model, GlobalTransform::IDENTITY);
    // Source/render unit conversion is a binary32 multiply and reciprocal;
    // 1e-5 source units bounds its rounding here (maximum coordinate 50).
    assert!((actual.0 - Vec3::new(-30., -20., -10.)).abs().max_element() < 0.00001);
    assert!((actual.1 - Vec3::new(30., 20., 50.)).abs().max_element() < 0.00001);
}

#[test]
fn immobile_padding_preserves_nonorthogonal_render_object_bounds() {
    let mut model = generals_assets::w3d::Model::null();
    model.scene_bounds = generals_assets::w3d::Bounds {
        min: [0.; 3],
        max: [10., 20., 30.],
    };
    let world = GlobalTransform::from(Mat4::from_cols_array(&[
        1., 0.125, 0., 0., 0.25, 0.75, -0.125, 0., 0.0625, 0., 1.125, 0., 10., 20., -30., 1.,
    ]));
    // Independently expand each signed matrix column over source XYZ bounds,
    // then convert render XZ(-Y) extrema back to source units.
    assert_eq!(
        root_bounds(&model, world),
        (
            Vec3::new(98.75, 300., 200.),
            Vec3::new(117.5, 326.25, 223.75)
        )
    );
}
