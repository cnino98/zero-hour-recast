//! Keep the primary window registered until macOS delivers its final Destroyed event.
//!
//! Bevy 0.19.1's winit backend detaches window IDs in `Last` when it sees `AppExit`.
//! On macOS winit 0.30.13 closes native windows synchronously *after* the runner
//! sees `AppExit`, before `LoopExiting`. Use Bevy's normal `ClosingWindow` notification
//! to release render surfaces, then give the runner its exits in the same update.
//! Systems that can request exit in `Last` must run before `ExitSystems`.
use super::saved_match;
use bevy::{
    prelude::*,
    window::{ClosingWindow, ExitSystems, PrimaryWindow, WindowCloseRequested},
};

#[derive(Resource, Default)]
struct RunnerExits(Messages<AppExit>);

pub(super) fn install(app: &mut App) {
    app.init_resource::<RunnerExits>()
        .add_systems(First, request_close)
        .configure_sets(
            RunFixedMainLoop,
            (
                RunFixedMainLoopSystems::BeforeFixedMainLoop,
                RunFixedMainLoopSystems::FixedMainLoop,
            )
                .run_if(|exits: Res<Messages<AppExit>>| exits.is_empty()),
        )
        .add_systems(Last, begin_close.in_set(ExitSystems))
        .add_systems(
            Main,
            (publish_exits, saved_match::finish_on_exit)
                .chain()
                .after(Main::run_main),
        );
}

fn request_close(
    mut requests: MessageReader<WindowCloseRequested>,
    primary: Query<(), With<PrimaryWindow>>,
    mut exits: MessageWriter<AppExit>,
) {
    // Stop before the next fixed tick, including uncapped play and replay.
    if requests.read().any(|event| primary.contains(event.window)) {
        exits.write(AppExit::Success);
    }
}

fn begin_close(
    mut exits: ResMut<Messages<AppExit>>,
    mut runner: ResMut<RunnerExits>,
    windows: Query<(Entity, Has<PrimaryWindow>, Has<ClosingWindow>), With<Window>>,
    mut commands: Commands,
) {
    // WindowPlugin can receive a close request later than First. Finish in
    // this update, before it would despawn the primary on the following frame.
    if exits.is_empty() {
        if !windows
            .iter()
            .any(|(_, primary, closing)| primary && closing)
        {
            return;
        }
        exits.write(AppExit::Success);
    }
    for (window, _, closing) in &windows {
        if !closing {
            commands.entity(window).insert(ClosingWindow);
        }
    }
    // Preserve the original message IDs, order and error codes. Winit's
    // despawn_windows runs after ExitSystems and handles ClosingWindow here.
    std::mem::swap(&mut *exits, &mut runner.0);
}

fn publish_exits(mut runner: ResMut<RunnerExits>, mut exits: ResMut<Messages<AppExit>>) {
    if !runner.0.is_empty() {
        // Retain any additional errors emitted during the last window update.
        runner.0.extend(exits.drain());
        std::mem::swap(&mut *exits, &mut runner.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{time::TimeUpdateStrategy, window::WindowPlugin};
    use std::time::Duration;

    #[derive(Resource, Default)]
    struct Observations {
        ticks: usize,
        updates: usize,
        closing: Vec<Entity>,
    }

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, WindowPlugin::default()))
            .insert_resource(Time::<Fixed>::from_hz(30.0))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                40,
            )))
            .init_resource::<Observations>()
            .add_systems(FixedUpdate, |mut seen: ResMut<Observations>| {
                seen.ticks += 1;
            })
            .add_systems(Update, |mut seen: ResMut<Observations>| seen.updates += 1)
            .add_systems(
                Last,
                // Observe the same inputs as bevy_winit::despawn_windows.
                (|exits: Res<Messages<AppExit>>,
                  closing: Query<Entity, With<ClosingWindow>>,
                  mut seen: ResMut<Observations>| {
                    assert!(
                        exits.is_empty(),
                        "native IDs would be detached before Destroyed"
                    );
                    seen.closing.extend(&closing);
                })
                .after(ExitSystems),
            );
        install(&mut app);
        let window = app
            .world_mut()
            .query_filtered::<Entity, With<PrimaryWindow>>()
            .single(app.world())
            .unwrap();
        (app, window)
    }

    #[test]
    fn primary_close_stops_limited_and_uncapped_ticks_in_the_request_frame() {
        for manual in [false, true] {
            let (mut app, window) = app();
            crate::playtest::configure_frame_pacing(&mut app);
            app.world_mut()
                .resource_mut::<crate::playtest::FramePacing>()
                .manual_step = manual;
            app.update();
            app.update();
            assert!(app.should_exit().is_none());
            let before = app.world().resource::<Observations>().ticks;
            assert!(before > 0);
            let elapsed = app.world().resource::<Time<Fixed>>().elapsed();
            for _ in 0..2 {
                app.world_mut()
                    .write_message(WindowCloseRequested { window });
            }
            app.update();
            let seen = app.world().resource::<Observations>();
            assert_eq!(seen.ticks, before);
            assert_eq!(seen.updates, 3);
            assert_eq!(app.world().resource::<Time<Fixed>>().elapsed(), elapsed);
            assert_eq!(seen.closing, [window]);
            assert!(app.world().get::<Window>(window).is_some());
            assert_eq!(app.should_exit(), Some(AppExit::Success));
            assert_eq!(app.world().resource::<Messages<AppExit>>().len(), 1);
        }
    }

    #[test]
    fn last_stage_error_takes_precedence_and_all_windows_keep_their_ids() {
        let (mut app, window) = app();
        let extra = app.world_mut().spawn(Window::default()).id();
        app.add_systems(Update, |mut exit: MessageWriter<AppExit>| {
            exit.write(AppExit::Success);
        })
        .add_systems(
            Last,
            (|mut exit: MessageWriter<AppExit>| {
                exit.write(AppExit::from_code(7));
                exit.write(AppExit::from_code(9));
            })
            .before(ExitSystems),
        );
        app.update();
        let seen = app.world().resource::<Observations>();
        assert_eq!(seen.updates, 1);
        assert_eq!(seen.closing.len(), 2);
        for id in [window, extra] {
            assert!(seen.closing.contains(&id));
            assert!(app.world().get::<Window>(id).is_some());
        }
        assert_eq!(app.should_exit(), Some(AppExit::from_code(7)));
        assert_eq!(app.world().resource::<Messages<AppExit>>().len(), 3);
    }

    #[test]
    fn secondary_close_leaves_game_running_and_late_primary_close_exits_once() {
        let (mut app, window) = app();
        let other = app.world_mut().spawn(Window::default()).id();
        app.world_mut()
            .write_message(WindowCloseRequested { window: other });
        app.update();
        assert!(app.should_exit().is_none());
        assert_eq!(app.world().resource::<Observations>().closing, [other]);
        app.add_systems(
            Update,
            move |mut requests: MessageWriter<WindowCloseRequested>| {
                requests.write(WindowCloseRequested { window });
            },
        );
        app.update();
        assert!(app.world().get::<Window>(other).is_none());
        assert_eq!(
            app.world().resource::<Observations>().closing,
            [other, window]
        );
        assert_eq!(app.should_exit(), Some(AppExit::Success));
        assert_eq!(app.world().resource::<Messages<AppExit>>().len(), 1);
    }
}
