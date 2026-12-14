//! Starting-base and builder-placement scenarios.
use super::*;

#[test]
fn starting_dozer_clears_the_native_rotated_command_center_without_moving_the_waypoint() {
    let mut game = game();
    game.grid = Grid::new(204, 270, []).unwrap();
    game.configure_movement_terrain(
        crate::terrain::TerrainMap::classify(204, 270, [], []).unwrap(),
    )
    .unwrap();
    game.layout.starts = vec![
        PlayerStart {
            position: [1004.8322, 583.634],
            rally: None,
        },
        PlayerStart {
            position: [1010.8063, 2102.689],
            rally: None,
        },
    ];
    let center = game.type_for(0, Kind::CommandCenter).unwrap();
    let builder = game.type_for(0, Kind::Builder).unwrap();
    // Installed USA command-center and dozer geometry, on Tournament Desert's
    // exact native start waypoints. The previous nearest-cell exit overlapped.
    game.catalog[center].geometry.major = 60.0;
    game.catalog[center].geometry.minor = 70.0;
    game.catalog[center].geometry.height = 49.0;
    game.catalog[center].geometry.shape = crate::collision_geometry::Shape::Box;
    game.catalog[center].placement_angle = -3.0 * PI / 4.0;
    game.catalog[builder].geometry.major = 15.0;
    game.catalog[builder].geometry.minor = 10.0;
    game.catalog[builder].geometry.height = 15.0;
    game.catalog[builder].geometry.shape = crate::collision_geometry::Shape::Box;
    game.reset(Faction::Gla, Faction::Gla).unwrap();
    let owned = |game: &Skirmish, owner, kind| {
        game.entities
            .iter()
            .position(|actor| actor.owner == owner && game.catalog[actor.type_index].kind == kind)
            .expect("Starting player object")
    };
    for owner in 0..2 {
        let base = &game.entities[owned(&game, owner, Kind::CommandCenter)];
        let dozer = &game.entities[owned(&game, owner, Kind::Builder)];
        assert!(distance_squared(base.position, game.layout.starts[owner].position) < f32::EPSILON);
        let base_shape = game.catalog[base.type_index].footprint(base.position, base.facing);
        let dozer_shape = game.catalog[dozer.type_index].footprint(dozer.position, dozer.facing);
        assert!(!super::movement::footprints_overlap(
            &base_shape,
            &dozer_shape
        ));
        assert!(
            !game
                .navigation
                .is_blocked(game.cell_at(dozer.position).unwrap())
        );
    }
    let exits = [0, 1].map(|owner| game.entities[owned(&game, owner, Kind::Builder)].position);
    game.reset(Faction::Gla, Faction::Gla).unwrap();
    for (owner, position) in exits.into_iter().enumerate() {
        let id = owned(&game, owner, Kind::Builder);
        assert!(distance_squared(position, game.entities[id].position) < f32::EPSILON);
    }
}

#[test]
fn starting_builder_search_fails_on_blocked_rings_instead_of_moving_the_base() {
    let mut game = game();
    game.movement_terrain = crate::terrain::TerrainMap::classify(
        80,
        60,
        (0..60).flat_map(|y| (0..80).map(move |x| Cell { x, y })),
        [],
    )
    .unwrap();
    assert!(game.reset(Faction::Gla, Faction::Gla).is_err());
    let player_objects: Vec<_> = game
        .entities
        .iter()
        .filter(|actor| actor.owner == 0)
        .collect();
    assert_eq!(player_objects.len(), 1);
    assert!(
        distance_squared(player_objects[0].position, game.layout.starts[0].position) < f32::EPSILON
    );
}
