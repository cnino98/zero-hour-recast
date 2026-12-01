//! The passive opponent fixture must not accidentally field an idle repair defense.
use super::{
    Faction, Kind, OpponentDifficulty, activity, load_game, prepare_passive_human, verify,
};
use crate::skirmish_verification::friendly_entity;

#[ignore = "requires original game installation"]
#[test]
fn installed_usa_easy_defeats_passive_human_after_original_idle_repair_is_observed() {
    let root = generals_assets::game_root().unwrap();
    let mut game = load_game(&root, crate::playtest::MAP_NAME).unwrap();
    game.reset_with_difficulty(Faction::Usa, Faction::Usa, OpponentDifficulty::Easy)
        .unwrap();
    let initial_boxes = game
        .supplies
        .iter()
        .map(|supply| u64::from(supply.boxes))
        .sum();
    let builder = friendly_entity(&game, Kind::Builder, 0).unwrap();
    let base = friendly_entity(&game, Kind::CommandCenter, 0).unwrap();
    let mut fired_at_base = false;
    let mut damaged = false;
    let mut repaired = false;
    let mut previous_health = game.entities[base].health;
    while game.tick < 90_000 && game.ended_at.is_none() {
        game.step();
        activity::require_supported(&game).unwrap();
        fired_at_base |= game
            .presentation
            .shots
            .iter()
            .any(|shot| shot.owner == 1 && shot.target == Some(base));
        let health = game.entities[base].health;
        damaged |= fired_at_base && health < previous_health;
        if damaged
            && game.entities[builder].repair_task_target() == Some(base)
            && health > previous_health
        {
            println!(
                "Original USA Easy attack triggered idle Dozer {builder} repair of command center {base}: {previous_health} -> {health} at frame {}",
                game.tick
            );
            repaired = true;
            break;
        }
        previous_health = health;
    }
    assert!(fired_at_base, "original Easy AI must attack the human base");
    assert!(damaged, "original weapons must damage the human base");
    assert!(
        repaired,
        "the starting human Dozer must actually heal its base"
    );
    prepare_passive_human(&mut game).unwrap();
    assert!(game.entities[builder].repair_task_target().is_none());
    let milestones = verify(&mut game, initial_boxes).unwrap();
    assert!(milestones.into_iter().all(|frame| frame > 0));
    assert_eq!(game.outcome, Some(1));
    assert!(game.tick <= 90_000);
}
