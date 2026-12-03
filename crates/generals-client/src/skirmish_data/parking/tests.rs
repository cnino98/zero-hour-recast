use super::*;
use generals_assets::{content, virtual_assets::Asset};

#[test]
fn original_door_limit_and_module_boolean_defaults_are_explicit() {
    let file = content::scan(Asset {
        path: "airfield.ini".into(),
        origin: "ParkingPlaceBehavior module bounds".into(),
        bytes: b"Object Airfield\nBehavior=ParkingPlaceBehavior Parking\nNumRows=2\nNumCols=2\nHasRunways=Yes\nEnd\nEnd\n".to_vec(),
    }).unwrap();
    let object = &file.declarations[0];
    let modules = blocks(&object.lines, 0, "Behavior").unwrap();
    let module = modules[0];
    assert_eq!(dimensions(module).unwrap(), (2, 2));
    assert!(boolean(module, "HasRunways", false).unwrap());
    assert!(!boolean(module, "ParkInHangars", false).unwrap());
    assert_eq!(
        real(module, "LandingDeckHeightOffset").unwrap().to_bits(),
        0.0_f32.to_bits()
    );
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/parking/tests/installed_tests.rs"
));
