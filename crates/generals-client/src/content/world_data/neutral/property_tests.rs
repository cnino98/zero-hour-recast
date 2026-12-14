use super::*;

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/world_data/neutral/property_tests/installed_items.rs"
));

#[test]
fn malformed_properties_and_untranslated_max_health_remain_rejected() {
    let mut record = MapObject {
        template: "Mapped".into(),
        position: [0.0; 3],
        angle: 0.0,
        flags: 0,
        properties: std::collections::BTreeMap::new(),
    };
    for (key, value) in [
        ("objectRecruitableAI", MapValue::Int(0)),
        ("objectInitialHealth", MapValue::Real(50.0)),
        ("objectAggressiveness", MapValue::Int(3)),
        ("objectMaxHPs", MapValue::Int(0)),
        ("objectVeterancy", MapValue::Int(1)),
        ("objectStoppingDistance", MapValue::Real(0.5)),
        ("objectVisualRange", MapValue::Int(-1)),
        ("objectShroudClearingDistance", MapValue::Int(250)),
        (
            "objectGrantUpgrade0",
            MapValue::Ascii("Upgrade_AmericaRadar".into()),
        ),
    ] {
        record.properties.insert(key.into(), value);
        assert!(validate(&record).unwrap_err().to_string().contains(key));
        record.properties.remove(key);
    }
}

#[test]
fn native_noop_instance_values_and_unreachable_upgrade_entries_remain_admitted() {
    let mut record = MapObject {
        template: "Mapped".into(),
        position: [0.0; 3],
        angle: 0.0,
        flags: 0,
        properties: std::collections::BTreeMap::from([
            ("objectVeterancy".into(), MapValue::Int(0)),
            ("objectStoppingDistance".into(), MapValue::Real(0.49)),
            ("objectGrantUpgrade0".into(), MapValue::Ascii(String::new())),
            (
                "objectGrantUpgrade1".into(),
                MapValue::Ascii("Upgrade_AmericaRadar".into()),
            ),
        ]),
    };
    validate(&record).unwrap();
    record.properties.remove("objectGrantUpgrade0");
    validate(&record).unwrap();
}

#[test]
fn native_environment_selectors_accept_unknown_noops_and_reject_wrong_property_type() {
    let mut record = MapObject {
        template: "GenericTree".into(),
        position: [100.0, 200.0, 0.0],
        angle: 0.0,
        flags: 0,
        properties: std::collections::BTreeMap::new(),
    };
    record
        .properties
        .insert("objectTime".into(), MapValue::Int(2));
    record
        .properties
        .insert("objectWeather".into(), MapValue::Int(1));
    assert!(validate(&record).is_ok());
    record
        .properties
        .insert("objectTime".into(), MapValue::Int(99));
    assert!(validate(&record).is_ok());
    record
        .properties
        .insert("objectWeather".into(), MapValue::Bool(true));
    assert!(validate(&record).is_err());
}
