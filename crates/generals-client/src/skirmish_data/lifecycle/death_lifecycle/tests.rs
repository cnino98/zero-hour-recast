use super::*;
use generals_assets::{content, virtual_assets::Asset};

fn source(text: &str) -> ContentFile {
    content::scan(Asset {
        path: "death.ini".into(),
        origin: "native death fixture".into(),
        bytes: text.as_bytes().to_vec(),
    })
    .unwrap()
}

#[test]
fn original_defaults_and_overrides_keep_distinct_frame_units() {
    let file = source(
        "GameData\nGravity=-900\nGroundStiffness=0.6\nEnd\nObject GLAInfantryTerrorist\nBehavior=PhysicsBehavior Physics\nMass=5\nEnd\nBehavior=SlowDeathBehavior Death\nDeathTypes=NONE +SUICIDED\nSinkDelay=3000\nSinkRate=0.5\nDestructionDelay=8000\nFlingForce=8\nFlingForceVariance=3\nFlingPitch=60\nFlingPitchVariance=10\nFX=INITIAL FX_TerroristExplode\nEnd\nEnd\n",
    );
    let rules = load(std::slice::from_ref(&file), &file.declarations[1])
        .unwrap()
        .unwrap();
    let gravity = -900.0 * (FRAME_SECONDS * FRAME_SECONDS);
    assert_eq!(
        rules.physics.as_ref().unwrap().gravity.to_bits(),
        gravity.to_bits()
    );
    assert_eq!(
        rules.physics.as_ref().unwrap().forward.to_bits(),
        0.15_f32.to_bits()
    );
    assert_eq!(
        rules.physics.as_ref().unwrap().stiffness.to_bits(),
        0.6_f32.to_bits()
    );
    assert_eq!(rules.slow[0].probability, 10);
    assert_eq!(rules.slow[0].sink_delay, [90, 0]);
    assert_eq!(rules.slow[0].destruction_delay, [240, 0]);
    assert_eq!(
        rules.slow[0].sink_rate.to_bits(),
        (0.5 * FRAME_SECONDS).to_bits()
    );
    assert_eq!(
        rules.slow[0]
            .fling
            .as_ref()
            .unwrap()
            .force
            .map(f32::to_bits),
        [8.0, 3.0].map(f32::to_bits)
    );
}

#[test]
fn original_toxin_ocl_retains_disposition_and_airborne_guard() {
    let file = source(
        "GameData\nEnd\nObject GLAInfantryTerrorist\nBehavior=PhysicsBehavior Physics\nMass=5\nEnd\nBehavior=SlowDeathBehavior Death\nDeathTypes=NONE +POISONED\nOCL=INITIAL OCL_ToxicInfantry_TerroristOnly\nEnd\nEnd\nObjectCreationList OCL_ToxicInfantry_TerroristOnly\nCreateObject\nObjectNames=ToxicInfantry_TerroristOnly\nDisposition=LIKE_EXISTING\nSkipIfSignificantlyAirborne=Yes\nEnd\nEnd\n",
    );
    let rules = load(std::slice::from_ref(&file), &file.declarations[1])
        .unwrap()
        .unwrap();
    assert_eq!(
        rules.physics.as_ref().unwrap().gravity.to_bits(),
        (-1.0_f32).to_bits()
    );
    let Spawn::Object {
        name,
        skip_airborne,
    } = &rules.slow[0].objects[0][0]
    else {
        panic!("native toxic infantry spawn");
    };
    assert_eq!(name, "ToxicInfantry_TerroristOnly");
    assert!(skip_airborne);
}

#[test]
fn missing_phase_weapon_keeps_native_nullable_choice() {
    let file = source(
        "GameData\nEnd\nObject GLAInfantryTerrorist\nBehavior=PhysicsBehavior Physics\nEnd\nBehavior=SlowDeathBehavior Death\nWeapon=INITIAL Unknown\nEnd\nEnd\n",
    );
    let rules = load(std::slice::from_ref(&file), &file.declarations[1])
        .unwrap()
        .unwrap();
    assert_eq!(rules.slow[0].weapons[0], [usize::MAX]);
    assert!(rules.weapons.is_empty());
}

#[test]
fn every_authored_death_branch_remains_in_order_including_nullable_gamma_ocl() {
    let file = source(
        "GameData\nEnd\nObject GLAInfantryTerrorist\nBehavior=PhysicsBehavior Physics\nMass=5\nEnd\nBehavior=SlowDeathBehavior Normal\nDeathTypes=NONE +POISONED\nFX=INITIAL FX_DieByToxinGLA\nEnd\nBehavior=SlowDeathBehavior Beta\nDeathTypes=NONE +POISONED_BETA\nFX=INITIAL FX_DieByToxinGLA\nEnd\nBehavior=SlowDeathBehavior Gamma\nDeathTypes=NONE +POISONED_GAMMA\nOCL=INITIAL OCL_ToxicInfantryGamma_TerroristOnly\nEnd\nEnd\n",
    );
    let rules = load(std::slice::from_ref(&file), &file.declarations[1])
        .unwrap()
        .unwrap();
    assert_eq!(rules.slow.len(), 3);
    assert_eq!(
        rules.slow[0].conditions.death_mask,
        1 << generals_sim::skirmish::DeathType::Poisoned as u32
    );
    assert_eq!(
        rules.slow[1].conditions.death_mask,
        1 << generals_sim::skirmish::DeathType::PoisonedBeta as u32
    );
    assert_eq!(
        rules.slow[2].conditions.death_mask,
        1 << generals_sim::skirmish::DeathType::PoisonedGamma as u32
    );
    assert!(matches!(rules.slow[2].objects[0][0], Spawn::None));
}

#[test]
fn corpse_physics_loads_friction_options_while_registered_ai_owns_dead_movement() {
    for (options, expected) in [
        ("", Some((false, false))),
        ("StickToGround=Yes\n", Some((true, false))),
        ("Apply2DFrictionWhenAirborne=Yes\n", Some((false, true))),
        ("LocomotorWorksWhenDead=Yes\n", Some((false, false))),
    ] {
        let file = source(&format!(
            "GameData\nEnd\nLocomotor Original\n{options}End\nObject ChinaVehicleListeningOutpost\nLocomotor=SET_NORMAL Original\nBehavior=PhysicsBehavior Physics\nMass=50\nEnd\nBehavior=SlowDeathBehavior Death\nDestructionDelay=1789\nEnd\nEnd\n"
        ));
        let result = load(std::slice::from_ref(&file), &file.declarations[2]);
        if let Some((stick, airborne)) = expected {
            let physics = result.unwrap().unwrap().physics.unwrap();
            assert_eq!(physics.stick_to_ground, stick);
            assert_eq!(physics.airborne_friction, airborne);
        } else {
            assert!(
                result.is_err_and(|error| error.to_string().contains("working ground locomotor"))
            );
        }
    }
}

#[test]
fn reconciled_default_destroy_removal_and_replacement_reach_real_death_consumer() {
    let baseline_text = "Object DefaultThingTemplate\nBehavior=DestroyDie ModuleTag_DefaultDestroyDie\nDeathTypes=ALL -BURNED\nEnd\nEnd\nObject Civilian\nSide=Civilian\nKindOf=STRUCTURE\nEnd\n";
    let baseline = source(baseline_text);
    for (override_text, expected) in [
        ("", Some(false)),
        (
            "Object Civilian\nRemoveModule=ModuleTag_DefaultDestroyDie\nEnd\n",
            None,
        ),
        (
            "Object Civilian\nReplaceModule=ModuleTag_DefaultDestroyDie\nBehavior=DestroyDie MapDestroy\nDeathTypes=NONE +BURNED\nEnd\nEnd\nEnd\n",
            Some(true),
        ),
    ] {
        let overrides = if override_text.is_empty() {
            Vec::new()
        } else {
            vec![
                content::scan(Asset {
                    path: "maps/death/map.ini".into(),
                    origin: "raw death regression".into(),
                    bytes: override_text.as_bytes().to_vec(),
                })
                .unwrap(),
            ]
        };
        let baseline = std::slice::from_ref(&baseline);
        let metadata =
            crate::skirmish_data::module_metadata::load(baseline, &overrides, &["Civilian"])
                .unwrap();
        let mut files = vec![source(baseline_text)];
        crate::skirmish_data::module_metadata::reconcile(
            &mut files, baseline, &overrides, &metadata,
        )
        .unwrap();
        let object = definition(&files, "Object", "Civilian").unwrap();
        let rules = crate::skirmish_data::death_callbacks::destroy(object).unwrap();
        assert_eq!(rules.len(), usize::from(expected.is_some()));
        if let Some(burned) = expected {
            let death_mask = rules[0].death_mask;
            let burn_bit = 1 << generals_sim::skirmish::DeathType::Burned as u32;
            assert_eq!(death_mask & burn_bit != 0, burned);
            if !override_text.is_empty() {
                assert_eq!(death_mask, burn_bit);
                let entry = &metadata["Civilian"].modules[0][0];
                assert_eq!(entry.tag, "MapDestroy");
                assert_eq!(entry.source.path, "maps/death/map.ini");
                assert_eq!(entry.source.origin, "raw death regression");
                assert_eq!(entry.source.line, 3);
                assert!(!entry.copied_from_default);
            }
        }
    }
}

#[test]
fn replacement_destroy_keeps_native_die_slot_order_after_a_map_added_fx() {
    let baseline_text = "Object DefaultThingTemplate\nBehavior=DestroyDie DefaultDestroy\nEnd\nEnd\nObject Civilian\nSide=Civilian\nEnd\n";
    let baseline = vec![source(baseline_text)];
    let overrides = vec![content::scan(Asset {
        path: "maps/death/map.ini".into(),
        origin: "ordered raw death regression".into(),
        bytes: b"Object Civilian\nAddModule\nBehavior=FXListDie MapFx\nDeathFX=FX_CivilianDie\nEnd\nEnd\nReplaceModule=DefaultDestroy\nBehavior=DestroyDie MapDestroy\nEnd\nEnd\nEnd\n".to_vec(),
    }).unwrap()];
    let metadata =
        crate::skirmish_data::module_metadata::load(&baseline, &overrides, &["Civilian"]).unwrap();
    let mut files = vec![source(baseline_text)];
    crate::skirmish_data::module_metadata::reconcile(&mut files, &baseline, &overrides, &metadata)
        .unwrap();
    files.push(source("FXList FX_CivilianDie\nEnd\n"));
    let object = definition(&files, "Object", "Civilian").unwrap();
    let effects = crate::skirmish_data::death_callbacks::fx(&files, object).unwrap();
    assert_eq!(effects.len(), 1);
    assert_eq!(effects[0].effect, "FX_CivilianDie");
    assert_eq!(
        crate::skirmish_data::death_callbacks::destroy(object)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        metadata["Civilian"].modules[0]
            .iter()
            .map(|entry| entry.tag.as_str())
            .collect::<Vec<_>>(),
        ["MapFx", "MapDestroy"]
    );
}

#[test]
fn authored_derived_instances_keep_base_data_and_native_angular_duration_defaults() {
    let file = source(
        "Object Copter\nSide=America\nBehavior=HelicopterSlowDeathBehavior First\nSinkDelay=200\nDestructionDelay=1500\nSpiralOrbitTurnRate=83\nSelfSpinUpdateAmount=7\nMinBladeFlyOffDelay=25\nMaxBladeFlyOffDelay=50\nEnd\nBehavior=HelicopterSlowDeathBehavior Second\nProbabilityModifier=3\nMaxBraking=900\nEnd\nBehavior=JetSlowDeathBehavior Jet\nRollRate=0.2\nDelaySecondaryFromInitialDeath=15\nEnd\nEnd\n",
    );
    let rules = load(std::slice::from_ref(&file), &file.declarations[0])
        .unwrap()
        .unwrap();
    assert_eq!(
        rules
            .slow
            .iter()
            .map(|rule| rule.tag.as_str())
            .collect::<Vec<_>>(),
        ["First", "Second", "Jet"]
    );
    assert_eq!(rules.slow[0].sink_delay, [6, 0]);
    assert_eq!(rules.slow[0].destruction_delay, [45, 0]);
    let Derived::Helicopter(first) = &rules.slow[0].derived else {
        panic!("first helicopter")
    };
    let Derived::Helicopter(second) = &rules.slow[1].derived else {
        panic!("second helicopter")
    };
    assert_eq!(first.braking.to_bits(), 99_999.0_f32.to_bits());
    let angular = 83.0_f32 * ((1.0 / 30.0) * (std::f32::consts::PI / 180.0));
    assert_eq!(first.orbit_turn.to_bits(), angular.to_bits());
    assert_eq!(
        first.blade_delay.map(f32::to_bits),
        [0.75_f32, 1.5].map(f32::to_bits)
    );
    assert_eq!(first.spin_step.to_bits(), 7.0_f32.to_radians().to_bits());
    let braking = 900.0_f32 * ((1.0 / 30.0) * (1.0 / 30.0));
    assert_eq!(second.braking.to_bits(), braking.to_bits());
    let Derived::Jet(jet) = &rules.slow[2].derived else {
        panic!("jet")
    };
    assert_eq!(jet.secondary_delay, 1);
    assert_eq!(jet.roll_rate.to_bits(), 0.2_f32.to_bits());
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/death_lifecycle/tests/installed_tests.rs"
));
