//! Before-extraction algorithms retained only as a comparison oracle.
use super::*;
use crate::skirmish::{PlayerStart, Skirmish};

impl Skirmish {
    fn previous_assign_factions_and_colors(&mut self) -> Vec<Faction> {
        self.player_colors = self.slots.iter().map(|slot| slot.color).collect();
        // checkForDuplicateColors: reverse slot order preserves the first owner.
        for owner in (0..self.slots.len()).rev() {
            if !self.slots[owner].occupied {
                continue;
            }
            if let Some(color) = self.player_colors[owner] {
                self.player_colors[owner] = None;
                if !self.player_colors.contains(&Some(color)) {
                    self.player_colors[owner] = Some(color);
                }
            }
        }
        // populateRandomSideAndColor interleaves side and color resolution per
        // occupied slot. The discarded draws use the ORIGINAL base seed.
        let color_maximum = self.progression.as_ref().map_or(7, |rules| {
            u32::try_from(rules.multiplayer_colors.len() - 1)
                .expect("validated source player palette")
        });
        let mut factions = Vec::with_capacity(self.slots.len());
        for owner in 0..self.slots.len() {
            let selected = self.slots[owner].faction;
            if !self.slots[owner].occupied {
                factions.push(selected.unwrap_or(Faction::Civilian));
                continue;
            }
            let faction = selected.unwrap_or_else(|| {
                for _ in 0..self.layout.random_seed % 7 {
                    self.random_between(1);
                }
                let index = usize::try_from(self.random_between(1000) % 3)
                    .expect("three original base factions");
                [Faction::Usa, Faction::China, Faction::Gla][index]
            });
            factions.push(faction);
            if self.player_colors[owner].is_some() {
                continue;
            }
            loop {
                let color = usize::try_from(self.random_between(color_maximum))
                    .expect("source color index");
                if !self.player_colors.contains(&Some(color)) {
                    self.player_colors[owner] = Some(color);
                    break;
                }
            }
        }
        factions
    }

    fn previous_assign_start_positions(&mut self, mut taken: Vec<bool>) {
        self.start_positions = self
            .slots
            .iter()
            .map(|slot| slot.start.filter(|_| slot.occupied))
            .chain([None])
            .collect();
        let mut any_picked = taken.iter().any(|&value| value);
        let mut team_position: [Option<usize>; 4] = [None; 4];
        for owner in 0..self.slots.len() {
            let slot = &self.slots[owner];
            if !slot.occupied || slot.start.is_some() {
                continue;
            }
            let team = slot.team.map(usize::from);
            let teammate = team.and_then(|index| team_position[index]);
            let chosen = if any_picked {
                let mut best = None;
                let mut best_distance = 0.0;
                for position in 0..taken.len() {
                    if taken[position] {
                        continue;
                    }
                    let distance = if let Some(teammate) = teammate {
                        distance_squared(
                            self.layout.starts[position].position,
                            self.layout.starts[teammate].position,
                        )
                        .sqrt()
                    } else {
                        taken
                            .iter()
                            .enumerate()
                            .filter(|(_, occupied)| **occupied)
                            .map(|(other, _)| {
                                distance_squared(
                                    self.layout.starts[position].position,
                                    self.layout.starts[other].position,
                                )
                                .sqrt()
                            })
                            .sum()
                    };
                    if best.is_none()
                        || if teammate.is_some() {
                            distance < best_distance
                        } else {
                            distance > best_distance
                        }
                    {
                        best = Some(position);
                        best_distance = distance;
                    }
                }
                best.expect("Validated occupied slots fit map starts")
            } else {
                let maximum = u32::try_from(taken.len() - 1).unwrap_or(0);
                loop {
                    let candidate = usize::try_from(self.random_between(maximum)).unwrap_or(0);
                    if !taken[candidate] {
                        break candidate;
                    }
                }
            };
            self.start_positions[owner] = Some(chosen);
            taken[chosen] = true;
            any_picked = true;
            if let Some(team) = team {
                team_position[team].get_or_insert(chosen);
            }
        }
    }
}

const STARTS: [[f32; 2]; 8] = [
    [140.0, 140.0],
    [660.0, 140.0],
    [660.0, 460.0],
    [140.0, 460.0],
    [400.0, 100.0],
    [700.0, 300.0],
    [400.0, 500.0],
    [100.0, 300.0],
];

fn slots(count: usize, pattern: u8) -> Vec<PlayerSlot> {
    (0..count)
        .map(|owner| {
            let mut slot = PlayerSlot {
                faction: None,
                occupied: true,
                difficulty: None,
                team: None,
                start: None,
                color: None,
            };
            match pattern {
                1 => {
                    if owner % 2 == 0 {
                        slot.faction = Some(Faction::China);
                        slot.color = Some(owner);
                    }
                    slot.team = Some(u8::try_from(owner % 2).unwrap());
                    if owner == 0 {
                        slot.start = Some(count - 1);
                    }
                    if owner == count - 1 {
                        slot.occupied = false;
                    }
                }
                2 => {
                    slot.color = Some(2);
                    slot.team = Some(u8::try_from(owner % 4).unwrap());
                    if owner == 2 {
                        slot.occupied = false;
                    }
                }
                3 => {
                    slot.faction = Some(Faction::Gla);
                    slot.start = Some(owner);
                    slot.color = (owner % 2 == 0).then_some(owner);
                }
                _ => {}
            }
            slot
        })
        .collect()
}

#[test]
fn presentation_resolution_matches_previous_slot_order_and_exact_rng_state() {
    let mut previous = crate::skirmish::tests::game();
    for count in [2, 4, 8] {
        previous.layout.starts = STARTS[..count]
            .iter()
            .copied()
            .map(|position| PlayerStart {
                position,
                rally: None,
            })
            .collect();
        for seed in [0, 1, 6, 7, 31, u32::MAX] {
            for pattern in 0..4 {
                let slots = slots(count, pattern);
                let resolved = resolve_player_slots(&slots, seed, 8, &STARTS[..count]).unwrap();
                previous.layout.random_seed = seed;
                previous.slots = slots;
                previous.random = startup::seed_random(seed);
                let factions = previous.previous_assign_factions_and_colors();
                let mut taken = vec![false; count];
                for slot in previous.slots.iter().filter(|slot| slot.occupied) {
                    if let Some(start) = slot.start {
                        taken[start] = true;
                    }
                }
                previous.previous_assign_start_positions(taken);
                assert!(
                    resolved.factions == factions,
                    "factions count={count} seed={seed} pattern={pattern}"
                );
                assert_eq!(
                    resolved.colors, previous.player_colors,
                    "colors count={count} seed={seed} pattern={pattern}"
                );
                assert_eq!(
                    resolved.start_positions, previous.start_positions,
                    "starts count={count} seed={seed} pattern={pattern}"
                );
                assert_eq!(
                    resolved.random, previous.random,
                    "RNG count={count} seed={seed} pattern={pattern}"
                );
                assert_eq!(resolved.factions.len(), count);
                assert_eq!(resolved.colors.len(), count);
                assert_eq!(resolved.start_positions.len(), count + 1);
                assert_eq!(resolved.start_positions[count], None);
            }
        }
    }
}

#[test]
fn presentation_resolution_preserves_validation_order_before_any_selection() {
    let mut slots = slots(4, 0);
    slots[0].faction = Some(Faction::Civilian);
    assert_eq!(
        resolve_player_slots(&slots, 31, 8, &STARTS[..2]).err(),
        Some("Player slots do not match map capacity")
    );
    assert_eq!(
        resolve_player_slots(&slots, 31, 8, &STARTS[..4]).err(),
        Some("Invalid playable slot selection")
    );
    slots[0].faction = None;
    slots[0].start = Some(1);
    slots[1].start = Some(1);
    slots[2].color = Some(8);
    assert_eq!(
        resolve_player_slots(&slots, 31, 8, &STARTS[..4]).err(),
        Some("Player starts overlap or exceed map capacity")
    );
    slots[1].start = None;
    slots[2].occupied = false;
    assert_eq!(
        resolve_player_slots(&slots, 31, 8, &STARTS[..4]).err(),
        Some("Invalid playable slot selection")
    );
}

#[test]
fn sparse_eighth_lobby_slot_keeps_choices_and_exact_active_order_rng() {
    for seed in [0, 1, 31, u32::MAX] {
        let mut sparse = slots(8, 0);
        for slot in &mut sparse[1..7] {
            slot.occupied = false;
        }
        sparse[0].team = Some(2);
        sparse[7].team = Some(2);
        let compact = vec![sparse[0].clone(), sparse[7].clone()];
        let actual = resolve_player_slots(&sparse, seed, 8, &STARTS[..2]).unwrap();
        let expected = resolve_player_slots(&compact, seed, 8, &STARTS[..2]).unwrap();
        assert!(actual.factions[0] == expected.factions[0]);
        assert!(actual.factions[7] == expected.factions[1]);
        assert_eq!(
            [actual.colors[0], actual.colors[7]],
            [expected.colors[0], expected.colors[1]]
        );
        assert_eq!(
            [actual.start_positions[0], actual.start_positions[7]],
            [expected.start_positions[0], expected.start_positions[1]]
        );
        assert_eq!(actual.random, expected.random);
        assert_eq!(actual.start_positions.len(), 9);
        assert!(actual.start_positions[1..7].iter().all(Option::is_none));
        assert_eq!(actual.start_positions[8], None);
        assert_ne!(actual.start_positions[0], actual.start_positions[7]);
    }
}

#[test]
fn sparse_lobby_validates_occupied_count_and_actual_start_domain() {
    let mut sparse = slots(8, 0);
    for slot in &mut sparse[1..7] {
        slot.occupied = false;
    }
    sparse[0].start = Some(1);
    sparse[7].start = Some(0);
    sparse[0].color = Some(4);
    sparse[7].color = Some(6);
    let resolved = resolve_player_slots(&sparse, 31, 8, &STARTS[..2]).unwrap();
    assert_eq!(
        [resolved.start_positions[0], resolved.start_positions[7]],
        [Some(1), Some(0)]
    );
    assert_eq!([resolved.colors[0], resolved.colors[7]], [Some(4), Some(6)]);
    sparse[4].occupied = true;
    assert_eq!(
        resolve_player_slots(&sparse, 31, 8, &STARTS[..2]).err(),
        Some("Player slots do not match map capacity")
    );
    sparse[4].occupied = false;
    sparse[7].start = Some(7);
    assert_eq!(
        resolve_player_slots(&sparse, 31, 8, &STARTS[..2]).err(),
        Some("Player starts overlap or exceed map capacity")
    );
}

#[test]
fn sparse_lobby_retains_inactive_color_reservations() {
    let mut sparse = slots(8, 0);
    for (owner, slot) in sparse.iter_mut().enumerate().take(7).skip(1) {
        slot.occupied = false;
        slot.color = Some(owner);
    }
    let resolved = resolve_player_slots(&sparse, 31, 8, &STARTS[..2]).unwrap();
    let mut active = [resolved.colors[0].unwrap(), resolved.colors[7].unwrap()];
    active.sort_unstable();
    assert_eq!(active, [0, 7]);
    assert_eq!(
        &resolved.colors[1..7],
        &[Some(1), Some(2), Some(3), Some(4), Some(5), Some(6)]
    );
}

#[test]
fn insufficient_or_empty_palette_rejects_before_random_color_retry() {
    let mut sparse = slots(8, 0);
    for slot in &mut sparse[1..] {
        slot.occupied = false;
    }
    sparse[1].color = Some(0);
    sparse[2].color = Some(1);
    assert_eq!(
        resolve_player_slots(&sparse, 31, 2, &STARTS[..2]).err(),
        Some("Insufficient colors for occupied players and reserved lobby choices")
    );
    sparse[2].color = Some(0);
    let resolved = resolve_player_slots(&sparse, 31, 2, &STARTS[..2]).unwrap();
    assert_eq!(resolved.colors[0], Some(1));
    for slot in &mut sparse {
        slot.color = None;
    }
    assert_eq!(
        resolve_player_slots(&sparse, 31, 0, &STARTS[..2]).err(),
        Some("Insufficient colors for occupied players and reserved lobby choices")
    );
}

// PlayerTemplate.ini indices 2..=13 after the native starting-building/persona filters.
const SOURCE_TWELVE: [Faction; 12] = [
    Faction::Usa,
    Faction::China,
    Faction::Gla,
    Faction::UsaSuperweapon,
    Faction::UsaLaser,
    Faction::UsaAirForce,
    Faction::ChinaTank,
    Faction::ChinaInfantry,
    Faction::ChinaNuke,
    Faction::GlaToxin,
    Faction::GlaDemolition,
    Faction::GlaStealth,
];

#[test]
fn twelve_source_factions_keep_interleaved_colors_and_skip_inactive_slots() {
    let mut choices = slots(8, 0);
    for slot in &mut choices {
        slot.occupied = false;
    }
    for (owner, start) in [(0, 0), (2, 1), (3, 2), (7, 3)] {
        choices[owner].occupied = true;
        choices[owner].start = Some(start);
    }
    choices[1].color = Some(5);
    choices[2].color = Some(6);
    choices[2].faction = Some(Faction::UsaLaser);
    choices[4].faction = Some(Faction::ChinaNuke);
    for seed in [0, 1, 6, 7, 31, u32::MAX] {
        let mut random = startup::seed_random(seed);
        let mut expected_colors = vec![None, Some(5), Some(6), None, None, None, None, None];
        let mut expected_factions = vec![Faction::Civilian; 8];
        expected_factions[4] = Faction::ChinaNuke;
        // Independent source oracle: only these occupied owners execute the loop.
        // Fixed starts ensure the later start allocator consumes no random draws.
        for owner in [0, 2, 3, 7] {
            expected_factions[owner] = if owner == 2 {
                Faction::UsaLaser
            } else {
                for _ in 0..seed % 7 {
                    startup::random_value(&mut random);
                }
                let draw = startup::random_value(&mut random) % 1001;
                SOURCE_TWELVE[usize::try_from(draw % 12).unwrap()]
            };
            if owner == 2 {
                continue;
            }
            loop {
                let color = usize::try_from(startup::random_value(&mut random) % 8).unwrap();
                if !expected_colors.contains(&Some(color)) {
                    expected_colors[owner] = Some(color);
                    break;
                }
            }
        }
        let actual =
            resolve_player_slots_from_factions(&choices, seed, 8, &STARTS[..4], &SOURCE_TWELVE)
                .unwrap();
        assert!(
            actual.factions == expected_factions,
            "source faction order, seed {seed}"
        );
        assert_eq!(
            actual.colors, expected_colors,
            "side/color interleave, seed {seed}"
        );
        assert_eq!(
            actual.random, random,
            "exact native draw count, seed {seed}"
        );
        assert_eq!(
            actual.start_positions,
            [
                Some(0),
                None,
                Some(1),
                Some(2),
                None,
                None,
                None,
                Some(3),
                None
            ]
        );
    }
}

#[test]
fn random_pool_keeps_duplicate_templates_and_explicit_outside_selection() {
    let pool = [Faction::Usa, Faction::China, Faction::Usa];
    let mut choices = slots(2, 0);
    for (owner, slot) in choices.iter_mut().enumerate() {
        slot.start = Some(owner);
        slot.color = Some(owner);
    }
    choices[1].faction = Some(Faction::GlaStealth);
    let mut reached_duplicate = false;
    for seed in 0..32 {
        let mut random = startup::seed_random(seed);
        for _ in 0..seed % 7 {
            startup::random_value(&mut random);
        }
        let index = usize::try_from(startup::random_value(&mut random) % 1001 % 3).unwrap();
        reached_duplicate |= index == 2;
        let actual =
            resolve_player_slots_from_factions(&choices, seed, 8, &STARTS[..2], &pool).unwrap();
        assert!(actual.factions == [pool[index], Faction::GlaStealth]);
        assert_eq!(actual.colors, [Some(0), Some(1)]);
        assert_eq!(
            actual.random, random,
            "explicit faction must not draw, seed {seed}"
        );
    }
    assert!(
        reached_duplicate,
        "exercise the separately weighted duplicate entry"
    );
}

#[test]
fn random_pool_rejects_empty_or_neutral_choices_before_resolution() {
    let choices = slots(2, 0);
    for pool in [
        vec![],
        vec![Faction::Civilian],
        vec![Faction::Usa, Faction::Civilian],
    ] {
        assert_eq!(
            resolve_player_slots_from_factions(&choices, 31, 8, &STARTS[..2], &pool).err(),
            Some("Invalid playable faction choices"),
        );
    }
}

#[test]
fn configured_random_pool_and_unresolved_lobby_choices_survive_restart() {
    use crate::skirmish::{Kind, tests};
    let mut game = tests::game();
    for faction in [Faction::Usa, Faction::China] {
        for kind in [Kind::CommandCenter, Kind::Builder] {
            game.catalog.push(tests::fixture_type(faction, kind));
        }
    }
    let pool = [Faction::China, Faction::Gla, Faction::Usa, Faction::Gla];
    game.configure_faction_choices(pool.to_vec()).unwrap();
    game.set_random_seed(31);
    let mut choices = slots(8, 0);
    for slot in &mut choices[1..7] {
        slot.occupied = false;
    }
    choices[0].start = Some(0);
    choices[7].start = Some(1);
    choices[3].color = Some(5);
    let mut random = startup::seed_random(31);
    let mut expected = Vec::new();
    let mut expected_colors = vec![None, None, None, Some(5), None, None, None, None];
    for owner in [0, 7] {
        for _ in 0..3 {
            startup::random_value(&mut random);
        }
        let index = usize::try_from(startup::random_value(&mut random) % 1001 % 4).unwrap();
        expected.push(pool[index]);
        loop {
            let color = usize::try_from(startup::random_value(&mut random) % 8).unwrap();
            if !expected_colors.contains(&Some(color)) {
                expected_colors[owner] = Some(color);
                break;
            }
        }
    }
    game.reset_slots(choices).unwrap();
    assert!(expected == [game.players[0].faction, game.players[7].faction]);
    assert_eq!(game.player_colors, expected_colors);
    assert!(game.faction_choices == pool);
    let restart = game.original_lobby_slots().to_vec();
    assert!(restart[0].faction.is_none() && restart[7].faction.is_none());
    assert!(restart[0].color.is_none() && restart[7].color.is_none());
    assert_eq!(restart[3].color, Some(5));
    let after_creation = game.random;
    for _ in 0..97 {
        game.random_between(100);
    }
    game.reset_slots(restart).unwrap();
    assert!(expected == [game.players[0].faction, game.players[7].faction]);
    assert_eq!(game.player_colors, expected_colors);
    assert_eq!(game.random, after_creation);
    assert!(game.faction_choices == pool);
}
