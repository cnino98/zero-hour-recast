//! Rank, science and special-power scenarios.
use super::*;

#[test]
fn kills_award_source_rank_thresholds_once_but_not_for_unfinished_or_friendly_objects() {
    let mut game = progression_game();
    assert_eq!(game.players[0].science_points, 1);
    assert!(!game.can_purchase_science(0, "Repair1"));
    promote_player(&mut game);
    assert_eq!(game.players[0].skill_points, 1600);
    assert_eq!(game.players[0].science_points, 3);
    assert!((game.rank_progress(0) - 0.1).abs() < 0.000_01);
    let infantry = game.type_for(1, Kind::Infantry).unwrap();
    let unfinished = game.spawn(infantry, 1, [450.0, 100.0], false);
    weapon_kill(&mut game, 1, unfinished);
    let friendly = game.spawn(infantry, 0, [450.0, 100.0], true);
    weapon_kill(&mut game, 1, friendly);
    assert_eq!(game.players[0].skill_points, 1600);
    for _ in 0..8 {
        let victim = game.spawn(infantry, 1, [450.0, 100.0], true);
        weapon_kill(&mut game, 1, victim);
        weapon_kill(&mut game, 1, victim);
    }
    assert_eq!(game.players[0].skill_points, 5000);
    assert_eq!(game.players[0].rank, 5);
    assert_eq!(game.players[0].science_points, 7);
    game.reset(Faction::Gla, Faction::Gla).unwrap();
    assert_eq!(game.players[0].rank, 1);
    assert_eq!(game.players[0].science_points, 1);
}

#[test]
fn science_purchase_and_cash_hack_preserve_prerequisites_and_shared_recharge() {
    let mut game = progression_game();
    promote_player(&mut game);
    assert!(!game.can_purchase_science(0, "Hack2"));
    game.purchase_science(0, "Hack1").unwrap();
    assert!(game.purchase_science(0, "Hack1").is_err());
    let supply = game.type_for(1, Kind::SupplyCenter).unwrap();
    let target = game.spawn(supply, 1, [450.0, 100.0], true);
    assert!(game.cast_power(0, "Hack", PowerTarget::Object(2)).is_err());
    assert!(game.can_use_power(0, "Hack"));
    let own_cash = game.players[0].cash;
    let enemy_cash = game.players[1].cash;
    game.cast_power(0, "Hack", PowerTarget::Object(target))
        .unwrap();
    assert_eq!(game.players[0].cash, own_cash + 1000);
    assert_eq!(game.players[1].cash, enemy_cash - 1000);
    assert_eq!(game.power_cooldown_remaining(0, "Hack"), 7200);
    game.purchase_science(0, "Hack2").unwrap();
    let replacement = game.spawn(0, 0, [100.0, 100.0], true);
    assert!(!game.can_use_power(replacement, "Hack"));
    assert_eq!(game.power_cooldown_remaining(replacement, "Hack"), 7200);
    for _ in 0..7200 {
        game.step();
    }
    assert!(game.can_use_power(replacement, "Hack"));
    game.players[1].cash = 1234;
    game.cast_power(replacement, "Hack", PowerTarget::Object(target))
        .unwrap();
    assert_eq!(game.players[1].cash, 0);
    assert_eq!(game.players[0].cash, own_cash + 2234);
}

#[test]
fn bounty_uses_source_percent_ceiling_and_persists_when_command_center_dies() {
    let mut game = progression_game();
    promote_player(&mut game);
    game.purchase_science(0, "Bounty1").unwrap();
    let infantry = game.type_for(1, Kind::Infantry).unwrap();
    game.catalog[infantry].cost = 601;
    let victim = game.spawn(infantry, 1, [450.0, 100.0], true);
    let cash = game.players[0].cash;
    weapon_kill(&mut game, 1, victim);
    assert_eq!(game.players[0].cash, cash + 31);
    game.purchase_science(0, "Bounty2").unwrap();
    game.entities[0].health = 0.0;
    // Another owned building keeps the match alive after the source module dies.
    game.spawn(
        game.type_for(0, Kind::Barracks).unwrap(),
        0,
        [100.0, 100.0],
        true,
    );
    let victim = game.spawn(infantry, 1, [450.0, 100.0], true);
    weapon_kill(&mut game, 1, victim);
    assert_eq!(game.players[0].cash, cash + 31 + 121);
}

#[test]
fn emergency_repair_is_a_delayed_owner_vehicle_burst_with_source_radius_and_health_cap() {
    let mut game = progression_game();
    promote_player(&mut game);
    game.purchase_science(0, "Repair1").unwrap();
    let tank = game.type_for(0, Kind::Tank).unwrap();
    game.catalog[tank].max_health = 500.0;
    let inside = game.spawn(tank, 0, [300.0, 100.0], true);
    let boundary = game.spawn(tank, 0, [400.0, 100.0], true);
    let outside = game.spawn(tank, 0, [400.1, 100.0], true);
    let enemy = game.spawn(tank, 1, [300.0, 100.0], true);
    let infantry = game.spawn(
        game.type_for(0, Kind::Infantry).unwrap(),
        0,
        [300.0, 100.0],
        true,
    );
    game.entities[infantry].health = 50.0;
    game.entities[boundary].health = 450.0;
    game.cast_power(0, "Repair", PowerTarget::Position([300.0, 100.0]))
        .unwrap();
    assert!((game.entities[inside].health - 100.0).abs() < f32::EPSILON);
    game.step();
    assert!((game.entities[inside].health - 200.0).abs() < f32::EPSILON);
    assert!((game.entities[boundary].health - 500.0).abs() < f32::EPSILON);
    assert!((game.entities[outside].health - 100.0).abs() < f32::EPSILON);
    assert!((game.entities[enemy].health - 100.0).abs() < f32::EPSILON);
    assert!((game.entities[infantry].health - 50.0).abs() < f32::EPSILON);
    game.step();
    assert!((game.entities[inside].health - 200.0).abs() < f32::EPSILON);
}

#[test]
fn a_repair_burst_on_full_health_does_not_block_a_later_benefactor_after_damage() {
    let mut game = progression_game();
    // Separate allied marker emitters can overlap in the original. This fixture
    // has two source-shaped module templates to exercise their shared heal lock.
    let mut rules = game.progression.take().unwrap();
    rules.powers.push(PowerDefinition {
        name: "SecondRepair".to_owned(),
        required_science: "Repair1".to_owned(),
        reload_frames: 7200,
        effect: PowerEffect::EmergencyRepair {
            burst: RepairBurst {
                amount: 100.0,
                radius: 100.0,
                delay_frames: 1,
            },
            upgrades: Vec::new(),
        },
    });
    game.catalog[0]
        .progression
        .powers
        .push("SecondRepair".to_owned());
    game.configure_progression(rules).unwrap();
    promote_player(&mut game);
    game.purchase_science(0, "Repair1").unwrap();
    let tank = game.type_for(0, Kind::Tank).unwrap();
    let target = game.spawn(tank, 0, [300.0, 100.0], true);
    game.cast_power(0, "Repair", PowerTarget::Position([300.0, 100.0]))
        .unwrap();
    game.step();
    weapon_hit(&mut game, 3, target, 50.0);
    game.cast_power(0, "SecondRepair", PowerTarget::Position([300.0, 100.0]))
        .unwrap();
    game.step();
    assert!((game.entities[target].health - 100.0).abs() < f32::EPSILON);
}

#[test]
fn prerequisites_require_each_row_but_accept_object_alternatives() {
    let mut game = progression_game();
    let tank = game.type_for(0, Kind::Tank).unwrap();
    let factory_type = game.type_for(0, Kind::Factory).unwrap();
    game.catalog[factory_type].name = "Factory".to_owned();
    game.catalog[tank].build_rules.objects =
        vec![vec!["AbsentAlternative".to_owned(), "Factory".to_owned()]];
    game.catalog[tank].name = "Tank".into();
    game.catalog[factory_type].buildable_objects = vec!["Tank".into()];
    game.catalog[tank].build_rules.sciences = vec!["Bounty1".to_owned()];
    let factory = game.spawn(factory_type, 0, [305.0, 205.0], false);
    assert!(!game.prerequisites_met(0, tank));
    game.entities[factory].build_progress = 1.0;
    game.entities[factory].health = 1000.0;
    let cash = game.players[0].cash;
    assert!(game.train(factory, tank).is_err());
    assert_eq!(game.players[0].cash, cash);
    promote_player(&mut game);
    game.purchase_science(0, "Bounty1").unwrap();
    assert!(game.prerequisites_met(0, tank));
    game.train(factory, tank).unwrap();
    game.catalog[tank]
        .build_rules
        .objects
        .push(vec!["MissingTech".to_owned()]);
    assert!(!game.prerequisites_met(0, tank));
}

#[test]
fn emergency_repair_includes_allied_vehicles_but_excludes_neutral_objects() {
    let mut game = progression_game();
    promote_player(&mut game);
    game.slots[0].team = Some(0);
    game.slots[1].team = Some(0);
    game.purchase_science(0, "Repair1").unwrap();
    let tank = game.type_for(0, Kind::Tank).unwrap();
    game.catalog[tank].max_health = 500.0;
    let ally = game.spawn(tank, 1, [300.0, 100.0], true);
    let neutral = game.spawn(tank, game.neutral_owner(), [300.0, 100.0], true);
    game.cast_power(0, "Repair", PowerTarget::Position([300.0, 100.0]))
        .unwrap();
    game.step();
    assert_eq!(game.entities[ally].health.to_bits(), 200.0_f32.to_bits());
    assert_eq!(game.entities[neutral].health.to_bits(), 100.0_f32.to_bits());
}
