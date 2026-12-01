use super::*;
use crate::skirmish::{
    BodyKind, Faction, Kind,
    tests::{fixture_type, game, register_behavior},
};

#[test]
fn reward_creates_two_real_default_team_objects_and_consumes_once_without_charging() {
    let mut game = game();
    game.catalog[6].name = "AmericaTankCrusader".into();
    let mut item = fixture_type(Faction::Civilian, Kind::Crate);
    item.name = "CrusaderCrate".into();
    item.body_kind = BodyKind::Inactive;
    item.initial_health = 0.0;
    item.max_health = 0.0;
    item.behavior.unit_crates.push(Rules {
        unit: game.catalog[6].name.clone(),
        count: 2,
        restrictions: Restrictions {
            required: vec!["VEHICLE".into()],
            forbidden: vec!["PROJECTILE".into()],
            forbid_owner: false,
            building_pickup: false,
            human_only: false,
            science: None,
        },
        allow_multi_pickup: false,
        effect: String::new(),
        sound: "CrateFreeUnit".into(),
    });
    register_behavior(&mut item, "UnitCrateCollide", 0x10);
    let kind = game.catalog.len();
    game.catalog.push(item);
    let collector = game.spawn(6, 0, [300.0, 200.0], true);
    let crate_id = game.spawn(kind, game.neutral_owner(), [300.0, 200.0], true);
    assert!(game.entities[crate_id].crate_present());
    let before = game.entities.len();
    let cash = game.players[0].cash;
    game.object_collide(crate_id, Some(collector));
    assert_eq!(game.entities.len(), before + 2);
    assert_eq!(game.players[0].cash, cash);
    for id in before..game.entities.len() {
        assert_eq!(game.entities[id].owner, 0);
        assert_eq!(game.entities[id].type_index, 6);
        assert_eq!(game.entities[id].producer, None);
        assert_eq!(
            game.team_membership.team_of(id),
            Some(game.team_membership.default_team(0))
        );
        assert!(game.entities[id].position.into_iter().all(f32::is_finite));
    }
    assert!(
        game.presentation
            .object_sounds
            .iter()
            .any(|event| event.name == "CrateFreeUnit" && event.object == collector)
    );
    game.object_collide(crate_id, Some(collector));
    assert_eq!(game.entities.len(), before + 2);
    game.process_update_destruction();
    assert!(!game.entities[crate_id].exists());
    assert!(!game.entities[crate_id].crate_present());
}
