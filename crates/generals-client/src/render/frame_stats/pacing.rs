//! `FrameRateLimit` presets and the skirmish `MSG_NEW_GAME` render limit.
use crate::{
    control_bar::UiData, hud::notifications::Notifications, playtest::Match,
    settings::options_preferences::Preferences,
};
use bevy::{prelude::*, window::PrimaryWindow};
use std::time::{Duration, Instant};

const UNLIMITED: u32 = 1_000_000;
const PRESETS: [u32; 18] = [
    30, 50, 56, 60, 65, 70, 72, 75, 80, 85, 90, 100, 110, 120, 144, 240, 480, UNLIMITED,
];

#[derive(Default, PartialEq, Eq)]
enum Context {
    #[default]
    Initial,
    Menu,
    Match(u32, u8),
}

#[derive(Resource, Default)]
pub(super) struct Limit {
    value: u32,
    enabled: bool,
    context: Context,
    last: Option<Instant>,
}

impl Limit {
    pub(super) const fn displayed(&self) -> u32 {
        if self.enabled && self.value != UNLIMITED {
            self.value
        } else {
            0
        }
    }
    fn change(&mut self, increase: bool) {
        self.value = if increase {
            PRESETS
                .windows(2)
                .find(|pair| (pair[0]..pair[1]).contains(&self.value))
                .map_or(UNLIMITED, |pair| pair[1])
        } else {
            PRESETS
                .windows(2)
                .rev()
                .find(|pair| self.value > pair[0] && self.value <= pair[1])
                .map_or(PRESETS[0], |pair| pair[0])
        };
        self.enabled = self.value != UNLIMITED;
    }
}

pub(super) fn configure(
    mut limit: ResMut<Limit>,
    data: Res<UiData>,
    prefs: Option<Res<Preferences>>,
    battle: Option<Res<Match>>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut messages: Option<ResMut<Notifications>>,
) {
    let data = data.into_inner();
    let prefs = prefs.map(Res::into_inner);
    let battle = battle.map(Res::into_inner);
    let keys = keys.into_inner();
    let current = battle.filter(|b| b.in_game()).map_or(Context::Menu, |b| {
        Context::Match(b.generation, b.game_speed)
    });
    if limit.context != current {
        if let Context::Match(_, speed) = current {
            limit.value = if speed > crate::settings::skirmish_preferences::MAX_LIMITED_GAME_SPEED {
                UNLIMITED
            } else {
                u32::from(speed)
            };
            limit.enabled = limit.value != UNLIMITED;
        } else {
            limit.value = data.hud.configured_limit;
            limit.enabled = prefs.is_none_or(|p| p.render_limit_enabled(true));
        }
        limit.context = current;
        limit.last = None;
    }
    if windows.single().is_ok_and(|w| w.focused)
        && keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight])
        && !keys.any_pressed([
            KeyCode::ShiftLeft,
            KeyCode::ShiftRight,
            KeyCode::AltLeft,
            KeyCode::AltRight,
        ])
    {
        for (key, increase) in [(KeyCode::NumpadAdd, true), (KeyCode::NumpadSubtract, false)] {
            if keys.just_pressed(key) {
                limit.change(increase);
                if let (Some(messages), Some(battle)) = (&mut messages, &battle) {
                    let (label, fallback) = if limit.enabled {
                        ("GUI:SetMaxRenderFps", "Max Render FPS is %u")
                    } else {
                        ("GUI:SetUncappedRenderFps", "Max Render FPS is uncapped")
                    };
                    let text = data
                        .labels
                        .get(&label.to_ascii_lowercase())
                        .map_or(fallback, String::as_str);
                    messages.add(
                        text.replace("%u", &limit.value.to_string()),
                        battle.simulation.tick,
                    );
                }
            }
        }
    }
}

pub(super) fn wait(
    mut limit: ResMut<Limit>,
    battle: Option<Res<Match>>,
    replay_controls: Option<Res<crate::playtest_ui::replay_controls::Controls>>,
) {
    // The source HUD keeps the selected cap while fast-forward bypasses the wait.
    let fast = battle.is_some_and(|battle| !battle.into_inner().paused)
        && replay_controls
            .map(Res::into_inner)
            .is_some_and(|controls| controls.fast_forward() && !controls.logic_paused());
    let cap = if fast { 0 } else { limit.displayed() };
    if cap != 0
        && let Some(last) = limit.last
    {
        let period = Duration::from_secs_f64(1.0 / f64::from(cap));
        if let Some(wait) = sleep_duration(period, last.elapsed()) {
            std::thread::sleep(wait);
        }
        while last.elapsed() < period {
            std::hint::spin_loop();
        }
    }
    limit.last = Some(Instant::now());
}

// FrameRateLimit::wait leaves two milliseconds for the final high-resolution
// wait and truncates the nonbusy portion to whole Sleep() milliseconds.
fn sleep_duration(period: Duration, elapsed: Duration) -> Option<Duration> {
    let remaining = period
        .checked_sub(elapsed)?
        .checked_sub(Duration::from_millis(2))?;
    Some(Duration::from_millis(
        u64::try_from(remaining.as_millis()).expect("frame period fits u64"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frame_wait_retains_native_two_millisecond_final_window() {
        assert_eq!(
            sleep_duration(Duration::from_micros(16_666), Duration::from_millis(10)),
            Some(Duration::from_millis(4))
        );
        assert_eq!(
            sleep_duration(Duration::from_millis(16), Duration::from_millis(15)),
            None
        );
        assert_eq!(
            sleep_duration(Duration::from_millis(16), Duration::from_millis(20)),
            None
        );
    }
    #[test]
    fn hotkeys_traverse_native_preset_boundaries() {
        let mut limit = Limit {
            value: 55,
            enabled: true,
            ..default()
        };
        limit.change(true);
        assert_eq!(limit.displayed(), 56);
        limit.change(false);
        assert_eq!(limit.displayed(), 50);
        limit.value = 480;
        limit.change(true);
        assert_eq!(limit.displayed(), 0);
        limit.change(false);
        assert_eq!(limit.displayed(), 480);
    }
}
