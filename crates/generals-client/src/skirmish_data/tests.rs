use super::{DamageType, armor_coefficients, definition, finite_number, placement_angle, unit_ai};
use generals_assets::{content, virtual_assets::Asset};

#[test]
fn omitted_projectile_armor_conditions_keep_the_native_empty_mask() {
    let source = "Object GenericTankShell\nArmorSet\nArmor=ProjectileArmor\nEnd\nArmorSet\nConditions=PLAYER_UPGRADE\nArmor=UpgradedArmor\nEnd\nEnd\n";
    let parse = |source: &str| {
        content::scan(Asset {
            path: "projectile.ini".into(),
            origin: "original projectile armor contract".into(),
            bytes: source.as_bytes().to_vec(),
        })
        .unwrap()
    };
    let file = parse(source);
    let set = super::normal_set(&file.declarations[0].lines, "ArmorSet")
        .unwrap()
        .unwrap();
    assert_eq!(super::text(set, 1, "Armor").unwrap(), "ProjectileArmor");
    let ambiguous = parse(&source.replace("Conditions=PLAYER_UPGRADE", "Conditions=None"));
    assert!(super::normal_set(&ambiguous.declarations[0].lines, "ArmorSet").is_err());
}

#[test]
fn subobject_visibility_preserves_first_insertion_order_and_none_reset() {
    let parse = |source: &str| {
        content::scan(Asset {
            path: "draw.ini".into(),
            origin: "fixture".into(),
            bytes: format!("Object Test\n{source}\nEnd\n").into_bytes(),
        })
        .unwrap()
    };
    let file = parse("HideSubObject=Chassis\nHideSubObject=Barrel MuzzleFX\nShowSubObject=CHASSIS");
    assert_eq!(
        super::subobject_visibility(&file.declarations[0].lines),
        [("Chassis", false), ("Barrel", true), ("MuzzleFX", true)]
    );
    let file = parse("HideSubObject=Chassis\nShowSubObject=None\nHideSubObject=Barrel");
    assert_eq!(
        super::subobject_visibility(&file.declarations[0].lines),
        [("Barrel", true)]
    );
}

#[test]
fn production_exit_omitted_coordinates_keep_native_zero_defaults_without_creating_a_module() {
    use generals_sim::skirmish::Kind;
    let parse = |fields: &str| {
        content::scan(Asset {
            path: "exit.ini".into(),
            origin: "DefaultProductionExitUpdateModuleData contract".into(),
            bytes: format!(
                "Object Factory\nBehavior = DefaultProductionExitUpdate Exit\n{fields}End\nEnd\n"
            )
            .into_bytes(),
        })
        .unwrap()
    };
    for (fields, create, rally) in [
        ("", [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
        (
            "NaturalRallyPoint=X:0 Y:-60 Z:0\n",
            [0.0, 0.0, 0.0],
            [0.0, -60.0, 0.0],
        ),
        (
            "UnitCreatePoint=X:-18 Y:40 Z:0\n",
            [-18.0, 40.0, 0.0],
            [0.0, 0.0, 0.0],
        ),
    ] {
        let file = parse(fields);
        let exit = super::production_exit(&file.declarations[0], Kind::Factory)
            .unwrap()
            .unwrap();
        assert_eq!(exit.create.map(f32::to_bits), create.map(f32::to_bits));
        assert_eq!(exit.rally.map(f32::to_bits), rally.map(f32::to_bits));
    }
    for field in [
        "NaturalRallyPoint=X:3 Y:4 Z:12\n",
        "UnitCreatePoint=X:0 Y:0 Z:12\n",
    ] {
        let file = parse(field);
        let exit = super::production_exit(&file.declarations[0], Kind::Factory)
            .unwrap()
            .unwrap();
        assert_eq!(
            if field.starts_with("Natural") {
                exit.rally[2]
            } else {
                exit.create[2]
            }
            .to_bits(),
            12.0_f32.to_bits()
        );
    }
    let malformed = parse("UnitCreatePoint=X:0 Y:0\n");
    assert!(super::production_exit(&malformed.declarations[0], Kind::Factory).is_err());
    let file = content::scan(Asset {
        path: "no-exit.ini".into(),
        origin: "Absent exit module".into(),
        bytes: b"Object Factory\nEnd\n".to_vec(),
    })
    .unwrap();
    assert!(super::production_exit(&file.declarations[0], Kind::Factory).is_err());
    assert!(
        super::production_exit(&file.declarations[0], Kind::Vehicle)
            .unwrap()
            .is_none()
    );
}

#[test]
fn weapon_aim_angle_preserves_signed_degrees_and_rejects_nonfinite_values() {
    for (source, expected) in [
        ("", 0.0),
        (
            "AcceptableAimDelta=-30f",
            -30.0 * (std::f32::consts::PI / 180.0),
        ),
        (
            "AcceptableAimDelta=90",
            90.0 * (std::f32::consts::PI / 180.0),
        ),
    ] {
        let file = content::scan(Asset {
            path: "weapon.ini".into(),
            origin: "fixture".into(),
            bytes: format!("Weapon Test\n{source}\nEnd\n").into_bytes(),
        })
        .unwrap();
        let actual = super::weapon_aim_delta(&file.declarations[0].lines).unwrap();
        assert_eq!(actual.to_bits(), expected.to_bits());
    }
    let file = content::scan(Asset {
        path: "weapon.ini".into(),
        origin: "fixture".into(),
        bytes: b"Weapon Test\nAcceptableAimDelta=NaN\nEnd\n".to_vec(),
    })
    .unwrap();
    assert!(super::weapon_aim_delta(&file.declarations[0].lines).is_err());
}

#[test]
fn locomotor_surface_lists_preserve_source_bitmask_updates() {
    let parse = |fields: &str| {
        let file = content::scan(Asset {
            path: "locomotor.ini".into(),
            origin: "fixture".into(),
            bytes: format!("Locomotor Test\n{fields}\nEnd\n").into_bytes(),
        })
        .unwrap();
        super::locomotor_surface(&file.declarations[0].lines, &super::locomotor::stationary())
    };
    for source in [
        "Surfaces = GROUND",
        "Surfaces = GROUND RUBBLE",
        "Surfaces = GROUND RUBBLE\nSurfaces = -RUBBLE",
    ] {
        assert!(matches!(parse(source), Ok(super::MovementSurface::Ground)));
    }
    assert!(matches!(
        parse("Surfaces = GROUND RUBBLE\nSurfaces = AIR"),
        Ok(super::MovementSurface::Air)
    ));
    assert!(matches!(
        parse("Surfaces = GROUND\nSurfaces = -GROUND +AIR"),
        Ok(super::MovementSurface::Air)
    ));
    for source in [
        "Surfaces = GROUND AIR",
        "Surfaces = GROUND WATER",
        "Surfaces = GROUND CLIFF",
        "Surfaces = RUBBLE",
        "Surfaces = GROUND +AIR",
        "Surfaces = NONE AIR",
        "Surfaces = UNKNOWN",
    ] {
        assert!(parse(source).is_err(), "unexpectedly accepted {source}");
    }
}

#[test]
fn bare_condition_state_supplies_the_authored_sneak_attack_day_model() {
    let file = content::scan(Asset {
        path: "object/factionbuilding.ini".into(),
        origin: "Sneak Attack source normal-state shape".into(),
        bytes: b"Object GLASneakAttackTunnelNetwork\nDraw=W3DModelDraw Tag\nConditionState\nModel=UBSNATK_1\nEnd\nConditionState=DAMAGED\nModel=UBSNATK_E\nEnd\nEnd\nEnd\n".to_vec(),
    }).unwrap();
    let draw = super::blocks(&file.declarations[0].lines, 0, "Draw").unwrap()[0];
    let state = super::normal_state(draw).unwrap();
    assert_eq!(super::text(state, 2, "Model").unwrap(), "UBSNATK_1");
}

#[test]
fn normal_state_hides_attached_muzzle_geometry_and_day_headlights() {
    use generals_assets::w3d::{Bounds, Mesh, Model};
    let file = content::scan(Asset {
        path: "object.ini".into(), origin: "fixture".into(),
        bytes: b"Object Vehicle\nDraw=W3DTruckDraw Test\nConditionState=NONE\nWeaponMuzzleFlash=PRIMARY Flash\nEnd\nEnd\nEnd\n".to_vec(),
    }).expect("source state");
    let draw = super::blocks(&file.declarations[0].lines, 0, "Draw").unwrap()[0];
    let state = super::normal_state(draw).unwrap();
    let mesh = |name: &str, bone: &str| Mesh {
        name: name.into(),
        bone_name: Some(bone.into()),
        attributes: 0,
        sort_level: 0,
        subobject_order: 0,
        bounds: generals_assets::w3d::Bounds {
            min: [0.0; 3],
            max: [0.0; 3],
        },
        sphere_center: [0.0; 3],
        sphere_radius: 1.0,
        bound_transform: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0; 3]],
        positions: vec![[0.0; 3]],
        indices: Vec::new(),
        normals: None,
        materials: None,
        deformation: None,
    };
    let mut model = Model {
        hlod: false,
        emitter: None,
        shadow_lod: None,
        scene_sphere: None,
        scene_bounds: generals_assets::w3d::Bounds {
            min: [0.0; 3],
            max: [0.0; 3],
        },
        meshes: vec![
            mesh("VEHICLE.EFFECT", "Flash01"),
            mesh("VEHICLE.Flash01", "Turret"),
            mesh("VEHICLE.HEADLIGHTS", "Light"),
        ],
        bone_names: vec![
            "ROOT".into(),
            "Flash01".into(),
            "Turret".into(),
            "Light".into(),
        ],
        bounds: Bounds {
            min: [0.0; 3],
            max: [0.0; 3],
        },
        hierarchy: None,
    };
    super::hide_idle_effects(&mut model, state);
    assert_ne!(model.meshes[0].attributes & 0x1000, 0);
    assert_eq!(model.meshes[1].attributes & 0x1000, 0);
    assert_ne!(model.meshes[2].attributes & 0x1000, 0);
}

#[test]
fn later_scalar_assignment_overwrites_original_value() {
    let file = content::scan(Asset {
        path: "object.ini".into(),
        origin: "fixture".into(),
        bytes: b"Object HQ\nPlacementViewAngle=0\nPlacementViewAngle=90\nEnd\n".to_vec(),
    })
    .expect("object fixture");
    let angle = placement_angle(&file.declarations[0].lines).expect("repeated scalar is valid");
    assert!((angle - std::f32::consts::FRAC_PI_2).abs() < f32::EPSILON);
}

#[test]
fn armor_default_resets_earlier_specialized_coefficients() {
    let file = content::scan(Asset {
        path: "armor.ini".into(),
        origin: "fixture".into(),
        bytes:
            b"Armor Tank\nArmor=ARMOR_PIERCING 50%\nArmor=DEFAULT 100%\nArmor=SMALL_ARMS 10%\nEnd\n"
                .to_vec(),
    })
    .expect("armor fixture");
    let armor = armor_coefficients(&file.declarations[0].lines).expect("ordered coefficients");
    assert!((armor[0] - 1.0).abs() < f32::EPSILON);
    assert!((armor[1] - 0.1).abs() < f32::EPSILON);
}

#[test]
fn armor_defaults_and_overrides_cover_special_damage_types_in_source_order() {
    let file = content::scan(Asset {
        path: "armor.ini".into(), origin: "source armor fixture".into(),
        bytes: b"Armor Tested\nArmor=POISON 0%\nArmor=Default 75%\nArmor=LASER 20%\nArmor=HAZARD_CLEANUP 0%\nArmor=FLAME 50%\nArmor=JET_MISSILES 25%\nArmor=RADIATION 10%\nArmor=MICROWAVE 15%\nArmor=WATER 40%\nEnd\n".to_vec(),
    }).unwrap();
    let armor = armor_coefficients(&file.declarations[0].lines).unwrap();
    for (kind, expected) in [
        (DamageType::Poison, 0.75_f32),
        (DamageType::Laser, 0.2),
        (DamageType::HazardCleanup, 0.0),
        (DamageType::Flame, 0.5),
        (DamageType::JetMissiles, 0.25),
        (DamageType::Radiation, 0.1),
        (DamageType::Microwave, 0.15),
        (DamageType::Water, 0.4),
    ] {
        assert_eq!(armor[kind as usize].to_bits(), expected.to_bits());
    }
}

#[test]
fn dozer_interface_identity_requires_the_authored_dozer_or_worker_ai_module() {
    for (module, dozer, collector) in [
        ("DozerAIUpdate", true, false),
        ("WorkerAIUpdate", true, true),
        ("SupplyTruckAIUpdate", false, true),
        ("ChinookAIUpdate", false, true),
        ("AIUpdateInterface", false, false),
    ] {
        let file = content::scan(Asset {
            path: "object.ini".into(),
            origin: "native dozer interface fixture".into(),
            bytes: format!(
                "Object Builder\nKindOf=DOZER\nBehavior={module} ModuleTag_AI\nEnd\nEnd\n"
            )
            .into_bytes(),
        })
        .unwrap();
        let ai = unit_ai(&file.declarations[0]).unwrap();
        assert_eq!(
            matches!(
                ai.update,
                generals_sim::skirmish::UnitAiUpdate::Dozer
                    | generals_sim::skirmish::UnitAiUpdate::Worker
            ),
            dozer
        );
        assert_eq!(
            matches!(
                ai.update,
                generals_sim::skirmish::UnitAiUpdate::SupplyTruck
                    | generals_sim::skirmish::UnitAiUpdate::Worker
            ),
            collector
        );
    }
}

#[test]
fn ai_flags_keep_yes_with_no_and_round_millisecond_checks_up() {
    let file = content::scan(Asset {
        path: "object.ini".into(), origin: "fixture".into(),
        bytes: b"Object Tank\nVisionRange=150\nBehavior=AIUpdateInterface ModuleTag_AI\nAutoAcquireEnemiesWhenIdle=Yes No ATTACK_BUILDINGS NotWhileAttacking\nMoodAttackCheckRate=67\nEnd\nEnd\n".to_vec(),
    }).expect("AI fixture");
    let ai = unit_ai(&file.declarations[0]).expect("native AI settings");
    assert!(ai.auto_acquire() && ai.auto_acquire_buildings() && ai.not_while_attacking());
    assert_eq!(ai.mood_check_frames, 3);
}

#[test]
fn refuses_ambiguous_definitions_and_nonfinite_source_stats() {
    let files = [content::scan(Asset {
        path: "object.ini".into(),
        origin: "fixture".into(),
        bytes: b"Object Tank\nEnd\nObject Tank\nEnd\n".to_vec(),
    })
    .expect("duplicated fixture")];
    assert!(definition(&files, "Object", "Tank").is_err());
    assert!(finite_number("NaN").is_err());
    assert!(finite_number("inf").is_err());
    assert!(finite_number("-1").is_err());
}

#[test]
fn source_real_prefix_preserves_installed_mogadishu_house_geometry() {
    // Authored dimensions isolate the invalid suffix seen in installed geometry.
    let file = content::scan(Asset {
        path: "numeric-prefix.ini".into(),
        origin: "authored numeric-prefix geometry".into(),
        bytes: b"Object PrefixBox\nGeometry=BOX\nGeometryMajorRadius=5.0\nGeometryMinorRadius=12.0\nGeometryHeight=40v.0\nEnd\n".to_vec(),
    })
    .expect("authored geometry fields");
    let bounds = super::support::geometry_bounds(&file.declarations[0].lines)
        .expect("source numeric prefix");
    assert_eq!(bounds.center_height.to_bits(), 20.0_f32.to_bits());
    assert_eq!(bounds.sphere_radius.to_bits(), 569.0_f32.sqrt().to_bits());
    assert_eq!(bounds.max_height.to_bits(), 40.0_f32.to_bits());
}

#[test]
fn source_real_prefix_keeps_sign_decimal_and_complete_exponent() {
    for (token, expected) in [
        ("100.0f", 100.0_f32),
        ("+.5tail", 0.5),
        ("2.e+2tail", 200.0),
        ("40e-", 40.0),
        ("40e+v", 40.0),
        ("40v.0", 40.0),
        ("+-0tail", -0.0),
        ("-0e-999tail", -0.0),
    ] {
        assert_eq!(finite_number(token).unwrap().to_bits(), expected.to_bits());
    }
    for token in [
        "v40",
        "+",
        "++1",
        ".",
        "e2",
        "-1tail",
        "1e100tail",
        "1e-999",
        "-1e-999",
    ] {
        assert!(finite_number(token).is_err(), "{token}");
    }
}
#[test]
fn supply_exit_parses_native_temporary_stealth_duration_and_zero_default() {
    for (field, expected) in [("", 0), ("GrantTemporaryStealth=20000\n", 600)] {
        let file = content::scan(Asset {
            path: "supply-exit.ini".into(),
            origin: "SupplyCenterProductionExitUpdate data".into(),
            bytes: format!(
                "Object Depot\nBehavior=SupplyCenterProductionExitUpdate Exit\n{field}End\nEnd\n"
            )
            .into_bytes(),
        })
        .unwrap();
        let exit = super::production_exit(
            &file.declarations[0],
            generals_sim::skirmish::Kind::SupplyCenter,
        )
        .unwrap()
        .unwrap();
        assert_eq!(exit.temporary_stealth_frames, expected);
        assert!(!exit.extend_rally);
    }
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/tests/installed_tests.rs"
));
