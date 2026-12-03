use super::*;
use generals_assets::content;
use generals_assets::virtual_assets::Asset;

#[test]
fn nullable_default_and_authored_once_die_instances_preserve_filter_order() {
    let file = content::scan(Asset { path: "eject.ini".into(), origin: "native EjectPilotDie callbacks".into(), bytes: b"Object Parent\nBehavior=EjectPilotDie Empty\nEnd\nBehavior=EjectPilotDie Filtered\nVeterancyLevels=NONE +HEROIC\nExemptStatus=HIJACKED\nInvulnerableTime=2000\nEnd\nEnd\n".to_vec() }).unwrap();
    let rules = load(std::slice::from_ref(&file), &file.declarations[0]).unwrap();
    assert_eq!(rules.len(), 2);
    assert_eq!(rules[0].conditions.veterancy_mask, 15);
    assert!(rules[0].ground.is_none() && rules[0].airborne.is_none());
    assert_eq!(rules[1].conditions.veterancy_mask, 8);
    assert_eq!(rules[1].conditions.exempt_status, 1 << 10);
    assert!(rules[1].sounds.iter().all(String::is_empty));
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/eject_pilot/tests/installed_tests.rs"
));
