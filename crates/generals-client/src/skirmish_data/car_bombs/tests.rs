use super::*;
use generals_assets::{content, virtual_assets::Asset};

fn object(modules: &str) -> ContentFile {
    content::scan(Asset {
        path: "terrorist.ini".into(),
        origin: "car-bomb parser fixture".into(),
        bytes: format!("Object GLAInfantryTerrorist\n{modules}\nEnd\n").into_bytes(),
    })
    .expect("source object")
}

#[test]
fn converter_keeps_required_kind_flags_and_rejects_untranslated_collision_order() {
    let convert = "Behavior=ConvertToCarBombCrateCollide Convert\nRequiredKindOf=VEHICLE SELECTABLE\nForbiddenKindOf=BOAT\nEnd";
    let valid = object(&format!(
        "Behavior=PhysicsBehavior Physics\nEnd\n{convert}\nBehavior=SquishCollide Squish\nEnd"
    ));
    let rules = converter(&valid.declarations[0]).unwrap().unwrap();
    assert_eq!(rules.required, ["VEHICLE", "SELECTABLE"]);
    assert_eq!(rules.forbidden, ["BOAT"]);
    let invalid = object(&format!("Behavior=SquishCollide Squish\nEnd\n{convert}"));
    assert!(converter(&invalid.declarations[0]).is_err());
}

#[test]
fn unsupported_crate_conditions_are_not_silently_discarded() {
    let file = object(
        "Behavior=ConvertToCarBombCrateCollide Convert\nRequiredKindOf=VEHICLE\nHumanOnly=Yes\nEnd",
    );
    assert!(converter(&file.declarations[0]).is_err());
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/car_bombs/tests/installed_tests.rs"
));
