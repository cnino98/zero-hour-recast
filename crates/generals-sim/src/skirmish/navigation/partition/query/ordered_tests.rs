//! Original whole-map ordered producer, independent of the bounded traversal.
use super::{Identity, Partition};
use num_traits::ToPrimitive;

fn whole_map(partition: &Partition, position: [f32; 2], maximum: f64) -> Vec<(f64, usize)> {
    let inverse = 1.0 / partition.cell_size;
    let center = position.map(|value| crate::native_real::floor(value * inverse).to_f32().unwrap());
    let mut cells = Vec::new();
    for (index, members) in partition.cells.iter().enumerate() {
        if members.is_empty() {
            continue;
        }
        let width = usize::from(partition.dimensions[0]);
        let x = f32::from(u16::try_from(index % width).unwrap());
        let y = f32::from(u16::try_from(index / width).unwrap());
        let offset = [x - center[0], y - center[1]];
        if offset
            .iter()
            .any(|value| f64::from(value.abs()) > maximum + 1.0)
        {
            continue;
        }
        let radius = partition.cell_radius(offset);
        if radius <= maximum {
            cells.push((radius, index));
        }
    }
    cells.sort_by(|left, right| left.0.total_cmp(&right.0).then(left.1.cmp(&right.1)));
    cells
}

fn actors(partition: &Partition, cells: &[(f64, usize)]) -> Vec<usize> {
    let mut result = Vec::new();
    for &(_, cell) in cells {
        for &identity in &partition.cells[cell] {
            if let Identity::Actor(id) = identity
                && !result.contains(&id)
            {
                result.push(id);
            }
        }
    }
    result
}

fn fixture(size: f32) -> Partition {
    let mut partition = Partition::new(size, [size * 7.5, size * 5.5]);
    for (id, cells) in [
        vec![[0, 0], [1, 0]],
        vec![[7, 0]],
        vec![[0, 5]],
        vec![[7, 5]],
        vec![[3, 2], [4, 2]],
        vec![[3, 2], [3, 2], [4, 2]],
    ]
    .into_iter()
    .enumerate()
    {
        partition.observe(id, [0.0; 3], 0.0);
        partition.replace_cells(id, cells);
    }
    // Map/static COIs share cells with actors but never enter an actor query.
    partition.observe_map(0, [0.0; 3], 0.0);
    partition.replace_map_cells(0, vec![[0, 0], [3, 2]]);
    partition.replace_cells(1, vec![]);
    partition.replace_cells(1, vec![[7, 0], [3, 2]]);
    partition
}

#[test]
fn bounded_ordered_cells_and_cois_match_old_whole_map_for_special_radii_and_centers() {
    for size in [1.0, 2.5, 40.0, 53.25] {
        let partition = fixture(size);
        for position in [
            [-size * 12.0, size * 2.5],
            [-size * 0.5; 2],
            [0.0; 2],
            [size * 0.5; 2],
            [size * 7.0, size * 5.0],
            [size * 8.0, size * 6.0],
            [size * 20.0, size * 15.0],
            [-size * 33_554_432.0, 0.0],
            [f32::NAN, f32::INFINITY],
        ] {
            for maximum in [
                f64::NEG_INFINITY,
                -3.0,
                -1.0,
                -0.0,
                0.0,
                0.5,
                1.0,
                2.0,
                4.0,
                20.0,
                33_554_432.0,
                f64::INFINITY,
                f64::NAN,
            ] {
                let expected = whole_map(&partition, position, maximum);
                assert_eq!(
                    partition.ordered_cells(position, maximum),
                    expected,
                    "size={size} center={position:?} radius={maximum}"
                );
                assert_eq!(
                    partition.ordered_objects(position, maximum),
                    actors(&partition, &expected),
                    "COI order size={size} center={position:?} radius={maximum}"
                );
            }
        }
    }
}

#[test]
fn finite_outward_and_fastest_queries_preserve_whole_map_ties_and_first_coi_identity() {
    let partition = fixture(40.0);
    for position in [[-20.0; 2], [0.0; 2], [140.0, 100.0], [320.0, 240.0]] {
        for range in [0.0, 10.0, 40.0, 120.0, 800.0, f32::NAN, f32::INFINITY] {
            let maximum = f64::from(crate::native_real::ceil(
                range * (1.0 / partition.cell_size),
            ));
            let expected = actors(&partition, &whole_map(&partition, position, maximum));
            assert_eq!(partition.outward_range(position, range), expected);
            let mut reversed = expected;
            reversed.reverse();
            assert_eq!(partition.fastest_range_objects(position, range), reversed);
        }
    }
}

#[test]
fn fractional_radius_keeps_axis_filter_when_native_corner_distance_is_capped() {
    let size = 10_000_000.0;
    let mut partition = Partition::new(size, [size * 7.5, size * 5.5]);
    partition.observe(0, [0.0; 3], 0.0);
    partition.replace_cells(0, vec![[1, 2]]);
    let position = [size * 4.0, size * 2.0];
    // The original 1e12 minimum-distance initializer caps this huge cell's
    // radius at one. The independent axis precheck still excludes offset three
    // from a fractional maximum of 1.5, before that capped radius is inspected.
    assert_eq!(
        partition.cell_radius([-3.0, 0.0]).to_bits(),
        1.0_f64.to_bits()
    );
    let expected = whole_map(&partition, position, 1.5);
    assert!(expected.is_empty());
    assert_eq!(partition.ordered_cells(position, 1.5), expected);
    assert!(partition.ordered_objects(position, 1.5).is_empty());
}
