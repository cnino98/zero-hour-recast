use super::*;

#[test]
fn tech_providers_without_collapse_keep_authored_damage_transitions() {
    let file = generals_assets::content::scan(generals_assets::virtual_assets::Asset {
        path: "tech.ini".into(),
        origin: "tech provider transition regression".into(),
        bytes: b"Object Provider\nBehavior=TechBuildingBehavior Ownership\nEnd\nBehavior=TransitionDamageFX Damage\nDamagedParticleSystem1=Bone:None RandomBone:No PSys:Smoke\nReallyDamagedParticleSystem1=Bone:None RandomBone:No PSys:Smoke\nReallyDamagedParticleSystem2=Bone:None RandomBone:No PSys:Explosion\nEnd\nEnd".to_vec(),
    }).unwrap();
    let object = &file.declarations[0];
    let rules = damage_transitions(std::slice::from_ref(&file), object).unwrap();
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].particles[1][0].template, "Smoke");
    assert_eq!(rules[0].particles[2][1].template, "Explosion");
    assert!(
        load(std::slice::from_ref(&file), object, None)
            .unwrap()
            .is_none()
    );
}

#[test]
fn transition_slot_order_and_numbered_bones_follow_native_fields() {
    let text = "Object Tower\nBehavior=TransitionDamageFX FX\nRubbleParticleSystem4=Bone:None RandomBone:No PSys:Flare\nRubbleParticleSystem1=Bone:None RandomBone:No PSys:Smoke\nEnd\nEnd";
    let scan = |text: &str| {
        generals_assets::content::scan(generals_assets::virtual_assets::Asset {
            path: "structure.ini".into(),
            origin: "authored slots".into(),
            bytes: text.as_bytes().to_vec(),
        })
        .unwrap()
    };
    let file = scan(text);
    let rules = transitions::load(&file.declarations[0].lines).unwrap();
    assert_eq!(
        rules[0].particles[3]
            .iter()
            .map(|particle| particle.template.as_str())
            .collect::<Vec<_>>(),
        ["Smoke", "Flare"]
    );
    let randomized = scan(&text.replace("Bone:None RandomBone:No", "Bone:Smoke RandomBone:Yes"));
    let rules = transitions::load(&randomized.declarations[0].lines).unwrap();
    assert!(
        rules[0].particles[3]
            .iter()
            .all(|particle| particle.random_bone && particle.bone == "Smoke")
    );
    let mixed = scan(&text.replace(
        "RubbleParticleSystem4=Bone:None RandomBone:No PSys:Flare",
        "RubbleFXList4=Loc: X:1 Y:-2 Z:3 FXList:Flare",
    ));
    let rules = transitions::load(&mixed.declarations[0].lines).unwrap();
    let effect = &rules[0].effects[3][0];
    assert_eq!(effect.slot, 4);
    assert_eq!(
        effect.local.map(f32::to_bits),
        [1.0_f32, -2.0, 3.0].map(f32::to_bits)
    );
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/structure_death/tests/installed_tests.rs"
));
