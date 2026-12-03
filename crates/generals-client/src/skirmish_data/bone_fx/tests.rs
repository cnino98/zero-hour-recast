use super::*;
use generals_assets::content;
use generals_assets::virtual_assets::Asset;

fn read(body: &str) -> ContentFile {
    content::scan(Asset { path: "bonefx.ini".into(), origin: "native fixed-Once BoneFX contract".into(), bytes: format!("Object Stream\nBehavior=BoneFXUpdate Update\n{body}\nEnd\nBehavior=BoneFXDamage Damage\nEnd\nEnd\nParticleSystem First\nEnd\nParticleSystem Sixth\nEnd\nFXList Rubble\nEnd\n").into_bytes() }).unwrap()
}

#[test]
fn fixed_slots_keep_numeric_identity_null_token_and_duration_real_truncation() {
    let file = read(
        "PristineParticleSystem6=bone:NULL OnlyOnce:Yes 0 0 PSys:Sixth\nPristineParticleSystem1=bone:NULL OnlyOnce:Yes 0 0 PSys:First\nRubbleFXList1=bone:Smoke01 OnlyOnce:Yes 99 99 FXList:Rubble\nDamageFXTypes=ALL -WATER",
    );
    let rules = load(std::slice::from_ref(&file), &file.declarations[0]).unwrap();
    assert_eq!(
        rules[0].slots[0][0].particle.as_ref().unwrap().name,
        "First"
    );
    assert_eq!(
        rules[0].slots[0][5].particle.as_ref().unwrap().name,
        "Sixth"
    );
    assert_eq!(rules[0].slots[0][0].particle.as_ref().unwrap().bone, "NULL");
    assert_eq!(rules[0].slots[3][0].fx.as_ref().unwrap().delay, 2);
    assert_eq!(
        rules[0].damage_fx & (1 << generals_sim::skirmish::DamageType::Water as u32),
        0
    );
    for body in [
        "PristineParticleSystem1=bone:NULL OnlyOnce:No 0 0 PSys:First",
        "PristineParticleSystem1=bone:NULL OnlyOnce:Yes 0 1 PSys:First",
        "PristineOCL1=bone:NULL OnlyOnce:Yes 0 0 OCL:Actual",
        "PristineParticleSystem9=bone:NULL OnlyOnce:Yes 0 0 PSys:First",
    ] {
        let file = read(body);
        assert!(
            load(std::slice::from_ref(&file), &file.declarations[0]).is_err(),
            "{body}"
        );
    }
    let mut file = read("PristineParticleSystem1=bone:NULL OnlyOnce:Yes 0 0 PSys:First");
    let mut missing = file.declarations.remove(0);
    let start = missing
        .lines
        .iter()
        .position(|line| {
            line.tokens
                .get(1)
                .is_some_and(|family| family == "BoneFXDamage")
        })
        .unwrap();
    missing.lines.drain(start..start + 2);
    assert!(load(&[file], &missing).is_err());
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/bone_fx/tests/installed_tests.rs"
));
