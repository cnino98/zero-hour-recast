use super::{Shape, map_footprint};
use generals_assets::{content, virtual_assets::Asset};

#[test]
fn map_footprints_preserve_inherited_geometry_and_original_sphere_default() {
    let file = content::scan(Asset {
        path: "map.ini".into(),
        origin: "Original map geometry inheritance fixture".into(),
        bytes: b"Object Round\nGeometry=CYLINDER\nGeometryMajorRadius=22\nGeometryMinorRadius=3\nEnd\nObjectReskin RoundSkin Round\nGeometryMajorRadius=26\nEnd\nObjectReskin BoxSkin Round\nGeometry=BOX\nEnd\nObject Default\nEnd\n".to_vec(),
    })
    .unwrap();
    let parent = &file.declarations[0];
    let round = map_footprint(&[&file.declarations[1], parent], [0.0; 2], 0.0).unwrap();
    assert!(matches!(round.shape, Shape::Cylinder));
    assert_eq!(round.major.to_bits(), 26.0_f32.to_bits());
    assert_eq!(round.minor.to_bits(), 3.0_f32.to_bits());
    let rectangle = map_footprint(&[&file.declarations[2], parent], [0.0; 2], 0.0).unwrap();
    assert!(matches!(rectangle.shape, Shape::Box));
    let fallback = map_footprint(&[&file.declarations[3]], [0.0; 2], 0.0).unwrap();
    assert!(matches!(fallback.shape, Shape::Sphere));
}

#[test]
fn map_admission_distinguishes_bridge_layers_roads_and_inherited_gameplay() {
    let file = content::scan(Asset {
        path: "map.ini".into(),
        origin: "Original placed-object admission fixture".into(),
        bytes: b"Object Defense\nKindOf=STRUCTURE CAN_ATTACK\nEnd\nObjectReskin DefenseSkin Defense\nEnd\nObject Tree\nKindOf=SHRUBBERY\nEnd\n".to_vec(),
    }).unwrap();
    let definitions = file
        .declarations
        .into_iter()
        .map(|object| (object.name.clone(), object))
        .collect();
    let mut record = generals_assets::map::MapObject {
        template: "Tree".into(),
        position: [0.0; 3],
        angle: 0.0,
        flags: 0,
        properties: std::collections::BTreeMap::new(),
    };
    assert!(super::validate_map_objects(std::slice::from_ref(&record), &definitions, &[]).is_ok());
    record.template = "DefenseSkin".into();
    assert!(
        super::validate_map_objects(std::slice::from_ref(&record), &definitions, &[])
            .unwrap_err()
            .to_string()
            .contains("gameplay object")
    );
    record.template = "OriginalRoad".into();
    record.flags = 0x2;
    assert!(super::validate_map_objects(std::slice::from_ref(&record), &definitions, &[]).is_ok());
    // Object admission defers bridge markers to source endpoint pairing and
    // original model geometry binding, tested against installed maps separately.
    for flags in [0x10, 0x20] {
        record.flags = flags;
        assert!(
            super::validate_map_objects(std::slice::from_ref(&record), &definitions, &[]).is_ok()
        );
    }
    record.flags = 0;
    record
        .properties
        .insert("scorchType".into(), generals_assets::map::MapValue::Int(2));
    assert!(super::validate_map_objects(std::slice::from_ref(&record), &definitions, &[]).is_ok());
    record.properties.insert(
        "scorchType".into(),
        generals_assets::map::MapValue::Ascii("2".into()),
    );
    assert!(
        super::validate_map_objects(&[record], &definitions, &[])
            .unwrap_err()
            .to_string()
            .contains("Missing placed Object")
    );
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/world_data/tests/installed_items.rs"
));
