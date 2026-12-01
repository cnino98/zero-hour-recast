//! Real authored custom-map actions preserve native timed water semantics.
use super::*;
use generals_sim::skirmish::{Order, map_scripts::Action};

#[ignore = "requires declared original-map P04 water fixture"]
#[test]
fn authored_custom_water_timers_change_real_navigation_and_damage_then_lower_immediately() {
    let root = &generals_assets::game_root().unwrap();
    let fixture = Fixture::load(root, "user-maps/p04 water fixture/p04 water fixture.map").unwrap();
    assert!(fixture.layout.scripts.iter().any(|script| script.actions.iter().any(|action| {
        matches!(action, Action::WaterTransition(name, height, _, _) if name == "Default Water" && height.to_bits() == 55.0_f32.to_bits())
    })));
    let mut game = fixture.into_simulation().unwrap();
    let mover = game.named_map_object("P04WaterMover").unwrap();
    let victim = game.named_map_object("P04WaterVictim").unwrap();
    assert_eq!(game.entities[mover].owner, 0);
    let initial = game.entities[victim].health;
    while game.tick < 119 {
        game.step();
    }
    let water = |game: &Skirmish| {
        game.water_polygons()
            .iter()
            .find(|water| water.name() == "Default Water")
            .unwrap()
            .points()[0][2]
    };
    assert_eq!(water(&game), 7);
    game.move_to(mover, [900.0, 700.0]).unwrap();
    assert!(matches!(game.entities[mover].ai.order, Order::Move(_)));
    let goal = game.entities[mover].ai_goal_position().map(f32::to_bits);
    while water(&game) == 7 {
        assert!(game.tick < 125);
        assert!(game.begin_step());
        assert!(matches!(game.entities[mover].ai.order, Order::Move(_)));
        assert_eq!(
            game.entities[mover].ai_goal_position().map(f32::to_bits),
            goal
        );
        game.finish_step();
    }
    while game.tick < 150 {
        game.step();
    }
    assert_eq!(water(&game), 55);
    assert_eq!(
        game.entities[victim].health.to_bits(),
        (initial - 7.0).to_bits()
    );
    while game.tick < 185 {
        game.step();
    }
    assert_eq!(water(&game), 7);
    assert_eq!(
        game.entities[victim].health.to_bits(),
        (initial - 7.0).to_bits()
    );
}
