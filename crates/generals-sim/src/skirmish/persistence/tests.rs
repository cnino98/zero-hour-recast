use super::*;
use crate::skirmish::{Kind, tests::game};

fn key(game: &Skirmish) -> Identity {
    identity(game, [11; 32], [22; 32], [93; 32]).unwrap()
}

#[test]
fn arbitrary_combat_queue_fog_and_path_snapshot_continues_bit_exactly() {
    let mut original = game();
    let infantry = original.type_for(0, Kind::Infantry).unwrap();
    let a = original.spawn(infantry, 0, [350.0, 250.0], true);
    let b = original.spawn(infantry, 1, [450.0, 250.0], true);
    let factory = original.spawn(
        original.type_for(0, Kind::Factory).unwrap(),
        0,
        [240.0, 240.0],
        true,
    );
    let tank = original.type_for(0, Kind::Tank).unwrap();
    original.train(factory, tank).unwrap();
    original.attack(a, b).unwrap();
    let builder = original
        .entities
        .iter()
        .position(|actor| {
            actor.owner == 0 && original.catalog[actor.type_index].kind == Kind::Builder
        })
        .unwrap();
    original.move_to(builder, [600.0, 350.0]).unwrap();
    for _ in 0..37 {
        original.step();
    }
    let identity = key(&original);
    let bytes = encode(&original, &identity).unwrap();
    let mut restored = restore(&bytes, game(), &identity).unwrap();
    assert_eq!(bytes, encode(&restored, &identity).unwrap());
    assert_eq!(original.random, restored.random);
    assert!(!restored.entities[factory].queue.is_empty());
    for _ in 0..240 {
        original.step();
        restored.step();
        assert_eq!(
            digest(&original).unwrap(),
            digest(&restored).unwrap(),
            "frame {}",
            original.tick
        );
    }
    assert_eq!(
        encode(&original, &identity).unwrap(),
        encode(&restored, &identity).unwrap()
    );
}

#[test]
fn corrupt_truncated_trailing_incompatible_and_invalid_references_are_rejected() {
    let original = game();
    let identity = key(&original);
    let bytes = encode(&original, &identity).unwrap();
    for length in [0, 7, 20, 51, bytes.len() - 1] {
        assert!(restore(&bytes[..length], game(), &identity).is_err());
    }
    let mut corrupted = bytes.clone();
    *corrupted.last_mut().unwrap() ^= 1;
    assert!(restore(&corrupted, game(), &identity).is_err());
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert!(restore(&trailing, game(), &identity).is_err());
    let mut changed = identity.clone();
    changed.map[0] ^= 1;
    assert!(restore(&bytes, game(), &changed).is_err());
    let mut bad = game();
    bad.entities[0].type_index = usize::MAX;
    let bad_bytes = encode(&bad, &identity).unwrap();
    assert!(restore(&bad_bytes, game(), &identity).is_err());
    let mut bad = game();
    bad.entities[0].owner = bad.players.len();
    assert!(restore(&encode(&bad, &identity).unwrap(), game(), &identity).is_err());
}

#[test]
fn snapshot_rejects_supply_registrations_outside_the_object_table() {
    for center in [false, true] {
        let mut original = game();
        let identity = key(&original);
        let missing = original.entities.len();
        let registrations = if center {
            &mut original.players[0].supply_centers
        } else {
            &mut original.players[1].supply_warehouses
        };
        registrations.push(missing);
        let bytes = encode(&original, &identity).unwrap();
        let error = restore(&bytes, game(), &identity).err().unwrap();
        assert_eq!(
            error.to_string(),
            "Invalid saved supply registration object"
        );
    }
}

#[test]
fn snapshot_retains_destroyed_supply_registrations_until_the_native_search() {
    let mut original = game();
    let center = original.spawn(
        original.type_for(0, Kind::SupplyCenter).unwrap(),
        0,
        [350.0, 250.0],
        true,
    );
    original.native_build_complete(center);
    let warehouse = original.supplies[0].object;
    for object in [center, warehouse] {
        original.destroy_maintenance_object(object);
    }
    original.process_update_destruction();
    assert!(original.players[0].supply_centers.contains(&center));
    assert!(original.players[0].supply_warehouses.contains(&warehouse));
    let identity = key(&original);
    let bytes = encode(&original, &identity).unwrap();
    let mut restored = restore(&bytes, game(), &identity).unwrap();
    assert_eq!(bytes, encode(&restored, &identity).unwrap());
    restored.entities[1].cargo = 1;
    assert_eq!(restored.closest_supply_center(1), None);
    assert!(!restored.players[0].supply_centers.contains(&center));
    restored.entities[1].cargo = 0;
    let _ = restored.best_supply(1);
    assert!(!restored.players[0].supply_warehouses.contains(&warehouse));
    assert!(restored.players[1].supply_centers.contains(&center));
    assert!(restored.players[1].supply_warehouses.contains(&warehouse));
}

#[test]
fn previous_state_layout_metadata_remains_readable_but_restore_rejects_its_version() {
    let original = game();
    let identity = key(&original);
    let mut bytes = encode(&original, &identity).unwrap();
    assert_eq!(inspect_version(&bytes).unwrap(), 2);
    bytes[8..12].copy_from_slice(&1_u32.to_le_bytes());
    assert_eq!(inspect_version(&bytes).unwrap(), 1);
    assert_eq!(inspect(&bytes).unwrap().frame, original.tick);
    let error = restore(&bytes, game(), &identity)
        .err()
        .unwrap()
        .to_string();
    assert_eq!(error, "Unsupported save version 1");
    bytes[8..12].copy_from_slice(&99_u32.to_le_bytes());
    assert!(inspect(&bytes).is_err());
}

#[test]
fn saves_reject_open_frames_and_rule_drift() {
    let mut original = game();
    let identity = key(&original);
    assert!(original.begin_step());
    assert!(encode(&original, &identity).is_err());
    original.finish_step();
    original.catalog[0].cost += 1;
    assert!(encode(&original, &identity).is_err());
}

#[test]
fn logic_digest_ignores_client_consumption_but_detects_rng_and_pending_work() {
    let mut original = game();
    let before = digest(&original).unwrap();
    original
        .presentation
        .bike_selection_events
        .push(crate::skirmish::combat_bike::Selection {
            from: 0,
            to: 1,
            dismount: false,
        });
    original.entities[0].drawable.hidden_by_stealth = true;
    assert_eq!(before, digest(&original).unwrap());
    original.random[2] ^= 1;
    assert_ne!(before, digest(&original).unwrap());
}

#[test]
fn mounted_map_layout_is_external_identity_bound_and_retained_for_restart() {
    const MARKER: &str = "Mounted-only original map template ordering";
    let fixture = || {
        let mut game = game();
        game.layout
            .map_template_order
            .push(crate::skirmish::map_scripts::TemplateDefinition {
                name: MARKER.into(),
                dozer: false,
                harvester: false,
            });
        game
    };
    let mut original = fixture();
    for _ in 0..17 {
        original.step();
    }
    let identity = key(&original);
    let bytes = encode(&original, &identity).unwrap();
    assert!(
        !bytes
            .windows(MARKER.len())
            .any(|part| part == MARKER.as_bytes())
    );
    let mut restored = restore(&bytes, fixture(), &identity).unwrap();
    assert_eq!(
        restored.layout.map_template_order.last().unwrap().name,
        MARKER
    );
    for _ in 0..30 {
        original.step();
        restored.step();
        assert_eq!(digest(&original).unwrap(), digest(&restored).unwrap());
    }
    original
        .reset_slots(original.original_lobby_slots.clone())
        .unwrap();
    restored
        .reset_slots(restored.original_lobby_slots.clone())
        .unwrap();
    assert_eq!(digest(&original).unwrap(), digest(&restored).unwrap());
    for altered in 0..3 {
        let mut changed = fixture();
        match altered {
            0 => changed.layout.supplies[0] = usize::MAX,
            1 => changed.layout.starts[0].position[0] += 1.0,
            _ => changed.layout.partition_cell_size = f32::NAN,
        }
        assert!(encode(&changed, &identity).is_err());
        assert!(restore(&bytes, changed, &identity).is_err());
    }
}
