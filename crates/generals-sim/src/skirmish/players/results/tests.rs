use crate::skirmish::{DeathType, Kind, PlayerSlot, PlayerStart, Skirmish, containment};

fn allied_transport(damage: f32) -> (Skirmish, usize) {
    let (mut game, carrier) = containment::tests::setup(0.0, damage);
    let template = game.entities[carrier].type_index;
    game.layout.starts.push(PlayerStart {
        position: [140.0, 460.0],
        rally: None,
    });
    let slots = (0..3)
        .map(|owner| PlayerSlot {
            faction: Some(crate::skirmish::Faction::Gla),
            occupied: true,
            difficulty: None,
            team: Some(u8::from(owner >= 2)),
            start: Some(owner),
            color: Some(owner),
        })
        .collect();
    game.reset_slots(slots).unwrap();
    let carrier = game.spawn(template, 0, [355.0, 255.0], true);
    (game, carrier)
}

fn eliminate_buildings(game: &mut Skirmish, owner: usize) {
    for actor in &mut game.entities {
        if actor.owner == owner && game.catalog[actor.type_index].scoring.victory {
            actor.health = 0.0;
        }
    }
    game.update_victory();
}

fn allied_garrison() -> (Skirmish, usize) {
    let (mut game, carrier) = allied_transport(1.0);
    let template = game.entities[carrier].type_index;
    game.catalog[template].kind = Kind::Barracks;
    game.catalog[template].kind_of = vec!["STRUCTURE".into()];
    game.catalog[template].contain.as_mut().unwrap().garrison = Some(containment::GarrisonRules {
        allow_enemies: false,
        allow_neutral: true,
        immune_to_clear: false,
        heal_frames: None,
        stations: None,
    });
    let carrier = containment::tests::respawn_contain_family(&mut game, carrier, "GarrisonContain");
    (game, carrier)
}

fn enter(game: &mut Skirmish, rider: usize, carrier: usize) {
    // OpenContain::update clears the prior entrant's per-frame player mask.
    // Different allied owners issue their commands in successive native frames.
    game.step();
    assert!(game.can_enter(rider, carrier));
    game.enter(rider, carrier).unwrap();
    for _ in 0..120 {
        if game.entities[rider].contained_by() == Some(carrier) {
            return;
        }
        game.step();
    }
    assert_eq!(game.entities[rider].contained_by(), Some(carrier));
}

#[test]
fn defeat_evacuates_allied_garrison_passengers_before_death_but_kills_own_units() {
    // GarrisonContain admits allied owners; TransportContain requires the same owner.
    let (mut game, carrier) = allied_garrison();
    let own = game.spawn(5, 0, [355.0, 255.0], true);
    let ally = game.spawn(5, 1, [355.0, 255.0], true);
    let health = game.entities[ally].health;
    enter(&mut game, own, carrier);
    enter(&mut game, ally, carrier);
    assert_eq!(game.passengers(carrier), &[own, ally]);
    assert_eq!(game.entities[carrier].owner, 0);
    eliminate_buildings(&mut game, 0);
    assert!(game.defeated[0]);
    assert!(!game.defeated[1]);
    assert!(game.ended_at.is_none());
    assert!(!game.entities[carrier].alive());
    assert!(!game.entities[own].alive());
    assert!(game.entities[ally].alive());
    assert_eq!(game.entities[ally].health.to_bits(), health.to_bits());
    assert_eq!(game.entities[ally].contained_by(), None);
    assert!(!game.entities[ally].masked());
    assert_eq!(game.players[0].statistics.units_lost, 0);
    assert_eq!(game.players[1].statistics.units_lost, 0);
}

#[test]
fn ordinary_transport_death_still_applies_passenger_damage() {
    let (mut game, carrier) = allied_transport(1.0);
    let ally = game.spawn(5, 1, [355.0, 255.0], true);
    assert!(!game.can_enter(ally, carrier));
    let own = game.spawn(5, 0, [355.0, 255.0], true);
    enter(&mut game, own, carrier);
    game.kill_object(carrier, DeathType::Normal);
    assert!(!game.entities[own].alive());
    assert!(game.entities[ally].alive());
    assert!(!game.defeated[0]);
}

#[test]
fn ordinary_garrison_death_kills_the_same_admitted_allied_occupant() {
    let (mut game, carrier) = allied_garrison();
    let own = game.spawn(5, 0, [355.0, 255.0], true);
    let ally = game.spawn(5, 1, [355.0, 255.0], true);
    enter(&mut game, own, carrier);
    enter(&mut game, ally, carrier);
    assert_eq!(game.entities[carrier].owner, 0);
    game.kill_object(carrier, DeathType::Normal);
    assert!(!game.entities[own].alive());
    assert!(!game.entities[ally].alive());
    assert!(!game.defeated[0]);
}

#[test]
fn defeat_evacuates_captured_civilian_garrison_before_collecting_objects_to_kill() {
    let (mut game, carrier) = allied_transport(1.0);
    let template = game.entities[carrier].type_index;
    game.catalog[template].kind = Kind::Barracks;
    game.catalog[template].kind_of = vec!["STRUCTURE".into()];
    let rules = game.catalog[template].contain.as_mut().unwrap();
    rules.garrison = Some(containment::GarrisonRules {
        allow_enemies: false,
        allow_neutral: true,
        immune_to_clear: false,
        heal_frames: None,
        stations: None,
    });
    game.transfer_maintenance_owner(carrier, game.neutral_owner());
    let carrier = containment::tests::respawn_contain_family(&mut game, carrier, "GarrisonContain");
    let own = game.spawn(5, 0, [355.0, 255.0], true);
    game.board(own, carrier);
    assert_eq!(game.entities[carrier].owner, 0);
    assert_eq!(game.entities[own].contained_by(), Some(carrier));
    let health = game.entities[carrier].health;
    eliminate_buildings(&mut game, 0);
    assert!(game.defeated[0]);
    assert!(game.entities[carrier].alive());
    assert_eq!(game.entities[carrier].health.to_bits(), health.to_bits());
    assert_eq!(game.entities[carrier].owner, game.neutral_owner());
    assert!(game.passengers(carrier).is_empty());
    assert!(!game.entities[own].alive());
    assert_eq!(game.entities[own].contained_by(), None);
}

#[test]
fn defeat_death_weapon_does_not_repeat_a_later_team_members_death_callbacks() {
    use crate::skirmish::{AreaDamage, DamageType, WeaponRules, death_weapons, tests};

    let mut game = tests::game();
    let unit = &mut game.catalog[5];
    unit.behavior.death_weapons.push(death_weapons::Rules {
        weapon: Some(WeaponRules {
            name: "DefeatChain".into(),
            damage: 10_000.0,
            damage_type: DamageType::Explosion,
            death_type: DeathType::Exploded,
            area: Some(AreaDamage {
                at_source: true,
                primary_radius: 20.0,
                secondary_radius: 0.0,
                secondary_damage: 0.0,
                affects: 15,
            }),
            ..WeaponRules::unarmed()
        }),
        veterancy_mask: 15,
        exempt_status: 0,
        required_status: 0,
        removals: Vec::new(),
        upgrade_fx: String::new(),
        death_mask: u32::MAX,
        starts_active: true,
        triggers: Vec::new(),
        conflicts: Vec::new(),
        requires_all: false,
    });
    tests::register_behavior(unit, "FireWeaponWhenDeadBehavior", 0x82);
    unit.behavior.death_fx.push(tests::death_fx("DefeatDeath"));
    tests::register_behavior(unit, "FXListDie", 0x82);
    let later = game.spawn(5, 0, [350.0, 250.0], true);
    let first = game.spawn(5, 0, [355.0, 250.0], true);
    // Radius damage queries the native partition, populated by the normal frame.
    game.step();
    assert!(
        game.partition
            .fastest_range_objects([355.0, 250.0], 20.0)
            .contains(&later)
    );
    let team = game.team_membership.team_of(first).unwrap();
    assert_eq!(
        &game.team_membership.team_objects(team)[..2],
        &[first, later]
    );
    eliminate_buildings(&mut game, 0);
    assert!(!game.entities[first].alive());
    assert!(!game.entities[later].alive());
    assert!(matches!(
        game.entities[later].damage_state.death_type,
        DeathType::Exploded
    ));
    assert_eq!(
        game.presentation
            .object_fx_events
            .iter()
            .filter(|event| event.effect == "DefeatDeath")
            .count(),
        2
    );
}
