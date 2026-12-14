use super::*;
use crate::skirmish::{Kind, map_scripts::SideDefinition};

fn sparse_slots() -> Vec<PlayerSlot> {
    (0..8)
        .map(|owner| PlayerSlot {
            faction: Some(Faction::Gla),
            occupied: owner == 0 || owner == 7,
            difficulty: (owner == 0 || owner == 7).then_some(OpponentDifficulty::Hard),
            team: Some(2),
            start: match owner {
                0 => Some(1),
                7 => Some(0),
                _ => None,
            },
            color: Some(owner),
        })
        .collect()
}

fn assert_neutral_warehouses(game: &Skirmish, neutral: usize) {
    assert_eq!(game.layout.neutral_objects.len(), 2);
    assert_eq!(game.supplies.len(), 2);
    for record in &game.layout.neutral_objects {
        let (id, actor) = game
            .entities
            .iter()
            .enumerate()
            .find(|(_, actor)| game.catalog[actor.type_index].name == record.name)
            .unwrap();
        assert_eq!(actor.owner, neutral);
        assert_eq!(
            actor.position.map(f32::to_bits),
            [record.position[0], record.position[1]].map(f32::to_bits)
        );
        assert!(game.supplies.iter().any(|supply| supply.object == id));
    }
}

#[test]
fn sparse_slots_keep_original_owners_starts_teams_and_neutral_across_resets() {
    let mut game = crate::skirmish::tests::game();
    game.layout.map_sides.push(SideDefinition {
        color: None,
        name: "PlyrCivilian".into(),
        faction: "FactionCivilian".into(),
        human: false,
        gatherers: [0; 3],
        template_money: 700,
        start_money: 20,
        allies: Vec::new(),
        enemies: Vec::new(),
    });
    let legacy = game.slots.clone();
    let sparse = sparse_slots();
    for _ in 0..2 {
        game.reset_slots(sparse.clone()).unwrap();
        assert_eq!(game.layout.starts.len(), 2);
        assert_eq!(game.slots.len(), 8);
        assert_eq!(game.neutral_owner(), 8);
        assert_eq!(game.players.len(), 10);
        assert_eq!(
            game.placed_map_team("teamplayer7"),
            (7, "teamplayer7".into())
        );
        assert_eq!(
            game.placed_map_team("teamPlyrCivilian"),
            (9, "teamPlyrCivilian".into())
        );
        assert_eq!(game.players[8].cash, 0);
        assert_eq!(game.players[9].cash, 720);
        assert_eq!(game.observer_viewer(), 10);
        assert!(game.computer_player(0) && game.computer_player(7));
        assert!(game.allied(0, 7));
        assert!(!game.enemies(0, 7));
        for owner in 0..8 {
            assert_eq!(game.player_active(owner), owner == 0 || owner == 7);
        }
        for (owner, start) in [(0, 1), (7, 0)] {
            let center = game
                .entities
                .iter()
                .find(|actor| {
                    actor.owner == owner
                        && game.catalog[actor.type_index].kind == Kind::CommandCenter
                })
                .unwrap();
            assert_eq!(
                center.position.map(f32::to_bits),
                game.layout.starts[start].position.map(f32::to_bits)
            );
            assert_eq!(game.player_colors[owner], Some(owner));
            assert_eq!(game.start_positions[owner], Some(start));
        }
        let mut owners = game
            .entities
            .iter()
            .map(|actor| actor.owner)
            .collect::<Vec<_>>();
        owners.sort_unstable();
        assert_eq!(owners, [0, 0, 7, 7, 8, 8]);
        assert_neutral_warehouses(&game, 8);
    }
    game.reset_slots(legacy).unwrap();
    assert_eq!(game.neutral_owner(), 2);
    assert_eq!(
        game.placed_map_team("teamPlyrCivilian"),
        (3, "teamPlyrCivilian".into())
    );
    assert_eq!(game.players.len(), 4);
    assert_eq!(game.players[3].cash, 720);
    assert_neutral_warehouses(&game, 2);
    assert!(!game.computer_player(0));
    assert!(game.player_active(0) && game.player_active(1));
}

#[test]
fn over_capacity_sparse_reset_rejects_without_retiring_the_live_match() {
    let mut game = crate::skirmish::tests::game();
    let before = game
        .entities
        .iter()
        .map(|actor| {
            (
                actor.owner,
                actor.type_index,
                actor.position.map(f32::to_bits),
            )
        })
        .collect::<Vec<_>>();
    let mut sparse = sparse_slots();
    sparse[4].occupied = true;
    assert_eq!(
        game.reset_slots(sparse).err(),
        Some("Player slots do not match map capacity")
    );
    assert_eq!(game.slots.len(), 2);
    assert_eq!(game.neutral_owner(), 2);
    assert_eq!(
        game.entities
            .iter()
            .map(|actor| (
                actor.owner,
                actor.type_index,
                actor.position.map(f32::to_bits)
            ))
            .collect::<Vec<_>>(),
        before
    );
}

#[test]
fn trailing_lobby_choices_preserve_eight_civilian_admission_and_restart_rng() {
    let mut game = crate::skirmish::tests::game();
    game.layout.map_sides = (0..8)
        .map(|index| SideDefinition {
            color: None,
            name: format!("Civilian{index}"),
            faction: "FactionCivilian".into(),
            human: false,
            gatherers: [0; 3],
            template_money: 700,
            start_money: 20,
            allies: Vec::new(),
            enemies: Vec::new(),
        })
        .collect();
    let mut choices = sparse_slots();
    for (owner, slot) in choices.iter_mut().enumerate() {
        slot.occupied = owner < 2;
        slot.start = None;
        slot.color = (owner >= 2).then_some(owner);
        slot.difficulty = (owner < 2).then_some(OpponentDifficulty::Hard);
    }
    game.reset_slots(choices).unwrap();
    assert_eq!(game.original_lobby_slots().len(), 8);
    assert_eq!(game.original_lobby_slots()[7].color, Some(7));
    assert_eq!(game.slots.len(), 2);
    assert_eq!(game.neutral_owner(), 2);
    assert_eq!(game.players.len(), 11);
    assert_eq!(
        game.placed_map_team("teamCivilian7"),
        (10, "teamCivilian7".into())
    );
    let mut colors = game.player_colors.clone();
    colors.sort_unstable();
    assert_eq!(colors, [Some(0), Some(1)]);
    let random = game.random;
    let starts = game.start_positions.clone();
    let colors = game.player_colors.clone();
    game.reset_slots(game.original_lobby_slots().to_vec())
        .unwrap();
    assert_eq!(game.players.len(), 11);
    assert_eq!(game.random, random);
    assert_eq!(game.start_positions, starts);
    assert_eq!(game.player_colors, colors);
    assert_eq!(game.original_lobby_slots()[7].color, Some(7));
}

#[test]
fn short_lobby_vector_keeps_the_existing_map_owner_span() {
    let mut game = crate::skirmish::tests::game();
    let choices = game.slots.clone();
    for position in [
        [100.0, 100.0],
        [200.0, 100.0],
        [300.0, 100.0],
        [400.0, 100.0],
        [500.0, 100.0],
        [600.0, 100.0],
    ] {
        game.layout.starts.push(crate::skirmish::PlayerStart {
            position,
            rally: None,
        });
    }
    game.reset_slots(choices).unwrap();
    assert_eq!(game.original_lobby_slots().len(), 2);
    assert_eq!(game.slots.len(), 8);
    assert_eq!(game.neutral_owner(), 8);
    assert_eq!(game.players.len(), 9);
    assert_eq!(game.player_colors.len(), 8);
    assert_eq!(game.start_positions.len(), 9);
    assert!(game.slots[2..].iter().all(|slot| !slot.occupied));
    assert!(game.start_positions[2..].iter().all(Option::is_none));
}
