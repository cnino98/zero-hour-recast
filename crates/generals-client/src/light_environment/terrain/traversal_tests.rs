use super::*;
use bevy::{asset::RenderAssetUsages, render::render_resource::PrimitiveTopology};

fn mesh(cells: &[(i32, i32)]) -> Mesh {
    let points: Vec<_> = cells
        .iter()
        .flat_map(|&(x, y)| {
            let x = x.to_f32().unwrap();
            let y = y.to_f32().unwrap();
            [
                [x, 0.0, -y],
                [x + 1.0, 0.0, -y],
                [x + 1.0, 0.0, -y - 1.0],
                [x, 0.0, -y - 1.0],
            ]
        })
        .collect();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        vec![[0.0, 1.0, 0.0]; cells.len() * 4],
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_COLOR,
        vec![[0.5, 0.75, 1.0, 127.0 / 255.0]; cells.len() * 4],
    )
}

fn state(mesh: &Mesh) -> MeshState {
    let Some(VertexAttributeValues::Float32x4(original)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
    else {
        unreachable!();
    };
    let parameters =
        SourceMaterial::new([1.0; 3], [1.0; 3], [0.0; 3], 1.0, AlphaMode::Opaque, false).parameters;
    let mut state = MeshState {
        revision: (0, 0),
        original: original.clone(),
        baseline: Vec::new(),
        parameters: parameters.clone(),
        positions: [Vec4::ZERO; 20],
        colors: [Vec4::ZERO; 20],
        ambient: [Vec4::ZERO; 20],
        regions: [None; 20],
        output: Vec::new(),
        quad_rows: BTreeMap::new(),
        affected: Vec::new(),
        corner_groups: Vec::new(),
        corner_keys: BTreeMap::new(),
        corners: Vec::new(),
        paint_stamp: 0,
    };
    state.prepare(mesh, (0, 0), parameters);
    state
}

// Independent old traversal: derive each coordinate from the live quad and
// test every region directly, without the production index or range bounds.
fn full_scan(mesh: &Mesh, regions: &[Option<Region>; 20]) -> Vec<usize> {
    let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        unreachable!();
    };
    points
        .chunks_exact(4)
        .enumerate()
        .filter_map(|(index, quad)| {
            let x = quad
                .iter()
                .map(|point| point[0])
                .fold(f32::INFINITY, f32::min)
                .to_i32()
                .unwrap();
            let y = quad
                .iter()
                .map(|point| -point[2])
                .fold(f32::INFINITY, f32::min)
                .to_i32()
                .unwrap();
            regions
                .iter()
                .flatten()
                .any(|region| {
                    [region.current, region.previous].iter().any(|bounds| {
                        bounds[0] <= x + 1 && bounds[2] >= x && bounds[1] <= y + 1 && bounds[3] >= y
                    })
                })
                .then_some(index)
        })
        .collect()
}

fn paint_reference(
    state: &mut MeshState,
    mesh: &Mesh,
    positions: &[Vec4; 20],
    colors: &[Vec4; 20],
    ambient: &[Vec4; 20],
    regions: &[Option<Region>; 20],
) -> bool {
    let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        unreachable!()
    };
    let Some(VertexAttributeValues::Float32x3(normals)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
    else {
        unreachable!()
    };
    for quad in full_scan(mesh, regions) {
        for index in quad * 4..quad * 4 + 4 {
            let point = points[index];
            let normal = normals[index];
            state.output[index] = illuminate(
                state.baseline[index],
                Vec3::new(
                    point[0] * RENDER_TO_SOURCE,
                    -point[2] * RENDER_TO_SOURCE,
                    point[1] * RENDER_TO_SOURCE,
                ),
                Vec3::new(normal[0], -normal[2], normal[1]),
                positions,
                colors,
                ambient,
            )
            .map(|channel| f32::from(channel) / 255.0);
        }
    }
    let Some(VertexAttributeValues::Float32x4(actual)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
    else {
        unreachable!()
    };
    actual
        .iter()
        .flatten()
        .map(|value| value.to_bits())
        .ne(state.output.iter().flatten().map(|value| value.to_bits()))
}

#[test]
fn indexed_regions_match_full_scan_for_sparse_wide_and_arbitrary_quad_order() {
    let cells = [
        (4096, 300),
        (-4, -3),
        (1, 1),
        (4096, 300),
        (0, 0),
        (-1, 2),
        (5, -3),
        (80, 90),
    ];
    let mesh = mesh(&cells);
    let rows = index_quads(&mesh);
    let mut selected = Vec::new();
    let mut regions = [None; 20];
    for x in -6..8 {
        for y in -5..5 {
            regions[0] = Some(Region {
                current: [x, y, x + 2, y + 1],
                previous: [-5, -4, -2, -1],
            });
            regions[1] = Some(Region {
                current: [4096, 300, 4096, 300],
                previous: [x, y, x + 2, y + 1],
            });
            select_quads(&rows, &regions, &mut selected);
            assert_eq!(selected, full_scan(&mesh, &regions));
        }
    }
    regions.fill(None);
    select_quads(&rows, &regions, &mut selected);
    assert!(selected.is_empty());
    regions[0] = Some(Region {
        current: [5, 5, 1, 1],
        previous: [i32::MIN, i32::MIN, i32::MIN, i32::MIN],
    });
    select_quads(&rows, &regions, &mut selected);
    assert_eq!(selected, full_scan(&mesh, &regions));
}

#[test]
fn indexed_paint_matches_old_bits_for_moved_disabled_and_overlapping_lights() {
    let mut mesh = mesh(&[(100, 100), (-1, -1), (0, 0), (1, 0), (0, 0)]);
    let mut actual = state(&mesh);
    let mut expected = state(&mesh);
    let mut positions = [Vec4::ZERO; 20];
    let mut colors = [Vec4::ZERO; 20];
    let mut regions = [None; 20];
    for frame in 0..4 {
        positions[0] = if frame == 3 {
            Vec4::ZERO
        } else {
            Vec4::new(frame.to_f32().unwrap() * 10.0, 0.0, 5.0, 35.0)
        };
        positions[1] = Vec4::new(10.0, 0.0, 8.0, 40.0);
        colors[0] = Vec4::splat(0.25);
        colors[1] = Vec4::splat(0.1);
        regions[0] = Some(Region {
            current: [frame - 2, -2, frame + 2, 2],
            previous: [frame - 3, -2, frame + 1, 2],
        });
        regions[1] = Some(Region {
            current: [-2, -2, 3, 2],
            previous: [-2, -2, 3, 2],
        });
        assert_eq!(
            actual.paint(
                &mesh,
                &positions,
                &colors,
                &colors.map(|value| value.truncate().extend(1.0)),
                &regions
            ),
            paint_reference(
                &mut expected,
                &mesh,
                &positions,
                &colors,
                &colors.map(|value| value.truncate().extend(1.0)),
                &regions
            )
        );
        assert_eq!(
            actual
                .output
                .iter()
                .map(|color| color.map(f32::to_bits))
                .collect::<Vec<_>>(),
            expected
                .output
                .iter()
                .map(|color| color.map(f32::to_bits))
                .collect::<Vec<_>>()
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, actual.output.clone());
    }
    assert!(!actual.paint(
        &mesh,
        &positions,
        &colors,
        &colors.map(|value| value.truncate().extend(1.0)),
        &regions
    ));
    let Some(VertexAttributeValues::Float32x4(output)) = mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    else {
        unreachable!()
    };
    output[0][0] = -0.0;
    assert!(
        actual.paint(
            &mesh,
            &positions,
            &colors,
            &colors.map(|value| value.truncate().extend(1.0)),
            &regions
        ),
        "repair another writer even outside selected regions"
    );
}

#[test]
fn generation_height_and_material_changes_preserve_indexed_output() {
    let mut mesh = mesh(&[(0, 0), (200, 300)]);
    let mut actual = state(&mesh);
    let mut expected = state(&mesh);
    for revision in [(0, 0), (0, 1), (1, 1)] {
        if revision != (0, 0) {
            let Some(VertexAttributeValues::Float32x3(points)) =
                mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
            else {
                unreachable!()
            };
            for point in points {
                point[0] += 2.0;
                point[1] += 0.5;
            }
        }
        let mut parameters = actual.parameters.clone();
        parameters.emissive = Vec4::splat(0.125);
        actual.prepare(&mesh, revision, parameters.clone());
        expected.prepare(&mesh, revision, parameters);
        let mut regions = [None; 20];
        regions[0] = Some(Region {
            current: [0, -1, 10, 2],
            previous: [199, 299, 220, 302],
        });
        let positions = [Vec4::new(20.0, 0.0, 0.0, 50.0); 20];
        let colors = [Vec4::splat(0.01); 20];
        assert_eq!(
            actual.paint(
                &mesh,
                &positions,
                &colors,
                &colors.map(|value| value.truncate().extend(1.0)),
                &regions
            ),
            paint_reference(
                &mut expected,
                &mesh,
                &positions,
                &colors,
                &colors.map(|value| value.truncate().extend(1.0)),
                &regions
            )
        );
        assert_eq!(actual.affected, full_scan(&mesh, &regions));
        assert_eq!(
            actual
                .output
                .iter()
                .map(|color| color.map(f32::to_bits))
                .collect::<Vec<_>>(),
            expected
                .output
                .iter()
                .map(|color| color.map(f32::to_bits))
                .collect::<Vec<_>>()
        );
    }
}

fn assert_paint_equal(
    actual: &mut MeshState,
    expected: &mut MeshState,
    mesh: &Mesh,
    positions: &[Vec4; 20],
    colors: &[Vec4; 20],
    regions: &[Option<Region>; 20],
) {
    assert_eq!(
        actual.paint(
            mesh,
            positions,
            colors,
            &colors.map(|value| value.truncate().extend(1.0)),
            regions
        ),
        paint_reference(
            expected,
            mesh,
            positions,
            colors,
            &colors.map(|value| value.truncate().extend(1.0)),
            regions
        )
    );
    let mut actual_mesh = mesh.clone();
    actual_mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, actual.output.clone());
    let mut expected_mesh = mesh.clone();
    expected_mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, expected.output.clone());
    assert_eq!(
        actual_mesh.create_packed_vertex_buffer_data(),
        expected_mesh.create_packed_vertex_buffer_data()
    );
}

fn computed_corners(state: &MeshState) -> usize {
    // The production stamp is committed only after illuminate returns, once
    // per evaluated group. Count that work, not just the prepared group count.
    state
        .corners
        .iter()
        .filter(|corner| corner.stamp == state.paint_stamp)
        .count()
}

#[test]
fn shared_corners_compute_once_per_paint_and_preserve_each_authored_alpha() {
    let mut mesh = mesh(&[(0, 0), (1, 0), (0, 1), (1, 1)]);
    let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    else {
        unreachable!();
    };
    for (index, color) in colors.iter_mut().enumerate() {
        color[3] = (index % 4).to_f32().unwrap() * 0.25;
    }
    let mut actual = state(&mesh);
    let mut expected = state(&mesh);
    let mut positions = [Vec4::ZERO; 20];
    let mut colors = [Vec4::ZERO; 20];
    let mut regions = [None; 20];
    regions[0] = Some(Region {
        current: [-2, -2, 4, 4],
        previous: [-2, -2, 4, 4],
    });
    positions[0] = Vec4::new(10.0, 10.0, 5.0, 35.0);
    positions[19] = Vec4::new(0.0, 0.0, 8.0, 40.0);
    for intensity in [0.25, 0.125, 0.0] {
        colors[0] = Vec4::splat(intensity);
        colors[19] = Vec4::splat(intensity * 0.5);
        assert_paint_equal(
            &mut actual,
            &mut expected,
            &mesh,
            &positions,
            &colors,
            &regions,
        );
        assert_eq!(actual.affected.len() * 4, 16);
        assert_eq!(computed_corners(&actual), 9);
        assert!(
            actual
                .output
                .iter()
                .zip(&actual.baseline)
                .all(|(output, baseline)| output[3].to_bits()
                    == (f32::from(baseline[3]) / 255.0).to_bits())
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, actual.output.clone());
    }
    // A wrapped invocation stamp cannot accidentally reuse an ancient result.
    actual.paint_stamp = u64::MAX;
    colors[0] = Vec4::splat(0.375);
    assert_paint_equal(
        &mut actual,
        &mut expected,
        &mesh,
        &positions,
        &colors,
        &regions,
    );
    assert_eq!(computed_corners(&actual), 9);
    positions.fill(Vec4::ZERO);
    assert_paint_equal(
        &mut actual,
        &mut expected,
        &mesh,
        &positions,
        &colors,
        &regions,
    );
    regions.fill(None);
    assert_paint_equal(
        &mut actual,
        &mut expected,
        &mesh,
        &positions,
        &colors,
        &regions,
    );
    assert_eq!(computed_corners(&actual), 0);
}

#[test]
fn corner_keys_separate_bit_distinct_positions_normals_and_baseline_rgb() {
    let mut mesh = mesh(&[(-4, -3), (-4, -3)]);
    let Some(VertexAttributeValues::Float32x3(normals)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
    else {
        unreachable!();
    };
    normals[4][0] = f32::from_bits(1);
    let Some(VertexAttributeValues::Float32x3(points)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    else {
        unreachable!();
    };
    points[6][1] = -0.0;
    let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    else {
        unreachable!();
    };
    colors[5][0] = 0.25;
    colors[7][3] = 32.0 / 255.0;
    let mut actual = state(&mesh);
    let mut expected = state(&mesh);
    let mut parameters = actual.parameters.clone();
    parameters.emissive = Vec4::ONE;
    actual.prepare(&mesh, (0, 0), parameters.clone());
    expected.prepare(&mesh, (0, 0), parameters);

    let mut regions = [None; 20];
    regions[0] = Some(Region {
        current: [-5, -4, -2, -1],
        previous: [-5, -4, -2, -1],
    });
    let positions = [Vec4::new(-30.0, -20.0, 8.0, 35.0); 20];
    let colors = [Vec4::splat(0.01); 20];
    assert_paint_equal(
        &mut actual,
        &mut expected,
        &mesh,
        &positions,
        &colors,
        &regions,
    );
    assert_ne!(actual.corner_groups[0], actual.corner_groups[4]);
    assert_ne!(actual.corner_groups[1], actual.corner_groups[5]);
    assert_ne!(actual.corner_groups[2], actual.corner_groups[6]);
    assert_eq!(actual.corner_groups[3], actual.corner_groups[7]);
    assert_eq!(computed_corners(&actual), 7);
    assert_ne!(actual.output[3][3].to_bits(), actual.output[7][3].to_bits());
}

#[test]
fn cached_corner_preserves_native_invalid_rgb_overflow_into_each_alpha() {
    let mut mesh = mesh(&[(0, 0), (0, 0)]);
    let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    else {
        unreachable!();
    };
    for (index, color) in colors.iter_mut().enumerate() {
        color[3] = if index < 4 { 0.0 } else { 32.0 / 255.0 };
    }
    let mut actual = state(&mesh);
    let mut expected = state(&mesh);
    let mut positions = [Vec4::ZERO; 20];
    let mut colors = [Vec4::ZERO; 20];
    let mut regions = [None; 20];
    regions[0] = Some(Region {
        current: [-1, -1, 2, 2],
        previous: [-1, -1, 2, 2],
    });
    positions[0] = Vec4::new(0.0, 0.0, 5.0, 35.0);
    colors[0] = Vec4::new(0.0, 0.0, f32::from_bits(0xffc0_0000), 0.0);
    assert_paint_equal(
        &mut actual,
        &mut expected,
        &mesh,
        &positions,
        &colors,
        &regions,
    );
    assert_eq!(computed_corners(&actual), 4);
    assert!(
        actual
            .output
            .iter()
            .all(|color| color[3].to_bits() == 1.0_f32.to_bits())
    );
    positions[0] = Vec4::new(0.0, 0.0, 0.0, 21.0);
    colors[0] = Vec4::splat(0.25);
    assert_paint_equal(
        &mut actual,
        &mut expected,
        &mesh,
        &positions,
        &colors,
        &regions,
    );
    assert_eq!(computed_corners(&actual), 4);
}

#[test]
fn baseline_and_height_revisions_split_previously_shared_corner_inputs() {
    let mut mesh = mesh(&[(0, 0), (0, 0)]);
    let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    else {
        unreachable!();
    };
    colors[4][0] = 0.25;
    let mut actual = state(&mesh);
    let mut expected = state(&mesh);
    let mut regions = [None; 20];
    regions[0] = Some(Region {
        current: [-1, -1, 4, 4],
        previous: [-1, -1, 4, 4],
    });
    let positions = [Vec4::new(5.0, 5.0, 10.0, 35.0); 20];
    let colors = [Vec4::splat(0.01); 20];
    assert_paint_equal(
        &mut actual,
        &mut expected,
        &mesh,
        &positions,
        &colors,
        &regions,
    );
    assert_eq!(computed_corners(&actual), 4);
    let mut parameters = actual.parameters.clone();
    parameters.emissive = Vec4::ONE;
    actual.prepare(&mesh, (0, 0), parameters.clone());
    expected.prepare(&mesh, (0, 0), parameters.clone());
    assert_paint_equal(
        &mut actual,
        &mut expected,
        &mesh,
        &positions,
        &colors,
        &regions,
    );
    assert_eq!(computed_corners(&actual), 5);
    let Some(VertexAttributeValues::Float32x3(points)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    else {
        unreachable!();
    };
    for point in &mut points[4..] {
        point[0] += 1.0;
    }
    actual.prepare(&mesh, (0, 1), parameters.clone());
    expected.prepare(&mesh, (0, 1), parameters);
    assert_paint_equal(
        &mut actual,
        &mut expected,
        &mesh,
        &positions,
        &colors,
        &regions,
    );
    assert_eq!(computed_corners(&actual), 7);
}

#[test]
fn sparse_wide_first_light_and_revision_group_only_touched_corners() {
    let cells: Vec<_> = (0..4_096).map(|index| (index * 8, -4)).collect();
    let mesh = mesh(&cells);
    let mut actual = state(&mesh);
    let mut expected = state(&mesh);
    let mut regions = [None; 20];
    let mut positions = [Vec4::ZERO; 20];
    let colors = [Vec4::splat(0.125); 20];
    assert_paint_equal(
        &mut actual,
        &mut expected,
        &mesh,
        &positions,
        &colors,
        &regions,
    );
    assert!(actual.corner_groups.is_empty());
    assert!(actual.corner_keys.is_empty());
    assert!(actual.corners.is_empty());
    let first = [0, -4, 0, -4];
    let last = [32_760, -4, 32_760, -4];
    regions[0] = Some(Region {
        current: first,
        previous: first,
    });
    positions[0] = Vec4::new(0.0, -40.0, 5.0, 21.0);
    for _ in 0..2 {
        assert_paint_equal(
            &mut actual,
            &mut expected,
            &mesh,
            &positions,
            &colors,
            &regions,
        );
        assert_eq!(actual.corner_keys.len(), 4);
        assert_eq!(actual.corners.len(), 4);
        assert_eq!(computed_corners(&actual), 4);
        assert_eq!(
            actual
                .corner_groups
                .iter()
                .filter(|&&group| group != UNGROUPED_CORNER)
                .count(),
            4
        );
    }
    regions[0] = Some(Region {
        current: last,
        previous: first,
    });
    positions[0].x = 327_600.0;
    assert_paint_equal(
        &mut actual,
        &mut expected,
        &mesh,
        &positions,
        &colors,
        &regions,
    );
    assert_eq!(actual.corner_keys.len(), 8);
    assert_eq!(actual.corners.len(), 8);
    assert_eq!(computed_corners(&actual), 8);
    let parameters = actual.parameters.clone();
    actual.prepare(&mesh, (0, 1), parameters.clone());
    expected.prepare(&mesh, (0, 1), parameters);
    assert!(actual.corner_groups.is_empty());
    assert!(actual.corner_keys.is_empty());
    assert!(actual.corners.is_empty());
    regions[0] = Some(Region {
        current: last,
        previous: last,
    });
    assert_paint_equal(
        &mut actual,
        &mut expected,
        &mesh,
        &positions,
        &colors,
        &regions,
    );
    assert_eq!(actual.corner_keys.len(), 4);
    assert_eq!(computed_corners(&actual), 4);
    assert_eq!(&actual.corner_groups[..4], &[UNGROUPED_CORNER; 4]);
    assert_eq!(
        actual
            .corner_groups
            .iter()
            .filter(|&&group| group != UNGROUPED_CORNER)
            .count(),
        4
    );
}
