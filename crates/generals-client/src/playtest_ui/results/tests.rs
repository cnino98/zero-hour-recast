use super::{ResultAction, ResultsScreen};

fn screen() -> ResultsScreen {
    ResultsScreen {
        generation: 1,
        recorded: None,
        advice: None,
        elapsed: None,
        message: None,
        local_defeat_shown: false,
        close_at: None,
        rows: vec![],
    }
}

#[test]
fn local_defeat_closes_without_scores_and_later_outcome_uses_observer_art() {
    let mut screen = screen();
    screen.show(ResultAction::LocalDefeat, 200);
    screen.close_expired(319);
    assert!(screen.local_defeat());
    assert!(!screen.scores());
    screen.close_expired(320);
    assert!(!screen.local_defeat());
    assert!(!screen.scores());
    screen.show(ResultAction::Victory, 700);
    screen.elapsed = Some(0);
    assert!(screen.observer_quit());
    assert!(!screen.banner(true));
    screen.close_expired(800);
    assert!(screen.observer_quit());
    screen.elapsed = Some(120);
    assert!(screen.scores());
    assert!(!screen.observer_quit());
}

#[test]
fn native_close_window_timer_can_close_replacement_message_before_end_timer() {
    let mut screen = screen();
    screen.show(ResultAction::LocalDefeat, 200);
    screen.close_expired(240);
    screen.show(ResultAction::Defeat, 240);
    screen.elapsed = Some(0);
    assert!(screen.observer_quit());
    screen.close_expired(319);
    assert!(screen.observer_quit());
    screen.close_expired(320);
    assert!(!screen.observer_quit());
    assert!(!screen.scores());
    // ScriptEngine expires the close timer before evaluating a new action.
    let mut simultaneous = super::tests::screen();
    simultaneous.show(ResultAction::LocalDefeat, 200);
    simultaneous.close_expired(320);
    simultaneous.show(ResultAction::Defeat, 320);
    simultaneous.elapsed = Some(0);
    simultaneous.close_expired(321);
    assert!(simultaneous.observer_quit());
}

#[test]
fn direct_terminal_outcome_uses_original_side_banner() {
    for action in [ResultAction::Victory, ResultAction::Defeat] {
        let mut screen = screen();
        screen.show(action, 400);
        screen.elapsed = Some(0);
        let victory = matches!(action, ResultAction::Victory);
        assert!(screen.banner(victory));
        assert!(!screen.banner(!victory));
        assert!(!screen.observer_quit());
        screen.elapsed = Some(119);
        assert!(screen.banner(victory));
        screen.elapsed = Some(120);
        assert!(!screen.banner(victory));
    }
}

#[test]
fn native_mixed_score_collisions_replace_the_shared_adjusted_key() {
    // Six built units and income 1000/1001 yield these ordinary score totals.
    // Owner 1 takes 1601; owner 2 adds 2 to reach 1603; owner 3 adds 3,
    // replacing owner 2 at 1603 just as native std::map::operator[] does.
    let income = [1000, 1000, 1001, 1000];
    let rows = income
        .into_iter()
        .enumerate()
        .map(|(owner, earned)| (owner, player_score(6, earned)));
    assert_eq!(super::score_order(rows), [3, 1, 0]);
    assert_eq!(
        super::score_order([(0, 0), (1, 0), (2, 0), (3, 0)]),
        [3, 2, 1, 0]
    );
}

fn player_score(units_built: u32, money_earned: u32) -> u32 {
    generals_sim::skirmish::ScoreKeeper {
        objects_built: std::collections::BTreeMap::new(),
        units_built,
        units_lost: 0,
        units_destroyed: 0,
        buildings_built: 0,
        buildings_lost: 0,
        buildings_destroyed: 0,
        money_earned,
        money_spent: 0,
    }
    .calculate_score()
}

#[test]
fn native_score_keys_sort_as_signed_int_and_collision_addition_wraps() {
    assert_eq!(player_score(1, u32::MAX), 99);
    assert_eq!(player_score(u32::MAX, 100), 0);
    assert_eq!(
        super::score_order([
            (0, i32::MAX.cast_unsigned()),
            (1, i32::MAX.cast_unsigned()),
            (2, 0)
        ]),
        [0, 2, 1]
    );
    assert_eq!(super::score_order([(0, u32::MAX), (1, 0)]), [1, 0]);
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/playtest_ui/results/tests/installed_items.rs"
));
