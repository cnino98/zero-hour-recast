use super::*;

#[ignore = "requires original game installation"]
#[test]
fn paid_tree_fire_waits_for_the_ordinary_queued_command_frame() {
    let root = generals_assets::game_root().unwrap();
    let (assets, mut battle) = crate::cleanup_verification::tests::installed();
    battle.simulation = crate::playtest::map_fixture::Fixture::load(&root, map_name())
        .unwrap()
        .into_simulation()
        .unwrap();
    let mut app = App::new();
    app.init_resource::<Time<Virtual>>();
    prepare(&mut app, &mut battle).unwrap();
    let mut check = app.world_mut().remove_resource::<Check>().unwrap();
    let mut time = app.world_mut().remove_resource::<Time<Virtual>>().unwrap();
    let mut mouse = input::load(
        &assets,
        &root.join("UserData/Options.ini"),
        &battle.simulation.catalog,
    )
    .unwrap();
    dispatch_command(&mut battle, &mut mouse, CommandAction::FireWeapon(1));
    assert!(matches!(mouse.pending_command, CommandMode::FireWeapon(1)));
    input::targeted_order(&mut battle, &mut mouse, check.point.into(), None);
    assert!(matches!(mouse.pending_command, CommandMode::Normal));
    assert!(!matches!(
        battle.simulation.entities[check.actor].ai.order,
        Order::FireAt { .. }
    ));
    assert!(time.is_paused());
    check.phase = Phase::Issued;
    wait_for_command(&mut check, &battle, &mouse, &mut time).unwrap();
    assert!(!time.is_paused());
    assert!(check.phase == Phase::Queued);
    wait_for_command(&mut check, &battle, &mouse, &mut time).unwrap();
    assert!(check.phase == Phase::Queued);
    input::commands::step(&mut battle, &mut mouse);
    wait_for_command(&mut check, &battle, &mouse, &mut time).unwrap();
    assert!(check.phase == Phase::Birth);
    assert!(matches!(battle.simulation.entities[check.actor].ai.order,
        Order::FireAt { position, .. } if position.map(f32::to_bits) == check.point.map(f32::to_bits)));
}

#[ignore = "requires original game installation"]
#[test]
fn original_fire_wall_ignites_both_selected_trees_and_creates_real_embers_within_source_bound() {
    let root = generals_assets::game_root().unwrap();
    let (assets, mut battle) = crate::cleanup_verification::tests::installed();
    battle.simulation = crate::playtest::map_fixture::Fixture::load(&root, map_name())
        .unwrap()
        .into_simulation()
        .unwrap();
    let mut app = App::new();
    app.init_resource::<Time<Virtual>>();
    prepare(&mut app, &mut battle).unwrap();
    let check = app.world().resource::<Check>();
    let mut mouse = input::load(
        &assets,
        &root.join("UserData/Options.ini"),
        &battle.simulation.catalog,
    )
    .unwrap();
    dispatch_command(&mut battle, &mut mouse, CommandAction::FireWeapon(1));
    input::targeted_order(&mut battle, &mut mouse, check.point.into(), None);
    let began = battle.simulation.tick;
    let mut both_aflame = false;
    let mut original_ember = false;
    while battle.simulation.tick <= began + check.limit {
        input::commands::step(&mut battle, &mut mouse);
        let game = &battle.simulation;
        both_aflame |= check.trees.iter().all(|&id| game.entities[id].aflame());
        original_ember |=
            game.entities.iter().skip(check.born_after).any(|actor| {
                actor.exists() && game.catalog[actor.type_index].name == "BurningEmber"
            });
        if both_aflame && original_ember {
            break;
        }
    }
    let game = &battle.simulation;
    assert!(
        both_aflame && original_ember,
        "source fire admission: both_aflame={both_aflame} original_ember={original_ember} elapsed={} limit={} trees={:?}; {}",
        game.tick - began,
        check.limit,
        check
            .trees
            .iter()
            .map(|&id| (
                id,
                game.entities[id].aflame(),
                game.entities[id].smoldering(),
                game.object_position(id)
            ))
            .collect::<Vec<_>>(),
        generals_sim::skirmish::diagnostics::movement_details(game, check.actor)
    );
}
