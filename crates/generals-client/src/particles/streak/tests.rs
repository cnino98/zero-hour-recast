use super::*;

fn merge_fixture(parallel: bool) -> ([Vec<Intersection>; 2], Vec<Segment>, [Vec3; 4]) {
    let points = [
        Vec3::Z,
        Vec3::new(0.0, 1.0, 1.0),
        Vec3::new(0.0, 2.0, 2.0),
        -Vec3::Z,
    ];
    let edges = std::array::from_fn(|edge| {
        points
            .iter()
            .enumerate()
            .map(|(index, &point)| Intersection {
                count: 1,
                next: index + 1,
                direction: if edge == 0 && index == 1 {
                    Vec3::new(0.05, 1.0, 1.0).normalize()
                } else {
                    -Vec3::Z
                },
                point,
                v: 0.0,
                fold: index == 0 || index == 3,
                parallel: index == 1 && parallel,
            })
            .collect()
    });
    let segments = (0..=points.len())
        .map(|index| Segment {
            start: Vec3::Z,
            edge: [
                if index == 2 {
                    Vec3::new(-1.0, 0.1, 0.0).normalize()
                } else {
                    Vec3::X
                },
                Vec3::X,
            ],
        })
        .collect();
    (edges, segments, points)
}

#[test]
fn parallel_merge_projects_current_direction_and_retains_strip_topology() {
    let (mut edges, segments, points) = merge_fixture(true);
    merge(&mut edges, &segments, 2.0);
    assert_eq!(edges[0].len(), 3);
    assert_eq!(edges[1].len(), 4);
    let merged = &edges[0][1];
    assert!(merged.parallel);
    assert_eq!(merged.count, 2);
    assert_eq!(merged.next, 3);
    // Both surrounding planes have normal +X. The closest direction to the
    // incoming (0.05, 1, 1) ray on their YZ plane is (0, 1, 1)/sqrt(2).
    // Eight binary32 rounding units cover this normalization's arithmetic.
    let expected = Vec3::new(
        0.0,
        std::f32::consts::FRAC_1_SQRT_2,
        std::f32::consts::FRAC_1_SQRT_2,
    );
    assert!((merged.direction - expected).abs().max_element() <= 8.0 * f32::EPSILON);
    assert_eq!(merged.direction.x.to_bits(), 0.0_f32.to_bits());
    let strip = triangulate(&points, &edges);
    assert_eq!(strip.vertices.len(), 7);
    assert!(strip.vertices.iter().all(|vertex| vertex.is_finite()));
    assert_eq!(strip.indices, [0, 1, 2, 1, 3, 2, 2, 3, 4, 2, 4, 5, 4, 6, 5]);
    assert_eq!(
        strip.uv,
        [
            [0.0, 0.0],
            [1.0, 0.0],
            [0.0, 0.0],
            [1.0, 0.0],
            [1.0, 0.0],
            [0.0, 0.0],
            [1.0, 0.0],
        ]
    );
}

#[test]
fn nonparallel_current_keeps_skipped_plane_intersection() {
    let (mut edges, segments, _) = merge_fixture(false);
    merge(&mut edges, &segments, 2.0);
    assert_eq!(edges[0].len(), 3);
    assert_eq!(edges[1].len(), 4);
    assert_eq!(edges[0][1].count, 2);
    // (-1, 0.1, 0) cross +X points along -Z; it is not the projected ray.
    let direction = edges[0][1].direction;
    assert_eq!(direction.truncate(), Vec2::ZERO);
    // Squaring, square root, reciprocal and multiplication round separately.
    // Two binary32 rounding units bound their normalized axial result.
    assert!((direction.z + 1.0).abs() <= 2.0 * f32::EPSILON);
}

#[test]
fn merge_abort_distance_keeps_both_existing_intersections() {
    let (mut edges, segments, _) = merge_fixture(false);
    let original = edges[0][1].direction;
    // The skipped-plane ray lies on Z, one unit from the current point.
    // Radius 0.5 gives the native 1.5-radius merge limit of 0.75 units.
    merge(&mut edges, &segments, 0.5);
    assert_eq!(edges[0].len(), 4);
    assert_eq!(edges[0][1].count, 1);
    assert_eq!(edges[0][1].direction, original);
}

#[test]
fn malformed_particle_arrays_and_stream_counts_remain_rejected() {
    let mut points = [Vec3::Z, Vec3::X];
    assert!(matches!(
        geometry(&mut points, &[1.0], &[0, 0]),
        Err("invalid streak arrays")
    ));
    assert!(matches!(
        geometry(&mut points[..1], &[1.0], &[0]),
        Err("invalid streak arrays")
    ));
    assert!(matches!(
        segmented_geometry(&mut points[..1], 1.0, 1.0),
        Err("invalid original projectile stream point count")
    ));
}
