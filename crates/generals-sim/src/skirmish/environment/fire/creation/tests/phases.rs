use super::*;
use crate::collision_geometry::{Geometry, Shape};
use crate::skirmish::{fire, hazards};

#[test]
fn detonation_radiation_is_absent_at_launch_and_created_once_at_actual_impact() {
    for fire_at_launch in [false, true] {
        let mut game = tests::game();
        game.catalog[6].weapon.hazard = Some(hazard("ImpactRadiation"));
        tests::native_hazard_fixture(&mut game, 6, hazards::Origin::Weapon(0));
        if fire_at_launch {
            game.catalog[6].weapon.firing_hazard = Some(hazard("LaunchRadiation"));
            tests::native_hazard_fixture(&mut game, 6, hazards::Origin::FiringWeapon(0));
        }
        let source = game.spawn(6, 0, [300.0, 300.0], true);
        let projectile = game.spawn(5, 0, [600.0, 500.0], true);
        let binding = WeaponBinding {
            type_index: 6,
            weapon_index: 0,
            weapon_slot: 0,
        };
        let target = game.weapon_target(projectile, None);
        game.fire_owned_weapon_payload(source, binding, 0, target, true);
        assert_eq!(game.hazards.len(), usize::from(fire_at_launch));
        if fire_at_launch {
            let field = &game.hazards[0];
            assert_eq!(
                game.catalog[game.entities[field.object].type_index].name,
                "LaunchRadiation"
            );
            assert_eq!(field.source, source);
            assert_eq!(
                field.position.map(f32::to_bits),
                [300.0_f32, 300.0, 0.0].map(f32::to_bits)
            );
        }
        game.apply_projectile_impact(&impact(source, projectile, binding));
        assert_eq!(game.hazards.len(), usize::from(fire_at_launch) + 1);
        let field = game.hazards.last().unwrap();
        assert_eq!(
            game.catalog[game.entities[field.object].type_index].name,
            "ImpactRadiation"
        );
        assert_eq!(field.source, projectile);
        assert_eq!(
            field.position.map(f32::to_bits),
            [600.0_f32, 500.0, 0.0].map(f32::to_bits)
        );
    }
}

#[test]
fn incendiary_fire_and_detonation_ocl_keep_separate_creation_phases() {
    for fire_at_launch in [false, true] {
        let mut game = tests::game();
        for name in ["LaunchFire", "ImpactFire"] {
            let mut field = tests::fixture_type(Faction::Civilian, Kind::Effect);
            field.name = name.into();
            game.catalog.push(field);
        }
        game.catalog[6].weapon.incendiary = Some(fire::Weapon {
            firing: fire_at_launch.then(|| fire_creation("LaunchFire")),
            impact: Some(fire_creation("ImpactFire")),
            death: None,
            historic: None,
        });
        let source = game.spawn(6, 0, [300.0, 300.0], true);
        let projectile = game.spawn(5, 0, [600.0, 500.0], true);
        let binding = WeaponBinding {
            type_index: 6,
            weapon_index: 0,
            weapon_slot: 0,
        };
        let first = game.entities.len();
        let target = game.weapon_target(projectile, None);
        game.fire_owned_weapon_payload(source, binding, 0, target, true);
        assert_eq!(game.entities.len() - first, usize::from(fire_at_launch));
        if fire_at_launch {
            assert_eq!(
                game.catalog[game.entities[first].type_index].name,
                "LaunchFire"
            );
        }
        game.apply_projectile_impact(&impact(source, projectile, binding));
        assert_eq!(game.entities.len() - first, usize::from(fire_at_launch) + 1);
        assert_eq!(
            game.catalog[game.entities.last().unwrap().type_index].name,
            "ImpactFire"
        );
    }
}

fn impact(source: usize, projectile: usize, binding: WeaponBinding) -> Impact {
    Impact {
        source,
        object: projectile,
        binding,
        owner: 0,
        position: [600.0, 500.0, 0.0],
        facing: 0.0,
        velocity: [0.0; 3],
        bonus: 1.0,
        radius: 1.0,
        inflict_damage: false,
    }
}

fn fire_creation(name: &str) -> fire::Creation {
    fire::Creation {
        names: vec![name.into()],
        count: 1,
        disposition: fire::Disposition::GroundAligned,
    }
}

fn hazard(name: &str) -> hazards::Rules {
    hazards::Rules {
        name: name.into(),
        damage: 2.0,
        radius: 80.0,
        interval: 15,
        airborne_height: 0.64,
        lifetime: 900,
        health: 100.0,
        geometry_radius: 40.0,
        geometry: Geometry {
            shape: Shape::Cylinder,
            major: 40.0,
            minor: 1.0,
            height: 1.0,
            is_small: false,
        },
        core_radius: 10.0,
        core_damage: 200.0,
        death_type: crate::skirmish::DeathType::Poisoned,
        fire_fx: String::new(),
        death_fx: String::new(),
        ambient: String::new(),
    }
}
