use super::AcademyEvent;
use crate::skirmish::tests;

#[test]
fn paid_worker_completion_updates_initial_census_and_per_template_score() {
    let mut game = tests::game();
    game.catalog[0].energy = 1;
    game.catalog[1].name = "Worker".into();
    game.catalog[0].buildable_objects = vec!["Worker".into()];
    game.update_power();
    game.step();
    assert_eq!(game.players[0].academy.production.peons, 1);
    assert!(
        game.academy_advice_tier(0, 0, false)
            .contains(&"ACADEMY:BuildMorePeons")
    );
    let worker = game.type_for(0, crate::skirmish::Kind::Builder).unwrap();
    game.train(0, worker).unwrap();
    assert_eq!(game.players[0].cash, 9800);
    assert_eq!(game.players[0].academy.production.peons, 1);
    for _ in 0..150 {
        game.step();
    }
    assert_eq!(game.players[0].academy.production.peons, 2);
    assert_eq!(game.players[0].statistics.objects_built["Worker"], 1);
    assert!(
        !game
            .academy_advice_tier(0, 0, false)
            .contains(&"ACADEMY:BuildMorePeons")
    );
}

#[test]
fn recorded_input_removes_only_its_source_advice_without_mutating_terminal_digest() {
    let mut game = tests::game();
    game.step();
    let initial = game.academy_advice_tier(0, 0, false);
    let drag = initial
        .iter()
        .position(|tag| *tag == "ACADEMY:TryDragSelectingUnits")
        .unwrap();
    assert_eq!(initial[drag - 1], "ACADEMY:IdleBuildingUnits");
    assert_eq!(initial[drag + 1], "ACADEMY:ResearchUpgrades");
    for event in [
        AcademyEvent::DragSelect,
        AcademyEvent::ControlGroup,
        AcademyEvent::DoubleClickAttackMove,
    ] {
        game.record_academy_input(0, event).unwrap();
    }
    assert!(
        game.record_academy_input(usize::MAX, AcademyEvent::DragSelect)
            .is_err()
    );
    assert!(
        !game
            .academy_advice_tier(0, 0, false)
            .contains(&"ACADEMY:TryDragSelectingUnits")
    );
    assert!(
        !game
            .academy_advice_tier(0, 1, false)
            .contains(&"ACADEMY:UseControlGroups")
    );
    assert!(
        !game
            .academy_advice_tier(0, 2, false)
            .contains(&"ACADEMY:DoubleClickAttackMoveGuard")
    );
    let before = crate::skirmish::persistence::digest(&game).unwrap();
    for tier in 0..3 {
        assert!(!game.academy_advice_tier(0, tier, false).is_empty());
    }
    assert_eq!(crate::skirmish::persistence::digest(&game).unwrap(), before);
}

#[test]
fn native_income_reverse_subtraction_and_unreachable_guard_counter_are_retained() {
    let mut game = tests::game();
    game.tick = 100;
    game.deposit_native_money(0, 1);
    let (last, gap) = game.players[0].academy_income_timing();
    assert_eq!(gap, 0_u32.wrapping_sub(last));
    assert!(gap > 120 * 30);
    assert!(
        game.academy_advice_tier(0, 2, true)
            .contains(&"ACADEMY:NoIncome")
    );
    let builder = game
        .entities
        .iter()
        .position(|actor| {
            actor.owner == 0
                && game.catalog[actor.type_index].kind == crate::skirmish::Kind::Builder
        })
        .unwrap();
    let position = game.entities[builder].position;
    game.guard(builder, position).unwrap();
    // AIStates.cpp returns before recordGuard. A valid ordinary guard cannot increment it.
    assert_eq!(game.players[0].academy.actions.guard, 0);
    assert!(
        game.academy_advice_tier(0, 1, false)
            .contains(&"ACADEMY:UseGuardAbility")
    );
}
