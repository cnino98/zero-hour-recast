use super::{Error, Model};

#[test]
fn animation_integer_reader_preserves_endian_order_and_rejects_bad_offsets() {
    assert_eq!(super::read_u16(&[0, 0x34, 0x12], 1).unwrap(), 0x1234);
    assert!(matches!(super::read_u16(&[0], 0), Err(Error::Truncated)));
    assert!(matches!(super::read_u16(&[0; 2], 1), Err(Error::Truncated)));
    assert!(matches!(
        super::read_u16(&[], usize::MAX),
        Err(Error::Truncated)
    ));
}

fn chunk(id: u32, body: &[u8], container: bool) -> Vec<u8> {
    let mut data = id.to_le_bytes().to_vec();
    let size = u32::try_from(body.len()).expect("fixture fits u32");
    data.extend_from_slice(&(size | if container { 0x8000_0000 } else { 0 }).to_le_bytes());
    data.extend_from_slice(body);
    data
}

fn triangle_model(indices: [u32; 3], triangle_bytes: usize) -> Vec<u8> {
    let mut header = vec![0; 116];
    header[40..44].copy_from_slice(&1_u32.to_le_bytes());
    header[44..48].copy_from_slice(&3_u32.to_le_bytes());
    let mut body = chunk(0x1f, &header, false);
    body.extend(chunk(2, &[0; 36], false));
    let mut triangle = [0; 32];
    for (offset, index) in indices.into_iter().enumerate() {
        triangle[offset * 4..offset * 4 + 4].copy_from_slice(&index.to_le_bytes());
    }
    body.extend(chunk(0x20, &triangle[..triangle_bytes], false));
    chunk(0, &body, true)
}

#[test]
fn mesh_header_retains_signed_sort_level_and_original_whole_mesh_bounds() {
    let mut bytes = triangle_model([0, 1, 2], 32);
    let header = 16;
    bytes[header + 56..header + 60].copy_from_slice(&(-2_i32).to_le_bytes());
    for (offset, point) in [
        (76, [-4.0_f32, -3.0, -2.0]),
        (88, [6.0, 7.0, 8.0]),
        (100, [1.0, 2.0, 3.0]),
    ] {
        for (axis, value) in point.into_iter().enumerate() {
            let start = header + offset + axis * 4;
            bytes[start..start + 4].copy_from_slice(&value.to_le_bytes());
        }
    }
    bytes[header + 112..header + 116].copy_from_slice(&9.0_f32.to_le_bytes());
    let model = Model::parse(&bytes).unwrap();
    let sphere = model.scene_sphere.as_ref().unwrap();
    assert_eq!(
        sphere.center.map(f32::to_bits),
        [1.0_f32, 2.0, 3.0].map(f32::to_bits)
    );
    assert_eq!(sphere.radius.to_bits(), 9.0_f32.to_bits());
    let mesh = &model.meshes[0];
    assert_eq!(mesh.sort_level, -2);
    assert_eq!(
        mesh.bounds.min.map(f32::to_bits),
        [-4.0_f32, -3.0, -2.0].map(f32::to_bits)
    );
    assert_eq!(
        mesh.bounds.max.map(f32::to_bits),
        [6.0_f32, 7.0, 8.0].map(f32::to_bits)
    );
    assert_eq!(
        mesh.sphere_center.map(f32::to_bits),
        [1.0_f32, 2.0, 3.0].map(f32::to_bits)
    );
    bytes[header + 100..header + 104].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(matches!(Model::parse(&bytes), Err(Error::NonFinite)));
}

#[test]
fn declared_chunk_size_cannot_escape_input() {
    let bytes = [0, 0, 0, 0, 255, 255, 255, 255];
    assert!(matches!(Model::parse(&bytes), Err(Error::Truncated)));
}

#[test]
fn nonfinite_positions_normals_and_bounds_remain_rejected() {
    let original = triangle_model([0, 1, 2], 32);
    let mut positions = original[8..].to_vec();
    let first_position = super::CHUNK_HEADER_BYTES + 116 + super::CHUNK_HEADER_BYTES;
    positions[first_position..first_position + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(
        Model::parse(&chunk(0, &positions, true)),
        Err(Error::NonFinite)
    ));
    let mut normals = [0; 36];
    normals[..4].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut body = original[8..].to_vec();
    body.extend(chunk(3, &normals, false));
    assert!(matches!(
        Model::parse(&chunk(0, &body, true)),
        Err(Error::NonFinite)
    ));
    let mut model = Model::parse(&original).unwrap();
    model.meshes[0].positions[0][0] = f32::NAN;
    assert!(matches!(
        super::bounds(&model.meshes),
        Err(Error::NonFinite)
    ));
}

#[test]
fn truncated_triangle_record_is_rejected() {
    let bytes = triangle_model([0, 1, 2], 31);
    assert!(matches!(Model::parse(&bytes), Err(Error::InvalidChunk(_))));
}

#[test]
fn triangle_cannot_reference_vertex_outside_mesh() {
    let bytes = triangle_model([0, 1, 3], 32);
    assert!(matches!(
        Model::parse(&bytes),
        Err(Error::IndexOutOfBounds {
            index: 3,
            vertices: 3
        })
    ));
}

fn skin_model(bones: &[u16]) -> Vec<u8> {
    let mut mesh = triangle_model([0, 1, 2], 32)[8..].to_vec();
    mesh[12..16].copy_from_slice(&super::GEOMETRY_TYPE_SKIN.to_le_bytes());
    mesh[16..20].copy_from_slice(b"Skin");
    mesh[32..36].copy_from_slice(b"Test");
    mesh[144..148].copy_from_slice(&1.0_f32.to_le_bytes());
    let mut influences = Vec::new();
    for bone in bones {
        influences.extend(bone.to_le_bytes());
        influences.extend([0; 6]);
    }
    mesh.extend(chunk(0x0e, &influences, false));
    let normals: Vec<_> = [1.0_f32, 0.0, 0.0]
        .repeat(3)
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .collect();
    mesh.extend(chunk(3, &normals, false));
    let mut header = [0; 40];
    header[4..8].copy_from_slice(&1_u32.to_le_bytes());
    header[24..31].copy_from_slice(b"Fixture");
    let mut lod = chunk(0x701, &header, false);
    let mut array = chunk(0x703, &1_u32.to_le_bytes(), false);
    let mut binding = [0; 36];
    binding[4..13].copy_from_slice(b"Test.Skin");
    array.extend(chunk(0x704, &binding, false));
    lod.extend(chunk(0x702, &array, true));
    let mut data = chunk(0, &mesh, true);
    data.extend(chunk(0x700, &lod, true));
    data
}

fn skeleton(name: &str) -> Vec<u8> {
    let mut header = [0; 36];
    header[4..4 + name.len()].copy_from_slice(name.as_bytes());
    header[20..24].copy_from_slice(&2_u32.to_le_bytes());
    let mut pivots = [0; 120];
    pivots[..4].copy_from_slice(b"ROOT");
    pivots[60..69].copy_from_slice(b"MuzzleFX1");
    pivots[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
    pivots[20..24].copy_from_slice(&100.0_f32.to_le_bytes());
    pivots[56..60].copy_from_slice(&1.0_f32.to_le_bytes());
    for (offset, value) in [(80, 10.0_f32), (84, 20.0), (88, 30.0)] {
        pivots[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    let half_turn = std::f32::consts::FRAC_1_SQRT_2.to_le_bytes();
    pivots[112..116].copy_from_slice(&half_turn);
    pivots[116..120].copy_from_slice(&half_turn);
    let mut body = chunk(0x101, &header, false);
    body.extend(chunk(0x102, &pivots, false));
    chunk(0x100, &body, true)
}

#[test]
fn external_skin_uses_vertex_bones_and_rotates_normals_without_translation() {
    let bytes = skin_model(&[0, 1, 1]);
    assert_eq!(
        Model::hierarchy_name(&bytes).unwrap().as_deref(),
        Some("Fixture")
    );
    let hierarchy = skeleton("Fixture");
    let model = Model::parse_with_hierarchy(&bytes, Some(&hierarchy)).unwrap();
    let mesh = &model.meshes[0];
    assert_eq!(mesh.bone_name.as_deref(), Some("ROOT"));
    assert_eq!(model.bone_names, ["ROOT", "MuzzleFX1"]);
    for (actual, expected) in
        mesh.positions
            .iter()
            .zip([[0.0; 3], [10.0, 21.0, 30.0], [10.0, 20.0, 30.0]])
    {
        for (actual, expected) in actual.iter().zip(expected) {
            assert!((actual - expected).abs() < 0.00001);
        }
    }
    let normal = mesh.normals.as_ref().unwrap()[1];
    assert!(normal[0].abs() < 0.00001);
    assert!((normal[1] - 1.0).abs() < 0.00001);
    assert!(normal[2].abs() < 0.00001);
}

#[test]
fn hierarchy_preserves_native_nonunit_and_zero_pivot_rotations() {
    for (rotation, expected) in [
        ([0.0_f32, 0.0, 0.5, 0.5], [10.5_f32, 20.5, 30.0]),
        ([0.0_f32; 4], [11.0_f32, 20.0, 30.0]),
    ] {
        let hierarchy = skeleton("Fixture");
        let body = super::top_level_chunk(&hierarchy, 0x100).unwrap().unwrap();
        let mut edited = Vec::new();
        for entry in super::Chunks::new(body) {
            let entry = entry.unwrap();
            let mut data = entry.body.to_vec();
            if entry.id == 0x102 {
                // Second packed W3dPivotStruct, quaternion at byte 44.
                for (index, value) in rotation.into_iter().enumerate() {
                    let offset = 60 + 44 + index * 4;
                    data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
                }
            }
            edited.extend(chunk(entry.id, &data, false));
        }
        let hierarchy = chunk(0x100, &edited, true);
        let model = Model::parse_with_hierarchy(&skin_model(&[0, 1, 1]), Some(&hierarchy)).unwrap();
        assert_eq!(
            model.meshes[0].positions[1].map(f32::to_bits),
            expected.map(f32::to_bits)
        );
    }
}

#[test]
fn skin_rejects_missing_mismatched_and_invalid_hierarchy_references() {
    let bytes = skin_model(&[0, 1, 1]);
    assert!(matches!(Model::parse(&bytes), Err(Error::InvalidChunk(_))));
    assert!(matches!(
        Model::parse_with_hierarchy(&bytes, Some(&skeleton("Wrong"))),
        Err(Error::InvalidChunk(_))
    ));
    for bones in [&[0, 1, 2][..], &[0, 1][..]] {
        assert!(matches!(
            Model::parse_with_hierarchy(&skin_model(bones), Some(&skeleton("Fixture"))),
            Err(Error::InvalidChunk(_))
        ));
    }
}
#[test]
fn hierarchy_alone_does_not_make_a_mesh_an_hlod() {
    let mut bytes = triangle_model([0, 1, 2], 32);
    bytes.extend(skeleton("Fixture"));
    let model = Model::parse(&bytes).unwrap();
    assert!(model.hierarchy.is_some());
    assert!(!model.hlod);
    assert!(!Model::null().hlod);
}

#[test]
fn meshless_hlod_retains_hierarchy_and_boundbox_without_invented_vertices() {
    let mut bytes = skeleton("Fixture");
    let mut bounds = [0; 68];
    bounds[8..23].copy_from_slice(b"Fixture.PICKBOX");
    for (axis, extent) in [2.0_f32, 3.0, 4.0].into_iter().enumerate() {
        bounds[56 + axis * 4..60 + axis * 4].copy_from_slice(&extent.to_le_bytes());
    }
    bytes.extend(chunk(0x740, &bounds, false));
    let mut header = [0; 40];
    header[4..8].copy_from_slice(&1_u32.to_le_bytes());
    header[24..31].copy_from_slice(b"Fixture");
    let mut lod = chunk(0x701, &header, false);
    let mut array = chunk(0x703, &1_u32.to_le_bytes(), false);
    let mut binding = [0; 36];
    binding[4..19].copy_from_slice(b"Fixture.PICKBOX");
    array.extend(chunk(0x704, &binding, false));
    lod.extend(chunk(0x702, &array, true));
    bytes.extend(chunk(0x700, &lod, true));
    let model = Model::parse(&bytes).unwrap();
    assert!(model.meshes.is_empty());
    assert!(model.hlod);
    assert_eq!(model.bone_names, ["ROOT", "MuzzleFX1"]);
    assert!(model.bone_position("MuzzleFX1").is_some());
    // HTreeClass::Base_Update assigns the object matrix to pivot zero;
    // its authored translation is not an additional root-bone offset.
    assert_eq!(
        model.bounds.min.map(f32::to_bits),
        [-2.0_f32, -3.0, -4.0].map(f32::to_bits)
    );
    assert_eq!(
        model.bounds.max.map(f32::to_bits),
        [2.0_f32, 3.0, 4.0].map(f32::to_bits)
    );
    assert!(Model::parse(&[]).is_err());
    assert!(Model::parse(&chunk(0xdead, &[0; 8], false)).is_err());
    // A bare HTree is not a render prototype (assetmgr.cpp664).
    assert!(Model::parse(&skeleton("Fixture")).is_err());
}
