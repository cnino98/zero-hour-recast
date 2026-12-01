use super::super::{Lighting, Trees};
use crate::{model_animation::Animations, playtest::Match};
use bevy::prelude::*;
use generals_sim::skirmish::{Faction, Kind, WeaponFxEvent};

fn lighting() -> Lighting {
    Lighting {
        ambient: [1.0; 3],
        colors: [[0.0; 3]; 3],
        directions: [[0.0, 0.0, -1.0]; 3],
    }
}

fn installed_scene() -> (Match, Animations, usize, usize) {
    use crate::skirmish_verification::{advance_until, construct, friendly_entity, produce_type};
    let root = generals_assets::game_root().unwrap();
    let mut fixture = crate::playtest::map_fixture::Fixture::load(
        &root,
        "Maps\\BarrenBadlands\\BarrenBadlands.map",
    )
    .unwrap();
    let assets = generals_assets::virtual_assets::VirtualAssets::for_zero_hour(
        root.join("GameData/Command and Conquer Generals"),
        root.join("GameData/Command and Conquer Generals Zero Hour"),
    )
    .unwrap();
    let animations =
        crate::model_animation::load(&assets, &mut fixture.data.models, &fixture.data.types)
            .unwrap();
    let mut game = fixture.into_simulation().unwrap();
    game.reset(Faction::China, Faction::Usa).unwrap();
    let worker = friendly_entity(&game, Kind::Builder, 0).unwrap();
    construct(&mut game, worker, Kind::PowerPlant, 0).unwrap();
    construct(&mut game, worker, Kind::SupplyCenter, 0).unwrap();
    let factory = construct(&mut game, worker, Kind::Factory, 0).unwrap();
    let kind = crate::strategy_verification::template(&game, "ChinaTankDragon").unwrap();
    let tank = produce_type(&mut game, factory, kind, 0).unwrap();
    let tree = game
        .entities
        .iter()
        .position(|actor| {
            game.catalog[actor.type_index].name == "GenericTree"
                && actor.position[0] > 2420.0
                && actor.position[0] < 2430.0
                && actor.position[1] > 380.0
                && actor.position[1] < 390.0
        })
        .unwrap();
    let point = game.entities[tree].position;
    // This authored tree has a level east-west approach; the southern pair borders a cliff.
    let approach = [point[0] + 65.0, point[1]];
    game.move_to(tank, approach).unwrap();
    let reached = advance_until(
        &mut game,
        18_000,
        "Dragon reaching the level approach to the original tree",
        |game| {
            let at = game.entities[tank].position;
            (Vec2::from_array(at) - Vec2::from_array(approach)).length_squared() < 100.0
                && !game.entities[tank].moving()
        },
    );
    assert!(
        reached.is_ok(),
        "{reached:?}; approach={approach:?}; {}",
        generals_sim::skirmish::diagnostics::movement_details(&game, tank)
    );
    let battle = Match {
        simulation: game,
        commands: crate::input::commands::Queue::default(),
        selected: Vec::new(),
        logic_selection: Vec::new(),
        placing: None,
        started: true,
        paused: false,
        promotions_open: false,
        generation: 0,
        opponent_difficulty: None,
        opponent_faction: Faction::Usa,
        game_speed: 30,
        observer_player: None,
        observer_look_at_player: None,
        observer_players: Vec::new(),
    };
    (battle, animations, tree, tank)
}

#[test]
#[ignore = "requires original game installation"]
fn original_topple_stump_enters_buffer_only_at_actual_drawable_destruction() {
    let (mut battle, mut animations, original, tank) = installed_scene();
    let mut trees = Trees::new([4000.0; 2], lighting());
    let point = battle.simulation.entities[original].position;
    battle
        .simulation
        .move_to(tank, [point[0] - 40.0, point[1]])
        .unwrap();
    let mut stump = None;
    let mut created = None;
    let mut destroyed = None;
    for _ in 0..18_000 {
        battle.simulation.step();
        if stump.is_none() {
            stump = battle.simulation.entities.iter().position(|actor| {
                battle.simulation.catalog[actor.type_index].name == "TreeSpruceStump"
            });
            if stump.is_some() {
                created = Some(battle.simulation.tick);
            }
        }
        for event in &battle.simulation.presentation.weapon_fx {
            if let WeaponFxEvent::DrawableDestroyed(id) = event {
                trees.drawable_destroyed(&battle, *id, &mut animations);
                if Some(*id) == stump {
                    destroyed = Some(battle.simulation.tick);
                }
            }
        }
        if destroyed.is_some() {
            break;
        }
        assert!(
            trees.buffer.trees.is_empty(),
            "actor stump rendered before source destructor"
        );
    }
    let stump = stump.unwrap_or_else(|| panic!(
        "ordinary paid Dragon did not topple original tree: tank={:?}, tree={point:?}, moving={}, tree_dead={}",
        battle.simulation.entities[tank].position,
        battle.simulation.entities[tank].moving(),
        battle.simulation.entities[original].is_effectively_dead(),
    ));
    let created = created.unwrap();
    let destroyed = destroyed.expect("original stump never destroyed its Drawable");
    assert!(
        destroyed >= created + 510,
        "source17-second slow death was skipped"
    );
    assert!(!battle.simulation.entities[stump].exists());
    assert_eq!(trees.buffer.trees.len(), 1);
    let tree = &trees.buffer.trees[0];
    assert_eq!(tree.placement, None);
    assert_eq!(
        tree.position.map(f32::to_bits),
        battle.simulation.object_position(stump).map(f32::to_bits)
    );
    assert_eq!(trees.buffer.types[tree.kind.unwrap()].model, "PTStumpSpr");
    assert!(!tree.visible, "native insertion waits for renderer culling");
}

#[test]
#[ignore = "requires original game installation"]
fn dynamic_and_moved_tree_clear_use_current_positions_without_world_records() {
    use bevy::ecs::system::RunSystemOnce;
    use generals_sim::{
        collision_geometry::{Geometry, Shape},
        skirmish::ConstructionClear,
    };
    let (_, mut battle) = crate::cleanup_verification::tests::installed();
    let mut trees = Trees::new([1000.0; 2], lighting());
    trees.reset(battle.generation);
    let data = super::original();
    trees.buffer.add(
        None,
        std::sync::Arc::clone(&data),
        [600.0, 400.0, 30.0],
        0.0,
        1.0,
        1,
    );
    trees
        .buffer
        .add(Some(0), data, [700.0, 400.0, 30.0], 0.0, 1.0, 1);
    for x in [600.0, 700.0] {
        battle
            .simulation
            .construction_clears
            .push(ConstructionClear {
                geometry: Geometry {
                    shape: Shape::Box,
                    is_small: false,
                    height: 10.0,
                    major: 10.0,
                    minor: 10.0,
                },
                position: [x, 400.0, 30.0],
                angle: 0.0,
            });
    }
    trees.buffer.changed = false;
    let mut world = World::new();
    world.insert_resource(battle);
    world.insert_resource(trees);
    world.run_system_once(super::super::clear).unwrap();
    let trees = world.resource::<Trees>();
    assert!(trees.buffer.trees.iter().all(|tree| tree.kind.is_none()));
    assert!(trees.buffer.changed);
}
