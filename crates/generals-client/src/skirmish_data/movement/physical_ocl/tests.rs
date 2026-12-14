use super::*;
use generals_assets::{content, virtual_assets::Asset};
use generals_sim::skirmish::object_creation;

#[test]
fn creation_nuggets_keep_cross_kind_order_native_rates_and_signed_offsets() {
    let file = content::scan(Asset { path: "ocl.ini".into(), origin: "native physical OCL parser fixture".into(), bytes: b"ObjectCreationList Death\nCreateDebris\nModelNames=AVRaptor_D4\nMass=3\nOffset=X:-5.598 Y:8.188 Z:0.04\nDisposition=SEND_IT_FLYING INHERIT_VELOCITY RANDOM_FORCE\nSpinRate=20\nEnd\nCreateObject\nObjectNames=AmericaJetRaptorHulk\nIgnorePrimaryObstacle=Yes\nDisposition=LIKE_EXISTING\nEnd\nCreateDebris\nModelNames=AVRaptor_D2 AVRaptor_D3\nMass=3\nCount=2\nEnd\nEnd\n".to_vec() }).unwrap();
    let list = load(&[file], "Death").unwrap();
    assert_eq!(list.nuggets.len(), 3);
    assert_eq!(list.nuggets[1].names, ["AmericaJetRaptorHulk"]);
    assert!(list.nuggets[1].debris_mass.is_none());
    assert!(list.nuggets[1].ignore_primary_obstacle);
    assert!(!list.nuggets[0].ignore_primary_obstacle);
    assert_eq!(list.nuggets[2].count, 2);
    let first = &list.nuggets[0];
    assert_eq!(
        first.offset.map(f32::to_bits),
        [-5.598_f32, 8.188, 0.04].map(f32::to_bits)
    );
    assert_eq!(
        first.spin_rate.unwrap().to_bits(),
        (20.0_f32.to_radians() * (1.0 / 30.0)).to_bits()
    );
    assert_eq!(
        first.disposition,
        physical_ocl::SEND_FLYING | physical_ocl::INHERIT_VELOCITY | physical_ocl::RANDOM_FORCE
    );
}

#[test]
fn ordinary_containment_retains_payload_and_uses_the_generic_callback() {
    let file = content::scan(Asset { path: "ocl.ini".into(), origin: "native container dependency rejection".into(), bytes: b"ObjectCreationList Pilot\nCreateObject\nObjectNames=AmericaInfantryPilot\nPutInContainer=AmericaParachute\nEnd\nEnd\n".to_vec() }).unwrap();
    let list = load(&[file], "Pilot").unwrap();
    assert!(list.nuggets.is_empty());
    let (index, object) = &list.ordinary_nuggets[0];
    assert_eq!(*index, 0);
    assert_eq!(object.names, ["AmericaInfantryPilot"]);
    assert_eq!(object.container, "AmericaParachute");
}

#[test]
fn ordinary_death_object_retains_live_player_guard_before_debris() {
    let file = content::scan(Asset {
        path: "ocl.ini".into(),
        origin: "mixed native OCL fixture".into(),
        bytes: b"ObjectCreationList Death\nCreateObject\nObjectNames=AmericaInfantryRanger\nRequiresLivePlayer=Yes\nIgnorePrimaryObstacle=Yes\nDisposition=SEND_IT_OUT\nDispositionIntensity=4\nCount=6\nEnd\nCreateDebris\nModelNames=ABPwrPlant_d01\nMass=3\nCount=3\nEnd\nEnd\n".to_vec(),
    }).unwrap();
    let list = load(&[file], "Death").unwrap();
    let (index, object) = &list.ordinary_nuggets[0];
    assert_eq!(*index, 0);
    assert_eq!(object.count, 6);
    assert_eq!(object.disposition, physical_ocl::SEND_OUT);
    assert_eq!(
        object.flags,
        object_creation::REQUIRES_LIVE_PLAYER
            | object_creation::IGNORE_PRIMARY_OBSTACLE
            | object_creation::PRESERVE_LAYER
    );
    assert_eq!(list.nuggets[0].count, 3);
    assert_eq!(list.nuggets[0].names, ["ABPwrPlant_d01"]);
}

fn physical_fixture(body: &str) -> Vec<ContentFile> {
    vec![content::scan(Asset {
        path: "physical.ini".into(), origin: "physical callback ownership fixture".into(),
        bytes: format!("GameData\nGravity=-1\nEnd\nObject GenericDebris\nBehavior=PhysicsBehavior Physics\nVehicleCrashesIntoBuildingWeaponTemplate=NONE\nVehicleCrashesIntoNonBuildingWeaponTemplate=NONE\nEnd\n{body}End\nFXList NativeInitial\nEnd\n").into_bytes(),
    }).unwrap()]
}

#[test]
fn physical_owner_retains_exact_single_native_slow_and_rejects_other_die_mixes() {
    for extra in [
        "Behavior=FXListDie Extra\nDeathFX=Extra\nEnd\n",
        "Behavior=SlowDeathBehavior Second\nDestructionDelay=1000\nEnd\n",
        "Behavior=InstantDeathBehavior Extra\nEnd\n",
    ] {
        let files = physical_fixture(&format!(
            "Behavior=SlowDeathBehavior Death\nSinkDelay=1000\nDestructionDelay=2000\nEnd\n{extra}"
        ));
        let object = definition(&files, "Object", "GenericDebris").unwrap();
        let lifecycle = super::super::super::death_lifecycle::load(&files, object)
            .unwrap()
            .unwrap();
        assert!(rules(&files, object, Some(&lifecycle)).is_err());
    }
}

#[test]
fn physical_owner_uses_real_parsed_slow_selector_fling_and_initial_fx() {
    let files = physical_fixture(
        "Behavior=SlowDeathBehavior Death\nSinkDelay=1000\nDestructionDelay=2000\nSinkRate=2\nModifierBonusPerOverkillPercent=10%\nExemptStatus=UNDER_CONSTRUCTION\nDeathTypes=NONE +NORMAL\nFlingForce=10\nFlingPitch=20\nFX=INITIAL NativeInitial\nEnd\n",
    );
    let object = definition(&files, "Object", "GenericDebris").unwrap();
    let mut lifecycle = super::super::super::death_lifecycle::load(&files, object)
        .unwrap()
        .unwrap();
    let parsed = &lifecycle.slow[0];
    assert_eq!(parsed.overkill_bonus.to_bits(), (10.0_f32 * 0.01).to_bits());
    assert_ne!(parsed.conditions.exempt_status, 0);
    assert_eq!(
        parsed.conditions.death_mask,
        1 << generals_sim::skirmish::DeathType::Normal as u32
    );
    assert_eq!(
        parsed.fling.as_ref().unwrap().force[0].to_bits(),
        10.0_f32.to_bits()
    );
    assert_eq!(
        parsed.fling.as_ref().unwrap().pitch[0].to_bits(),
        20.0_f32.to_radians().to_bits()
    );
    assert_eq!(parsed.fx[0], ["NativeInitial"]);
    let actual = rules(&files, object, Some(&lifecycle)).unwrap().unwrap();
    let Death::Slow(actual) = actual.death else {
        panic!("actual SlowDeath binding");
    };
    assert_eq!(actual.sink_delay, parsed.sink_delay);
    assert_eq!(actual.destruction_delay, parsed.destruction_delay);
    assert_eq!(actual.sink_rate.to_bits(), parsed.sink_rate.to_bits());
    assert!(rules(&files, object, None).is_err());
    lifecycle.slow[0].tag = "DifferentInstance".into();
    assert!(rules(&files, object, Some(&lifecycle)).is_err());
}

#[test]
fn physical_list_rejects_repeated_or_late_source_force_without_reordering() {
    for body in [
        "ApplyRandomForce\nEnd\nApplyRandomForce\nEnd",
        "CreateDebris\nModelNames=UITech_Man_SKN\nMass=5\nEnd\nApplyRandomForce\nEnd",
    ] {
        let file = content::scan(Asset {
            path: "ocl.ini".into(),
            origin: "source OCL declaration-order boundary".into(),
            bytes: format!("ObjectCreationList Test\n{body}\nEnd\n").into_bytes(),
        })
        .unwrap();
        assert!(load(&[file], "Test").is_err());
    }
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/physical_ocl/tests/installed_tests.rs"
));
