use super::*;

#[ignore = "requires original game installation"]
#[test]
fn paid_hijacker_context_command_enters_on_the_next_logic_frame() {
    let (assets, mut battle) = crate::cleanup_verification::tests::installed();
    let mut app = App::new();
    app.init_resource::<Time<Virtual>>();
    prepare(&mut app, &mut battle).unwrap();
    let check = app.world().resource::<Check>();
    let mut mouse = input::load(
        &assets,
        &generals_assets::game_root()
            .unwrap()
            .join("UserData/Options.ini"),
        &battle.simulation.catalog,
    )
    .unwrap();
    let before = battle.simulation.tick;
    assert!(input::context_order(
        &mut battle,
        None,
        Some(PickTarget::Unit(check.setup.host)),
        &mut mouse
    ));
    assert_eq!(battle.simulation.tick, before);
    assert!(!matches!(
        battle.simulation.entities[check.setup.actor].ai.order,
        Order::Enter(_)
    ));
    input::commands::step(&mut battle, &mut mouse);
    assert_eq!(battle.simulation.tick, before + 1);
    assert!(
        matches!(battle.simulation.entities[check.setup.actor].ai.order,
        Order::Enter(target) if target == check.setup.host)
    );
}
