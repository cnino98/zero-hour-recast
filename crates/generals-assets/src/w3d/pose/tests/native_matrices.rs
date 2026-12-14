use super::{Clip, Hierarchy, Pivot, chunk};

#[test]
fn serialized_pivot_channels_reach_native_chained_matrix_bits() {
    let rows = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/reference/fixtures/w3d-pivot-matrices.tsv"
    ))
    .lines()
    .filter(|line| !line.starts_with('#'))
    .map(|line| {
        line.split_whitespace()
            .map(|word| word.parse::<u32>().unwrap())
            .collect::<Vec<_>>()
    })
    .collect::<Vec<_>>();
    let mut pivots = vec![Pivot {
        name: "ROOT".into(),
        parent: None,
        translation: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
    }];
    let mut header = [0; 44];
    header[..4].copy_from_slice(&0x0004_0001_u32.to_le_bytes());
    header[4..8].copy_from_slice(b"POSE");
    header[20..23].copy_from_slice(b"RIG");
    header[36..40].copy_from_slice(&1_u32.to_le_bytes());
    header[40..44].copy_from_slice(&30_u32.to_le_bytes());
    let mut body = chunk(0x201, &header);
    for (parent, row) in rows.iter().enumerate() {
        assert_eq!(row.len(), 26);
        let id = u16::try_from(parent + 1).unwrap();
        pivots.push(Pivot {
            name: format!("BONE{id}"),
            parent: Some(parent),
            translation: std::array::from_fn(|i| f32::from_bits(row[i])),
            rotation: std::array::from_fn(|i| f32::from_bits(row[3 + i])),
        });
        for (channel, values) in [
            (0, &row[7..8]),
            (1, &row[8..9]),
            (2, &row[9..10]),
            (6, &row[10..14]),
        ] {
            let mut data = [0, 0, u16::try_from(values.len()).unwrap(), channel, id, 0]
                .into_iter()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>();
            data.extend(values.iter().flat_map(|value| value.to_le_bytes()));
            body.extend(chunk(0x202, &data));
        }
    }
    let clip = Clip::parse(&chunk(0x200, &body)).unwrap();
    let hierarchy = Hierarchy::new("RIG".into(), pivots);
    let (transforms, _) = hierarchy.pose(Some(&clip), 0.0, &[]).unwrap();
    assert_eq!(transforms.len(), rows.len() + 1);
    for (index, (matrix, row)) in transforms[1..].iter().zip(&rows).enumerate() {
        let columns = matrix.axes.iter().flatten().chain(&matrix.position);
        let actual = columns.map(|value| value.to_bits()).collect::<Vec<_>>();
        assert_eq!(actual, row[14..], "pivot {}", index + 1);
    }
}
