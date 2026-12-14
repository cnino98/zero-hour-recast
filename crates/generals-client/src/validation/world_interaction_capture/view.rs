pub(super) mod fountain;
#[cfg(all(test, not(local_validation)))]
use super::Target;
use super::{Check, Mode, Phase};
use crate::{playtest_view::Capture, render::source_material::SourceMaterial};
use bevy::prelude::*;
use std::error::Error;

pub(super) struct Sample {
    poses: Vec<[u32; 16]>,
    detail: Vec<(AssetId<SourceMaterial>, [u32; 4])>,
}
const fn paired(check: &Check) -> bool {
    match check.mode {
        Mode::Train => true,
        #[cfg(local_validation)]
        Mode::Crates => false,
        _ => check.group == 0,
    }
}

fn finish_sample(
    check: &mut Check,
    capture: &mut Capture,
    time: &mut Time<Virtual>,
    frame: u64,
    sample: &Sample,
) -> Result<(), Box<dyn Error>> {
    // FixedMain can reach the requested frame after PreUpdate's deadline check.
    // Freeze the accepted sample before changing phase or requesting its image.
    time.pause();
    if paired(check) {
        let before = check
            .sample
            .as_ref()
            .ok_or("world pair has no prior rendered sample")?;
        match check.mode {
            Mode::Train | Mode::Float => {
                if before.poses.len() != sample.poses.len()
                    || before.poses.iter().zip(&sample.poses).any(|(a, b)| a == b)
                {
                    return Err("native world object matrices did not all change between rendered timestamps".into());
                }
            }
            #[cfg(local_validation)]
            Mode::Fountain => {
                if !sample.detail.iter().any(|(material, offset)| {
                    before
                        .detail
                        .iter()
                        .any(|(old, value)| old == material && value != offset)
                }) {
                    return Err("visible original fountain detail mapper did not scroll".into());
                }
            }
            #[cfg(local_validation)]
            Mode::Crates | Mode::Water | Mode::Fire => {}
        }
    }
    println!(
        "world visible group {} frame {} roots={} detail_mappers={:?}",
        check.group,
        frame,
        sample.poses.len(),
        sample.detail
    );
    if check.group + 1 == check.groups.len() {
        capture.finish_scenario();
        check.phase = Phase::Done;
    } else {
        capture.intermediate(check.groups[check.group].image);
        check.phase = Phase::Next;
    }
    Ok(())
}

fn world_bounds_visible(viewport: Rect, low: Vec2, high: Vec2) -> bool {
    viewport.contains(low) && viewport.contains(high) && (high - low).length_squared() > 1.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    #[test]
    fn small_world_crate_geometry_must_be_visible_but_need_not_fill_aircraft_bounds() {
        let viewport = Rect::from_corners(Vec2::ZERO, Vec2::new(800.0, 480.0));
        let low = Vec2::new(390.0, 230.0);
        let high = low + Vec2::new(8.0, 6.0);
        assert!(world_bounds_visible(viewport, low, high));
        assert!(!world_bounds_visible(
            viewport,
            low,
            Vec2::new(801.0, 236.0)
        ));
        assert!(!world_bounds_visible(viewport, low, low));
    }

    #[derive(Resource)]
    struct Frames {
        current: u64,
        before_fixed: u64,
    }

    #[test]
    fn accepted_second_sample_pauses_when_fixed_update_crosses_the_deadline() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                10,
            )))
            .insert_resource(Time::<Fixed>::from_duration(Duration::from_millis(10)))
            .insert_resource(Frames {
                current: 29,
                before_fixed: 29,
            })
            .insert_resource(Check {
                mode: Mode::Float,
                groups: vec![
                    super::super::Group {
                        targets: vec![Target::Actor(0)],
                        image: "world-boat-after.png",
                    },
                    super::super::Group {
                        targets: vec![Target::Actor(1)],
                        image: "world-xp-1.png",
                    },
                ],
                group: 0,
                phase: Phase::Second,
                #[cfg(local_validation)]
                focus: [0.0; 3],
                #[cfg(local_validation)]
                frame: 0,
                sample: Some(Sample {
                    poses: vec![[0; 16]],
                    detail: Vec::new(),
                }),
                #[cfg(local_validation)]
                fountain: None,
                #[cfg(local_validation)]
                started: None,
                #[cfg(local_validation)]
                local_defeat_seen: true,
            });
        crate::playtest_view::register_capture(&mut app, false, "unused.png".into());
        app.add_systems(PreUpdate, |mut frames: ResMut<Frames>| {
            frames.before_fixed = frames.current;
        })
        .add_systems(FixedUpdate, |mut frames: ResMut<Frames>| {
            frames.current += 1;
        })
        .add_systems(
            PostUpdate,
            |mut check: ResMut<Check>,
             mut capture: ResMut<Capture>,
             mut time: ResMut<Time<Virtual>>,
             frames: Res<Frames>| {
                if matches!(check.phase, Phase::Second) && frames.current >= 30 {
                    finish_sample(
                        &mut check,
                        &mut capture,
                        &mut time,
                        frames.current,
                        &Sample {
                            poses: vec![[1; 16]],
                            detail: Vec::new(),
                        },
                    )
                    .unwrap();
                }
            },
        );
        app.update();
        app.update();
        assert_eq!(app.world().resource::<Frames>().before_fixed, 29);
        assert_eq!(app.world().resource::<Frames>().current, 30);
        assert!(app.world().resource::<Time<Virtual>>().is_paused());
        assert!(matches!(app.world().resource::<Check>().phase, Phase::Next));
        app.update();
        assert_eq!(app.world().resource::<Frames>().current, 30);
    }
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/world_interaction_capture/view_driver.rs"
));
