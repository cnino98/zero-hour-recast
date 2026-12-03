mod phases;

use super::Impact;
use crate::skirmish::{
    Faction, Kind, WeaponBinding,
    object_creation::{List, Object},
    physical_ocl, tests,
};

fn object(name: &str, offset: [f32; 3]) -> Object {
    Object {
        names: vec![name.into()],
        count: 1,
        offset,
        disposition: physical_ocl::LIKE_EXISTING,
        health: [1.0; 2],
        lifetime: [0; 2],
        flags: crate::skirmish::object_creation::PRESERVE_LAYER,
        container: String::new(),
        invulnerable_time: 0,
        force_intensity: 0.0,
        extra_friction: 0.0,
        force_magnitude: [0.0; 2],
        force_pitch: [0.0; 2],
        spin_rate: -1.0,
        formation_distances: [0.0; 3],
        fade_frames: 0,
        fade_sound: String::new(),
    }
}

#[test]
fn diverted_detonation_creates_ordered_objects_from_projectile_owner_and_full_pose() {
    let mut game = tests::game();
    let mut first = tests::fixture_type(Faction::Usa, Kind::Infantry);
    first.name = "FirstImpactChild".into();
    let first_kind = game.catalog.len();
    game.catalog.push(first);
    let mut second = tests::fixture_type(Faction::Usa, Kind::Infantry);
    second.name = "SecondImpactChild".into();
    let second_kind = game.catalog.len();
    game.catalog.push(second);
    let mut launcher = tests::fixture_type(Faction::Usa, Kind::Tank);
    launcher.weapon.detonation_objects = Some(List {
        name: "ImpactObjects".into(),
        objects: vec![
            object("FirstImpactChild", [7.0, 3.0, 2.0]),
            object("SecondImpactChild", [0.0; 3]),
        ],
    });
    let weapon_type = game.catalog.len();
    game.catalog.push(launcher);
    let source = game.spawn(weapon_type, 0, [100.0, 100.0], true);
    let projectile = game.spawn(weapon_type, 1, [350.0, 250.0], true);
    let basis = [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
    game.set_object_transform(projectile, [350.0, 250.0, 40.0], basis);
    let health: Vec<_> = game
        .entities
        .iter()
        .map(|actor| actor.health.to_bits())
        .collect();
    let first_new = game.entities.len();
    game.apply_projectile_impact(&Impact {
        source,
        object: projectile,
        binding: WeaponBinding {
            type_index: weapon_type,
            weapon_index: 0,
            weapon_slot: 0,
        },
        owner: 0,
        position: [350.0, 250.0, 40.0],
        facing: 0.0,
        velocity: [0.0; 3],
        bonus: 1.0,
        radius: 1.0,
        inflict_damage: false,
    });
    assert_eq!(game.entities.len(), first_new + 2);
    for (offset, kind, position) in [
        (0, first_kind, [347.0_f32, 257.0, 42.0]),
        (1, second_kind, [350.0, 250.0, 40.0]),
    ] {
        let id = first_new + offset;
        assert_eq!(game.entities[id].type_index, kind);
        assert_eq!(
            game.entities[id].owner, 1,
            "OCL uses the projectile, not its former launcher owner"
        );
        assert_eq!(game.entities[id].producer, Some(projectile));
        assert_eq!(game.entities[id].layer, game.entities[projectile].layer);
        assert_eq!(
            game.object_position(id).map(f32::to_bits),
            position.map(f32::to_bits)
        );
        assert_eq!(
            game.entities[id]
                .object_basis()
                .map(|row| row.map(f32::to_bits)),
            basis.map(|row| row.map(f32::to_bits))
        );
    }
    assert_eq!(
        game.entities[..first_new]
            .iter()
            .map(|actor| actor.health.to_bits())
            .collect::<Vec<_>>(),
        health
    );
    assert!(
        game.fire_history.is_empty(),
        "diverted missiles also suppress historic damage"
    );
}

#[test]
fn detonation_catalog_validation_requires_every_object_and_container() {
    let mut launcher = tests::fixture_type(Faction::Usa, Kind::Tank);
    let mut nugget = object("Payload", [0.0; 3]);
    nugget.container = "Carrier".into();
    launcher.weapon.detonation_objects = Some(List {
        name: "PayloadList".into(),
        objects: vec![nugget],
    });
    let mut payload = tests::fixture_type(Faction::Usa, Kind::Infantry);
    payload.name = "Payload".into();
    let mut catalog = vec![payload];
    assert!(crate::skirmish::object_creation::validate_weapon_lists(&launcher, &catalog).is_err());
    let mut carrier = tests::fixture_type(Faction::Usa, Kind::Vehicle);
    carrier.name = "Carrier".into();
    catalog.push(carrier);
    assert!(crate::skirmish::object_creation::validate_weapon_lists(&launcher, &catalog).is_ok());
    catalog.remove(0);
    assert!(crate::skirmish::object_creation::validate_weapon_lists(&launcher, &catalog).is_err());
}
