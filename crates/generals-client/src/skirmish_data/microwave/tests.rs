use crate::skirmish_data::{definition, fire::weapon_update};

#[test]
fn generic_emitter_parser_keeps_custom_names_null_ordinals_and_owned_fields() {
    use generals_assets::{content, virtual_assets::Asset};
    let file = content::scan(Asset {
        path: "fire-weapon.ini".into(), origin: "generic authored FireWeaponUpdate".into(),
        bytes: b"Object AmericaTankMicrowave\nBehavior=FireWeaponUpdate First\nWeapon=CustomEmitter\nEnd\nBehavior=FireWeaponUpdate Empty\nWeapon=NONE\nEnd\nBehavior=FireWeaponUpdate Last\nWeapon=OtherEmitter\nEnd\nEnd\nWeapon CustomEmitter\nPrimaryDamage=8\nPrimaryDamageRadius=100\nDelayBetweenShots=250\nDamageType=MICROWAVE\nDeathType=BURNED\nClipSize=1\nScatterRadius=10\nScatterRadiusVsInfantry=5\nProjectileObject=Missile\nEnd\nWeapon OtherEmitter\nPrimaryDamage=9\nEnd\n".to_vec(),
    }).unwrap();
    let modules = weapon_update::load(std::slice::from_ref(&file), &file.declarations[0]).unwrap();
    assert_eq!(modules.len(), 3);
    let weapon = modules[0].weapon.as_ref().unwrap();
    assert_eq!(weapon.name, "CustomEmitter");
    assert_eq!(weapon.clip_size, 1);
    assert_eq!(weapon.scatter.to_bits(), 10.0_f32.to_bits());
    assert_eq!(weapon.infantry_scatter.to_bits(), 5.0_f32.to_bits());
    assert!(modules[1].weapon.is_none());
    assert_eq!(modules[2].weapon.as_ref().unwrap().name, "OtherEmitter");
    // The later projectile dependency/art binding reads the retained source
    // definition. Parsing this reference alone does not admit a missing Missile.
    let raw = definition(std::slice::from_ref(&file), "Weapon", "CustomEmitter").unwrap();
    assert_eq!(
        crate::skirmish_data::scalar(
            crate::skirmish_data::field(&raw.lines, 0, "ProjectileObject").unwrap()
        )
        .unwrap(),
        "Missile"
    );
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/microwave/tests/installed_tests.rs"
));
