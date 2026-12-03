use super::*;
use generals_assets::{content, virtual_assets::Asset};

#[test]
fn unit_rewards_resolve_real_dependencies_and_native_null_fx() {
    let file = content::scan(Asset {
        path: "unit-crates.ini".into(),
        origin: "bounded custom UnitCrateCollide contract".into(),
        bytes: b"MiscAudio\nCrateFreeUnit=RewardSound\nEnd\nFXList Pickup\nEnd\nObject Tank\nEnd\nObject Crate\nBehavior=UnitCrateCollide Reward\nUnitCount=2\nUnitName=Tank\nRequiredKindOf=VEHICLE\nForbiddenKindOf=PROJECTILE\nExecuteFX=Absent\nEnd\nBehavior=UnitCrateCollide Empty\nExecuteFX=Pickup\nEnd\nEnd\n".to_vec(),
    }).unwrap();
    let files = [file];
    let object = definition(&files, "Object", "Crate").unwrap();
    assert_eq!(dependencies(&files, &["Crate"]).unwrap(), ["Tank"]);
    let rules = load(&files, object).unwrap();
    assert_eq!(rules.len(), 2);
    assert_eq!(rules[0].unit, "Tank");
    assert_eq!(rules[0].count, 2);
    assert_eq!(rules[0].restrictions.required, ["VEHICLE"]);
    assert_eq!(rules[0].restrictions.forbidden, ["PROJECTILE"]);
    assert_eq!(rules[0].sound, "RewardSound");
    assert!(rules[0].effect.is_empty());
    assert_eq!(rules[1].effect, "Pickup");
    assert!(rules[1].unit.is_empty());
    assert_eq!(rules[1].count, 0);
}

#[test]
fn unsupported_custom_reward_fields_reject_before_map_admission() {
    let file = content::scan(Asset {
        path: "unit-crate-animation.ini".into(),
        origin: "custom crate unsupported world animation".into(),
        bytes: b"Object Crate\nBehavior=UnitCrateCollide Reward\nExecuteAnimation=CrateSpin\nEnd\nEnd\n".to_vec(),
    }).unwrap();
    assert!(load(std::slice::from_ref(&file), &file.declarations[0]).is_err());
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/unit_crate/tests/installed_tests.rs"
));
