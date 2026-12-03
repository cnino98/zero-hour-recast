use super::*;

use generals_assets::content;

use generals_assets::virtual_assets::Asset;

#[test]
fn radius_is_retained_while_untranslated_world_animation_rejects() {
    for authored in ["EffectRange=12.5", "ExecuteAnimation=CrateSpin"] {
        let file = content::scan(Asset {
            path: "pilot.ini".into(),
            origin: "bounded crate source fields".into(),
            bytes: format!(
                "Object Pilot\nBehavior=VeterancyCrateCollide Tag\n{authored}\nEnd\nEnd\n"
            )
            .into_bytes(),
        })
        .unwrap();
        let result = load(std::slice::from_ref(&file), &file.declarations[0]);
        if authored.starts_with("EffectRange") {
            assert_eq!(
                result.unwrap()[0].effect_range.to_bits(),
                12.5_f32.to_bits()
            );
        } else {
            assert!(result.is_err());
        }
    }
}

#[test]
fn inherited_fx_parser_stores_null_for_unresolved_names() {
    let file = content::scan(Asset {
        path: "crate-fx.ini".into(), origin: "native INI parseFXList pointer resolution".into(),
        bytes: b"FXList Pickup\nEnd\nObject Crate\nBehavior=VeterancyCrateCollide Missing\nExecuteFX=Absent\nEnd\nBehavior=VeterancyCrateCollide Known\nExecuteFX=Pickup\nEnd\nEnd\n".to_vec(),
    }).unwrap();
    let rules = load(std::slice::from_ref(&file), &file.declarations[1]).unwrap();
    assert!(rules[0].execute_fx.is_empty());
    assert_eq!(rules[1].execute_fx, "Pickup");
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/veterancy_crate/tests/installed_tests.rs"
));
