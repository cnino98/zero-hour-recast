//! Wall-time rates of primary-window presentation submissions and simulation ticks.
//! A submission is observed after Bevy consumes the acquired surface texture in
//! `render_system`; it does not acknowledge GPU completion or monitor scanout.
mod hud;
mod money;
pub use money::MoneyField;
mod pacing;
mod style;
use crate::playtest::Match;
use bevy::{
    prelude::*,
    render::{Render, RenderApp, RenderSystems, renderer::render_system, view::ExtractedWindows},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
pub use style::{Style, money_label};

const REFRESH: Duration = Duration::from_secs(1);

// W3DDisplay::updateAverageFPS samples the last thirty rendered frames.
const HISTORY_SIZE: usize = 30;
#[derive(Default)]
struct History {
    samples: [f32; HISTORY_SIZE],
    offset: usize,
    last: Option<Instant>,
}
impl History {
    fn record(&mut self, now: Instant) -> f32 {
        self.samples[self.offset] = self
            .last
            .replace(now)
            .map_or(0.0, |last| 1.0 / now.duration_since(last).as_secs_f32());
        self.offset = (self.offset + 1) % HISTORY_SIZE;
        self.samples.iter().sum::<f32>() / 30.0
    }
}
#[derive(Default)]
struct Counts {
    submitted: AtomicU64,
    average_bits: AtomicU32,
}
#[derive(Resource, Clone, Default)]
pub struct PresentedFrames(Arc<Counts>);

impl PresentedFrames {
    pub(crate) fn average(&self) -> f32 {
        f32::from_bits(self.0.average_bits.load(Ordering::Relaxed))
    }
}

#[derive(Resource, Default)]
struct PendingPresent(bool);

struct Sample {
    at: Instant,
    frames: u64,
    generation: u32,
    tick: u64,
    running: bool,
}

impl Sample {
    fn rates(&mut self, next: Self) -> Option<(f64, f64)> {
        if self.generation != next.generation
            || self.running != next.running
            || next.tick < self.tick
        {
            *self = next;
            return Some((0.0, 0.0));
        }
        let elapsed = next.at.duration_since(self.at);
        if elapsed < REFRESH {
            return None;
        }
        let seconds = elapsed.as_secs_f64();
        let fps = f64::from(
            u32::try_from(next.frames - self.frames)
                .expect("presentation count within one refresh fits u32"),
        ) / seconds;
        let tps = if next.running {
            f64::from(
                u32::try_from(next.tick - self.tick)
                    .expect("simulation tick count within one refresh fits u32"),
            ) / seconds
        } else {
            0.0
        };
        *self = next;
        Some((fps, tps))
    }
}

pub fn install(app: &mut App) {
    let frames = PresentedFrames::default();
    app.insert_resource(frames.clone())
        .init_resource::<pacing::Limit>()
        .add_systems(
            PreUpdate,
            hud::setup.run_if(not(any_with_component::<hud::Root>)),
        )
        .add_systems(Update, pacing::configure)
        .add_systems(
            PostUpdate,
            (hud::update, hud::observer::update).before(bevy::ui::UiSystems::Prepare),
        )
        .add_systems(
            PostUpdate,
            hud::place_notifications
                .after(bevy::ui::UiSystems::Layout)
                .before(bevy::ui::UiSystems::PostLayout),
        )
        .add_systems(
            PostUpdate,
            money::update_window.before(crate::playtest_ui::static_text::prepare),
        )
        .add_systems(Last, (update, pacing::wait).chain());
    if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
        render_app
            .insert_resource(frames)
            .init_resource::<PendingPresent>()
            .add_systems(
                Render,
                (
                    before_present
                        .after(RenderSystems::Prepare)
                        .before(render_system),
                    after_present
                        .after(render_system)
                        .before(RenderSystems::Cleanup),
                ),
            );
    }
}

fn before_present(windows: Res<ExtractedWindows>, mut pending: ResMut<PendingPresent>) {
    let windows = windows.into_inner();
    pending.0 = windows
        .primary
        .and_then(|entity| windows.get(&entity))
        .is_some_and(|window| window.swap_chain_texture.is_some());
}

fn after_present(
    windows: Res<ExtractedWindows>,
    mut pending: ResMut<PendingPresent>,
    frames: Res<PresentedFrames>,
    mut history: Local<History>,
) {
    let windows = windows.into_inner();
    let frames = frames.into_inner();
    if pending.0
        && windows
            .primary
            .and_then(|entity| windows.get(&entity))
            .is_some_and(|window| window.swap_chain_texture.is_none())
    {
        frames.0.submitted.fetch_add(1, Ordering::Relaxed);
        frames
            .0
            .average_bits
            .store(history.record(Instant::now()).to_bits(), Ordering::Relaxed);
    }
    pending.0 = false;
}

// Submission/TPS measurements stay available for the performance report.
fn update(
    battle: Option<Res<Match>>,
    frames: Res<PresentedFrames>,
    mut previous: Local<Option<Sample>>,
    timings: Option<Res<crate::render::render_performance::Timings>>,
) {
    let Some(battle) = battle else {
        *previous = None;
        return;
    };
    let frames = frames.into_inner();
    if timings.map(Res::into_inner).is_none() {
        return;
    }
    let running = battle.started && !battle.paused;
    let next = Sample {
        at: Instant::now(),
        frames: frames.0.submitted.load(Ordering::Relaxed),
        generation: battle.generation,
        tick: battle.simulation.tick,
        running,
    };
    let rates = if let Some(previous) = previous.as_mut() {
        previous.rates(next)
    } else {
        *previous = Some(next);
        None
    };
    if let Some((fps, tps)) = rates {
        eprintln!(
            "live-rates submitted_fps={fps:.3} logic_tps={tps:.3} tick={} requested_speed={}",
            battle.simulation.tick, battle.game_speed
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(at: Instant, frames: u64, tick: u64) -> Sample {
        Sample {
            at,
            frames,
            generation: 1,
            tick,
            running: true,
        }
    }

    #[test]
    fn rates_use_measured_wall_duration_and_observed_counts() {
        let now = Instant::now();
        let mut previous = sample(now, 7, 40);
        assert_eq!(
            previous.rates(sample(now + Duration::from_millis(500), 27, 50)),
            None
        );
        assert_eq!(
            previous.rates(sample(now + Duration::from_secs(2), 87, 100)),
            Some((40.0, 30.0))
        );
    }

    #[test]
    fn new_generation_and_pause_do_not_inherit_old_ticks() {
        let now = Instant::now();
        let mut previous = sample(now, 0, 900);
        let mut next = sample(now + Duration::from_secs(1), 60, 0);
        next.generation = 2;
        assert_eq!(previous.rates(next), Some((0.0, 0.0)));
        let mut next = sample(now + Duration::from_secs(2), 120, 30);
        next.generation = 2;
        assert_eq!(previous.rates(next), Some((60.0, 30.0)));
        let mut next = sample(now + Duration::from_secs(3), 180, 30);
        next.generation = 2;
        next.running = false;
        assert_eq!(previous.rates(next), Some((0.0, 0.0)));
        let mut next = sample(now + Duration::from_secs(4), 240, 30);
        next.generation = 2;
        next.running = false;
        assert_eq!(previous.rates(next), Some((60.0, 0.0)));
    }

    #[test]
    fn render_schedule_without_surface_does_not_count_as_presented_fps() {
        let mut app = App::new();
        app.init_resource::<ExtractedWindows>()
            .init_resource::<PendingPresent>()
            .init_resource::<PresentedFrames>()
            .insert_resource(Time::<Virtual>::default())
            .add_systems(Render, (before_present, after_present).chain());
        for _ in 0..3 {
            app.world_mut()
                .resource_mut::<Time<Virtual>>()
                .advance_by(Duration::from_secs(100));
            app.world_mut().run_schedule(Render);
        }
        assert_eq!(
            app.world()
                .resource::<PresentedFrames>()
                .0
                .submitted
                .load(Ordering::Relaxed),
            0
        );
    }
}
