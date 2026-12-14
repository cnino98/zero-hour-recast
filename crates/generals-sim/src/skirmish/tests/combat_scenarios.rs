//! Weapon, damage, body admission and healing scenarios.
use super::*;

#[test]
fn invalid_continuous_fire_values_cannot_enter_authoritative_cooldowns() {
    let mut game = game();
    let tank = game.type_for(0, Kind::Tank).unwrap();
    game.catalog[tank].weapon.continuous_fire = Some(ContinuousFire {
        mean_shots: 2,
        fast_shots: 6,
        coast_frames: 30.0,
    });
    assert!(validate_catalog(&game.catalog, &game.rules).is_ok());
    game.catalog[tank].weapon.bonuses.template[3][3] = 0.0;
    assert!(validate_catalog(&game.catalog, &game.rules).is_err());
    game.catalog[tank].weapon.bonuses.template[3][3] = 3.0;
    game.catalog[tank]
        .weapon
        .continuous_fire
        .as_mut()
        .unwrap()
        .coast_frames = f32::NAN;
    assert!(validate_catalog(&game.catalog, &game.rules).is_err());
}

#[test]
fn projectiles_use_damage_category_armor_and_reload_after_the_last_clip_round() {
    let mut game = game();
    let tank = game.type_for(0, Kind::Tank).unwrap();
    let worker = game.type_for(1, Kind::Builder).unwrap();
    game.catalog[tank].weapon.damage = 20.0;
    game.catalog[tank].weapon.damage_type = DamageType::InfantryMissile;
    game.catalog[tank].weapon.delay = 0.1;
    game.catalog[tank].weapon.clip_size = 3;
    game.catalog[tank].weapon.reload_seconds = 0.7;
    game.catalog[worker].armor[..7].copy_from_slice(&[1.0, 0.5, 0.25, 0.75, 0.125, 1.0, 1.0]);
    let actor = game.spawn(tank, 0, [305.0, 505.0], true);
    let target = game.spawn(worker, 1, [405.0, 505.0], true);
    game.attack(actor, target).unwrap();
    let mut firing_frames = Vec::new();
    for frame in 1..=35 {
        game.step();
        if game.presentation.shots.iter().any(|shot| shot.owner == 0) {
            firing_frames.push(frame);
        }
        if frame == 7 {
            assert!((game.entities[target].health - 100.0).abs() < f32::EPSILON);
        }
        if frame == 8 {
            assert!((game.entities[target].health - 95.0).abs() < f32::EPSILON);
        }
        if frame == 28 {
            assert!((game.entities[target].health - 85.0).abs() < f32::EPSILON);
        }
    }
    // The first Aim callback enters Fire; its next callback fires at frame two.
    // AIStates.cpp Aim succeeds when the weapon becomes ready (three frames),
    // then Fire shoots on its next update. After the third round the 21-frame
    // clip reload likewise precedes that Aim-to-Fire callback. RTS_GENERALS=0
    // fast_float_ceil rounds the exact five-frame flight upward to six; the
    // fourth projectile is still in flight at the end of this sample.
    assert_eq!(firing_frames, [2, 6, 10, 32]);
    assert!((game.entities[target].health - 85.0).abs() < f32::EPSILON);
}

#[test]
fn direct_rifle_damage_is_immediate_and_actual_shot_overrides_reload_pose() {
    let mut game = game();
    let infantry = game.type_for(0, Kind::Infantry).unwrap();
    game.catalog[infantry].ai.acquisition = 0;
    game.catalog[infantry].weapon.speed = 999_999.0;
    game.catalog[infantry].weapon.clip_size = 1;
    game.catalog[infantry].weapon.reload_seconds = 0.7;
    game.catalog[infantry].weapon.motion = Some(WeaponMotion {
        turret_mounts: None,
        launches: std::array::from_fn(|_| vec![super::LaunchTransform::IDENTITY]),
        damage_thresholds: [0.5, 0.1],
        shots_per_barrel: 1,
        projectile_type: None,
        collide_mask: 0,
        shell_speed_scale: None,
    });
    let attacker = game.spawn(infantry, 0, [300.0, 100.0], true);
    let victim = game.spawn(infantry, 1, [400.0, 100.0], true);
    game.entities[victim].ai.mood.next_check = u64::MAX;
    game.attack(attacker, victim).unwrap();
    game.step();
    assert_eq!(game.entities[victim].health.to_bits(), 100.0_f32.to_bits());
    game.step();
    assert!((game.entities[victim].health - 40.0).abs() < f32::EPSILON);
    assert!(game.projectiles.is_empty());
    assert_eq!(game.entities[attacker].weapon_condition(), Some("FIRING_A"));
    game.step();
    assert_eq!(
        game.entities[attacker].weapon_condition(),
        Some("RELOADING_A")
    );
    game.stop(attacker).unwrap();
    game.step(); // The FINAL weapon status helper updates the drawable.
    assert_eq!(game.entities[attacker].weapon_condition(), None);
}

#[test]
fn radius_healing_obeys_masks_and_keeps_one_benefactor_at_deadline() {
    let mut game = game();
    let healer_type = game.catalog.len();
    let mut healer = fixture_type(Faction::Gla, Kind::Vehicle);
    healer.maintenance.auto_heal.push(AutoHeal {
        damage_delay: 0,
        starts_active: true,
        triggers: Vec::new(),
        conflicts: Vec::new(),
        requires_all: false,
        amount: 5.0,
        delay: 30,
        targets: crate::skirmish::AutoHealTargets {
            radius: 100.0,
            affects_whole_player: false,
            kinds: Some(vec!["VEHICLE".into()]),
            forbidden: vec!["AIRCRAFT".into()],
            skip_self: true,
        },
        single_burst: false,
    });
    crate::skirmish::tests::register_update(&mut healer, "AutoHealBehavior");
    game.catalog.push(healer);
    let first = game.spawn(healer_type, 0, [305.0, 105.0], true);
    let second = game.spawn(healer_type, 0, [315.0, 105.0], true);
    let tank_type = game.type_for(0, Kind::Tank).unwrap();
    let target = game.spawn(tank_type, 0, [320.0, 105.0], true);
    let enemy = game.spawn(tank_type, 1, [325.0, 105.0], true);
    let boundary = game.spawn(tank_type, 0, [305.0, 205.0], true);
    let mut aircraft = fixture_type(Faction::Gla, Kind::Harvester);
    aircraft.kind_of.push("AIRCRAFT".into());
    let aircraft_type = game.catalog.len();
    game.catalog.push(aircraft);
    let airborne = game.spawn(aircraft_type, 0, [325.0, 105.0], true);
    for id in [target, enemy, boundary, airborne] {
        game.entities[id].health = 50.0;
    }
    game.update_ground_contacts();
    game.wake_family_update(first, "AutoHealBehavior", 0, 1);
    game.wake_family_update(second, "AutoHealBehavior", 0, 1);
    game.tick = 1;
    game.run_object_updates();
    assert!((game.entities[target].health - 55.0).abs() < f32::EPSILON);
    assert!((game.entities[enemy].health - 50.0).abs() < f32::EPSILON);
    assert!((game.entities[boundary].health - 50.0).abs() < f32::EPSILON);
    assert!((game.entities[airborne].health - 50.0).abs() < f32::EPSILON);
    game.tick = 31;
    game.run_object_updates();
    assert!((game.entities[target].health - 60.0).abs() < f32::EPSILON);
    let benefactor = game.entities[target]
        .maintenance
        .healing_benefactor
        .unwrap();
    assert!([first, second].contains(&benefactor));
    game.destroy_maintenance_object(benefactor);
    game.process_update_destruction();
    game.tick = 61;
    game.run_object_updates();
    assert!((game.entities[target].health - 60.0).abs() < f32::EPSILON);
    game.tick = 91;
    game.run_object_updates();
    assert!((game.entities[target].health - 65.0).abs() < f32::EPSILON);
}

#[test]
fn weapon_damage_uses_native_sphere_rings_and_relationship_filters() {
    let mut game = game();
    let tank_type = game.type_for(0, Kind::Tank).unwrap();
    game.catalog[tank_type].weapon.damage = 80.0;
    game.catalog[tank_type].weapon.area = Some(AreaDamage {
        at_source: false,
        primary_radius: 5.0,
        secondary_radius: 10.0,
        secondary_damage: 20.0,
        affects: 7,
    });
    let source = game.spawn(tank_type, 0, [300.0, 105.0], true);
    let primary = game.spawn(tank_type, 1, [305.0, 105.0], true);
    let ally = game.spawn(tank_type, 0, [317.0, 105.0], true);
    let outside = game.spawn(tank_type, 1, [320.0, 105.0], true);
    game.update_ground_contacts();
    game.deal_bound_weapon_damage(
        source,
        crate::skirmish::WeaponBinding {
            type_index: game.entities[source].type_index,
            weapon_index: 0,
            weapon_slot: game.entities[source].weapon_slot(),
        },
        None,
        [305.0, 105.0, 5.0],
        1.0,
    );
    assert!((game.entities[source].health - 100.0).abs() < f32::EPSILON);
    assert!((game.entities[primary].health - 20.0).abs() < f32::EPSILON);
    assert!((game.entities[ally].health - 80.0).abs() < f32::EPSILON);
    assert!((game.entities[outside].health - 100.0).abs() < f32::EPSILON);
}

#[test]
fn infantry_scatter_detaches_target_and_uses_ground_height() {
    let mut game = game();
    let tank_type = game.type_for(0, Kind::Tank).unwrap();
    let infantry_type = game.type_for(0, Kind::Infantry).unwrap();
    game.catalog[tank_type].weapon.infantry_scatter = 10.0;
    let victim = game.spawn(infantry_type, 1, [305.0, 105.0], true);
    let seed = game.random;
    let (point, tracked) = game.weapon_destination(tank_type, 0, victim);
    assert!(tracked.is_none());
    assert!(point[2].abs() < f32::EPSILON);
    assert!(distance_squared([point[0], point[1]], game.entities[victim].position) <= 100.0);
    assert_ne!(game.random, seed);
    let vehicle = game.spawn(tank_type, 1, [305.0, 105.0], true);
    let seed = game.random;
    let (_, tracked) = game.weapon_destination(tank_type, 0, vehicle);
    assert_eq!(tracked, Some(vehicle));
    assert_eq!(game.random, seed);
}

#[test]
fn two_barrel_clip_keeps_native_between_shot_and_reload_delays() {
    let mut game = game();
    let tank = game.type_for(0, Kind::Tank).unwrap();
    let unit = &mut game.catalog[tank];
    unit.weapon.damage = 1.0;
    unit.weapon.speed = 999_999.0;
    unit.weapon.delay = 0.3;
    unit.weapon.clip_size = 2;
    unit.weapon.reload_seconds = 2.0;
    unit.weapon.motion = Some(WeaponMotion {
        turret_mounts: None,
        launches: std::array::from_fn(|_| {
            vec![LaunchTransform::IDENTITY, LaunchTransform::IDENTITY]
        }),
        damage_thresholds: [0.5, 0.1],
        shots_per_barrel: 1,
        projectile_type: None,
        collide_mask: 0,
        shell_speed_scale: None,
    });
    let source = game.spawn(tank, 0, [305.0, 105.0], true);
    let target = game.spawn(tank, 1, [405.0, 105.0], true);
    game.entities[target].ai.mood.next_check = u64::MAX;
    game.update_visibility();
    game.attack(source, target).unwrap();
    let mut shots = Vec::new();
    for _ in 0..75 {
        game.step();
        for shot in game
            .presentation
            .shots
            .iter()
            .filter(|shot| shot.source == source)
        {
            shots.push((game.tick, shot.barrel));
        }
    }
    // Aim and Fire alternate while the gun is cooling. The nine-frame delay
    // expires on an Aim frame; the sixty-frame reload expires on a Fire frame.
    assert_eq!(shots, [(2, 0), (12, 1), (72, 0)]);
}

#[test]
fn zero_health_admission_preserves_empty_body_defaults_but_rejects_missing_initial_health() {
    let mut game = game();
    game.catalog[0].body_kind = BodyKind::Inactive;
    game.catalog[0].max_health = 0.0;
    game.catalog[0].initial_health = 0.0;
    assert!(validate_catalog(&game.catalog, &game.rules).is_ok());
    game.catalog[0].body_kind = BodyKind::Active;
    // ActiveBodyModuleData defaults both values to zero, as authored by the
    // original statues. Construction does not itself mark ActiveBody dead.
    assert!(validate_catalog(&game.catalog, &game.rules).is_ok());
    let empty_active = game.spawn(0, 0, [300.0; 2], true);
    assert_eq!(
        game.entities[empty_active].health.to_bits(),
        0.0_f32.to_bits()
    );
    assert!(!game.entities[empty_active].is_effectively_dead());
    game.catalog[0].max_health = 100.0;
    assert!(validate_catalog(&game.catalog, &game.rules).is_err());
    game.catalog[0].initial_health = 100.0;
    assert!(validate_catalog(&game.catalog, &game.rules).is_ok());
}
