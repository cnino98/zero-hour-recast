use super::*;
use crate::skirmish::DamageType;

#[test]
fn object_weapon_cold_group_keeps_requested_secondary_and_fires_it() {
    let (mut game, actor) = dual_weapons();
    let other = game.spawn(5, 0, [300.0, 190.0], true);
    let target = game.spawn(6, 1, [340.0, 150.0], true);
    assert!(game.entities[actor].ai_idle());
    assert!(game.allocated_weapon(other, 1).is_none());
    assert!(game.can_fire_object_weapon(0, actor, target, 1));
    let health = game.entities[target].health;
    game.group_fire_weapon_at_object(0, &[actor, other], target, 1)
        .unwrap();
    assert_eq!(game.entities[actor].weapon_slot(), 1);
    assert!(matches!(
        game.entities[actor].weapon_set.lock,
        Lock::Temporary
    ));
    for id in [actor, other] {
        assert!(matches!(game.entities[id].ai.order, Order::Attack(id) if id == target));
        assert!(!game.entities[id].last_command_from_ai());
    }
    let mut secondary = false;
    for frame in 0..=30 {
        if frame != 0 {
            game.step();
        }
        for shot in &game.presentation.shots {
            if shot.source == actor {
                assert_eq!(shot.weapon_slot, 1);
                assert_eq!(shot.target, Some(target));
                secondary = true;
            }
        }
        if secondary && game.entities[target].health < health {
            break;
        }
    }
    assert!(secondary, "the requested weapon must actually fire");
    assert!(game.entities[target].health < health);
}

#[test]
fn object_weapon_rejects_requested_zero_damage_even_when_primary_can_attack() {
    let (mut game, actor) = dual_weapons();
    let kind = game.entities[actor].type_index;
    game.catalog[kind].secondary_weapon.as_mut().unwrap().damage = 0.0;
    let target = game.spawn(6, 1, [340.0, 150.0], true);
    assert!(game.player_weapon_ready(0, actor, 1));
    assert!(game.can_fire_object_weapon(0, actor, target, 0));
    assert!(!game.can_fire_object_weapon(0, actor, target, 1));
    assert!(
        game.group_fire_weapon_at_object(0, &[actor], target, 1)
            .is_err()
    );
    assert!(game.entities[actor].ai_idle());
    assert!(matches!(game.entities[actor].weapon_set.lock, Lock::None));
}

#[test]
fn object_weapon_emp_and_actual_capture_reject_stale_commands_without_locks() {
    for capture_actor in [false, true] {
        let (mut game, actor) = dual_weapons();
        let target = game.spawn(6, 1, [340.0, 150.0], true);
        assert!(game.can_fire_object_weapon(0, actor, target, 1));
        if capture_actor {
            game.transfer_maintenance_owner(actor, 1);
            assert_eq!(game.entities[actor].owner, 1);
        } else {
            game.transfer_maintenance_owner(target, 0);
            assert_eq!(game.entities[target].owner, 0);
        }
        assert!(!game.can_fire_object_weapon(0, actor, target, 1));
        assert!(
            game.group_fire_weapon_at_object(0, &[actor], target, 1)
                .is_err()
        );
        assert!(matches!(game.entities[actor].weapon_set.lock, Lock::None));
    }
    let (mut game, actor) = dual_weapons();
    let target = game.spawn(6, 1, [340.0, 150.0], true);
    game.set_emp_disabled_until(actor, game.update_frame().wrapping_add(60));
    assert!(!game.player_weapon_ready(0, actor, 1));
    assert!(!game.can_fire_object_weapon(0, actor, target, 1));
    assert!(
        game.group_fire_weapon_at_object(0, &[actor], target, 1)
            .is_err()
    );
    assert!(game.entities[actor].ai_idle());
    assert!(matches!(game.entities[actor].weapon_set.lock, Lock::None));
}

#[test]
fn object_weapon_preserves_permanent_lock_but_normal_attack_releases_temporary_lock() {
    for permanent in [false, true] {
        let (mut game, actor) = dual_weapons();
        let target = game.spawn(6, 1, [340.0, 150.0], true);
        if permanent {
            game.switch_weapon(actor, 0).unwrap();
        }
        game.group_fire_weapon_at_object(0, &[actor], target, 1)
            .unwrap();
        if permanent {
            assert_eq!(game.entities[actor].weapon_slot(), 0);
            assert!(matches!(
                game.entities[actor].weapon_set.lock,
                Lock::Permanent
            ));
        } else {
            assert_eq!(game.entities[actor].weapon_slot(), 1);
            assert!(matches!(
                game.entities[actor].weapon_set.lock,
                Lock::Temporary
            ));
            game.group_attack_objects(&[actor], target, false).unwrap();
            assert!(matches!(game.entities[actor].weapon_set.lock, Lock::None));
        }
    }
}

#[test]
fn object_weapon_sniper_rejects_a_building_that_the_ordinary_weapon_can_damage() {
    let (mut game, actor) = dual_weapons();
    let kind = game.entities[actor].type_index;
    game.catalog[kind]
        .secondary_weapon
        .as_mut()
        .unwrap()
        .damage_type = DamageType::KillPilot;
    let target = game.spawn(3, 1, [340.0, 150.0], true);
    assert!(game.can_fire_object_weapon(0, actor, target, 0));
    assert!(game.player_weapon_ready(0, actor, 1));
    assert!(!game.can_snipe_vehicle(actor, target));
    assert!(!game.can_fire_object_weapon(0, actor, target, 1));
}
