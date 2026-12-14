use generals_assets::{content, virtual_assets::Asset};

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/projectile_data/tests/installed_items.rs"
));

#[test]
fn scaled_shell_parser_retains_native_range_adjustment_and_speed_default_units() {
    let parse = |fields: &str| {
        let file = content::scan(Asset {
            path: "weapon.ini".into(),
            origin: "native scaled shell regression".into(),
            bytes: format!("Weapon FireBaseHowitzerGun\n{fields}\nEnd\n").into_bytes(),
        })
        .unwrap();
        super::speed_scale(&file.declarations[0].lines).unwrap()
    };
    assert!(parse("MinWeaponSpeed = 75").is_none());
    let rules = parse(
        "ScaleWeaponSpeed = Yes\nMinWeaponSpeed = 75\nMinimumAttackRange = 50\nAttackRange = 275",
    )
    .unwrap();
    assert_eq!(rules.minimum_speed.to_bits(), 0x4020_0001);
    assert_eq!(rules.minimum_range.to_bits(), 47.5_f32.to_bits());
    assert_eq!(rules.maximum_range.to_bits(), 275.0_f32.to_bits());
    let defaults = parse("ScaleWeaponSpeed = Yes").unwrap();
    assert_eq!(defaults.minimum_speed.to_bits(), 999_999.0_f32.to_bits());
    assert_eq!(defaults.minimum_range.to_bits(), 0.0_f32.to_bits());
}

#[test]
fn shell_motion_parser_delegates_body_and_death_modules_to_common_object() {
    for (extra, initial, body) in [
        ("", "100", "ActiveBody"),
        (
            "Behavior=FireWeaponWhenDeadBehavior Extra\nDeathWeapon=ExtraWeapon\nEnd",
            "100",
            "ActiveBody",
        ),
        (
            "Behavior=InstantDeathBehavior Extra\nFX=ExtraFX\nEnd",
            "100",
            "ActiveBody",
        ),
        (
            "Behavior=NeutronBlastBehavior Extra\nBlastRadius=60\nEnd",
            "100",
            "ActiveBody",
        ),
        ("", "101", "ActiveBody"),
        ("", "0", "ActiveBody"),
        ("", "100", "ImmortalBody"),
    ] {
        for (tumble, orient) in [("Yes", "Yes"), ("No", "No")] {
            let file = content::scan(Asset {
            path: "projectile.ini".into(), origin: "native DetonateCallsKill retirement boundary".into(),
            bytes: format!("Object Projectile\nKindOf=PROJECTILE\nBody={body} Body\nMaxHealth=100\nInitialHealth={initial}\nEnd\nBehavior=DumbProjectileBehavior Projectile\nTumbleRandomly={tumble}\nOrientToFlightPath={orient}\nDetonateCallsKill=Yes\nEnd\nBehavior=DestroyDie Die\nEnd\n{extra}\nEnd\nWeapon Launcher\nEnd\n").into_bytes(),
        }).unwrap();
            let result = super::shell_rules(
                std::slice::from_ref(&file),
                &file.declarations[0],
                super::blocks(&file.declarations[0].lines, 0, "Behavior").unwrap()[0],
            );
            let rules = result.unwrap();
            assert!(rules.detonate_calls_kill);
            assert_eq!(rules.tumble, tumble == "Yes");
            assert_eq!(rules.orient_to_flight_path, orient == "Yes");
        }
    }
}

#[test]
fn native_shell_callbacks_consume_first_value_before_original_inline_comment_tokens() {
    let file = content::scan(Asset {
        path: "projectile.ini".into(), origin: "authored inline-comment parser case".into(),
        bytes: b"Object Shell\nBehavior=DumbProjectileBehavior Tag\nFirstHeight=30 // authored arc note\nSecondHeight=30 // authored arc note\nFirstPercentIndent=50% //arc\nSecondPercentIndent=90% //arc\nOrientToFlightPath=No //orientation\nMaxLifespan=1000 //milliseconds\nEnd\nEnd\nWeapon Gun\nEnd\n".to_vec(),
    }).unwrap();
    let rules = super::shell_rules(
        std::slice::from_ref(&file),
        &file.declarations[0],
        super::blocks(&file.declarations[0].lines, 0, "Behavior").unwrap()[0],
    )
    .unwrap();
    assert_eq!(
        rules.heights.map(f32::to_bits),
        [30.0_f32; 2].map(f32::to_bits)
    );
    assert_eq!(
        rules.indents.map(f32::to_bits),
        [0.5_f32, 0.9].map(f32::to_bits)
    );
    assert_eq!(rules.lifespan, 30);
    assert!(!rules.orient_to_flight_path && !rules.tumble);
}
