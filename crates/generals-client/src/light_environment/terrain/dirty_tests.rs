//! The old unconditional paint/copy is the byte oracle; actual apply owns event gating.
use super::{MeshState, Parameters, Region, SourceMaterial, illuminate};
#[cfg(local_validation)]
use super::{Resources, TerrainState};
#[cfg(local_validation)]
use bevy::asset::AssetPlugin;
use bevy::asset::RenderAssetUsages;
#[cfg(local_validation)]
use bevy::ecs::system::SystemState;
use bevy::mesh::Indices;
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use bevy::render::render_resource::PrimitiveTopology;
use num_traits::ToPrimitive;
#[cfg(local_validation)]
use std::collections::BTreeSet;

fn mesh(x: f32) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [x, 0.0, 0.0],
            [x + 1.0, 0.0, 0.0],
            [x + 1.0, 0.0, -1.0],
            [x, 0.0, -1.0],
        ],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 4])
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_COLOR,
        vec![[1.0, 0.75, 0.5, 127.0 / 255.0]; 4],
    )
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}

fn cached(mesh: &Mesh, parameters: &Parameters) -> MeshState {
    let Some(VertexAttributeValues::Float32x4(original)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
    else {
        panic!("colors");
    };
    MeshState {
        revision: (0, 0),
        original: original.clone(),
        baseline: Vec::new(),
        parameters: parameters.clone(),
        positions: [Vec4::ZERO; 20],
        colors: [Vec4::ZERO; 20],
        ambient: [Vec4::ZERO; 20],
        regions: [None; 20],
        output: Vec::new(),
        quad_rows: std::collections::BTreeMap::new(),
        affected: Vec::new(),
        corner_groups: Vec::new(),
        corner_keys: std::collections::BTreeMap::new(),
        corners: Vec::new(),
        paint_stamp: 0,
    }
}

fn copy_output(mesh: &mut Mesh, state: &MeshState) {
    let Some(VertexAttributeValues::Float32x4(output)) = mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    else {
        panic!("colors");
    };
    output.copy_from_slice(&state.output);
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/light_environment/terrain/dirty_tests/installed_items.rs"
));

#[test]
fn actual_mesh_bits_and_rebuilt_height_baseline_are_not_hidden_by_cache() {
    let parameters =
        SourceMaterial::new([1.0; 3], [1.0; 3], [0.0; 3], 1.0, AlphaMode::Opaque, false).parameters;
    let mut mesh = mesh(0.0);
    let mut state = cached(&mesh, &parameters);
    let positions = [Vec4::ZERO; 20];
    let colors = [Vec4::ZERO; 20];
    let regions = [None; 20];
    assert!(state.prepare(&mesh, (0, 0), parameters.clone()));
    assert!(state.paint(
        &mesh,
        &positions,
        &colors,
        &colors.map(|value| value.truncate().extend(1.0)),
        &regions
    ));
    copy_output(&mut mesh, &state);
    assert!(!state.paint(
        &mesh,
        &positions,
        &colors,
        &colors.map(|value| value.truncate().extend(1.0)),
        &regions
    ));
    let Some(VertexAttributeValues::Float32x4(actual)) = mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    else {
        panic!("colors");
    };
    actual[0][0] = -0.0;
    assert!(
        state.paint(
            &mesh,
            &positions,
            &colors,
            &colors.map(|value| value.truncate().extend(1.0)),
            &regions
        ),
        "signed zero is a real bit change even with no intersecting light"
    );
    copy_output(&mut mesh, &state);
    // A height rebuild replaces authored colors/normals before revision advances.
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.5, 0.25, 1.0, 0.25]; 4]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.8, 0.6]; 4]);
    let mut changed = parameters;
    changed.scene_ambient = Vec4::splat(0.5);
    let mut expected = mesh.clone();
    let mut oracle = cached(&mesh, &changed);
    assert!(state.prepare(&mesh, (0, 1), changed.clone()));
    assert!(oracle.prepare(&expected, (0, 1), changed));
    old_paint(
        &mut oracle,
        &expected,
        &positions,
        &colors,
        &colors.map(|value| value.truncate().extend(1.0)),
        &regions,
    );
    copy_output(&mut expected, &oracle);
    assert!(state.paint(
        &mesh,
        &positions,
        &colors,
        &colors.map(|value| value.truncate().extend(1.0)),
        &regions
    ));
    copy_output(&mut mesh, &state);
    assert_eq!(
        mesh.create_packed_vertex_buffer_data(),
        expected.create_packed_vertex_buffer_data()
    );
    assert_eq!(state.revision, (0, 1));
    assert!(!state.paint(
        &mesh,
        &positions,
        &colors,
        &colors.map(|value| value.truncate().extend(1.0)),
        &regions
    ));
}

// Verbatim pre-change paint body (only self renamed to state). This intentionally
// retains unconditional writes independently of the new dirty-result comparison.
fn old_paint(
    state: &mut MeshState,
    mesh: &Mesh,
    positions: &[Vec4; 20],
    colors: &[Vec4; 20],
    ambient: &[Vec4; 20],
    regions: &[Option<Region>; 20],
) {
    let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("native terrain positions");
    };
    let Some(VertexAttributeValues::Float32x3(normals)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
    else {
        panic!("native terrain normals");
    };
    for (quad_index, quad) in points.chunks_exact(4).enumerate() {
        let x = quad
            .iter()
            .map(|point| point[0])
            .fold(f32::INFINITY, f32::min);
        let y = quad
            .iter()
            .map(|point| -point[2])
            .fold(f32::INFINITY, f32::min);
        let x = x.to_i32().expect("native quad grid X");
        let y = y.to_i32().expect("native quad grid Y");
        if !regions.iter().flatten().any(|region| {
            [region.current, region.previous].iter().any(|bounds| {
                bounds[0] <= x + 1 && bounds[2] >= x && bounds[1] <= y + 1 && bounds[3] >= y
            })
        }) {
            continue;
        }
        for (corner, point) in quad.iter().enumerate() {
            let index = quad_index * 4 + corner;
            let point = Vec3::new(point[0] * 10.0, -point[2] * 10.0, point[1] * 10.0);
            let normal = normals[index];
            let normal = Vec3::new(normal[0], -normal[2], normal[1]);
            state.output[index] = illuminate(
                state.baseline[index],
                point,
                normal,
                positions,
                colors,
                ambient,
            )
            .map(|channel| f32::from(channel) / 255.0);
        }
    }
}
