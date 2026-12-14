//! ScoreScreen/PopupReplay: a named copy of the current completed recording.
use super::{Action, Browser, Dialog, Mode};
use crate::{
    persistence::{FinishedReplay, Status},
    playtest::Match,
    playtest_ui::{self, Layer, UiData, menu},
};
use bevy::prelude::*;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

// PopupReplay.cpp::s_fileSavePopupDuration uses real milliseconds, independent of game speed.
const SAVED_DURATION: Duration = Duration::from_secs(1);

pub(super) struct State {
    source: Option<FinishedReplay>,
    destination: Option<PathBuf>,
    pub(super) focused: bool,
    pub(super) saved_until: Option<Duration>,
}
impl State {
    pub(super) const fn new() -> Self {
        Self {
            source: None,
            destination: None,
            focused: true,
            saved_until: None,
        }
    }
}
#[derive(Resource, Default)]
pub(super) struct NoticeTimer {
    generation: Option<u32>,
    deadline: Option<Duration>,
}

#[derive(Component)]
pub(super) struct SaveButton;

pub(in crate::playtest_ui) fn setup(commands: &mut Commands, data: &UiData) {
    let window = &data.results.windows["ScoreScreen.wnd:ButtonSaveReplay"];
    let button = menu::button_at_size(
        commands,
        data,
        playtest_ui::Action::Library(Action::Browse(Mode::SaveReplay)),
        Layer::Results,
        window.area,
        &window.text,
        data.window_fonts.window("ScoreScreen.wnd:ButtonSaveReplay"),
    );
    commands.entity(button).insert((SaveButton, ZIndex(63)));
    super::caption::attach(commands, button, window.text_states);
}

pub(super) fn availability(
    mut commands: Commands,
    battle: Option<Res<Match>>,
    screen: Option<Res<playtest_ui::ResultsScreen>>,
    status: Option<Res<Status>>,
    state: (Res<playtest_ui::Menu>, ResMut<NoticeTimer>),
    exits: Query<(Entity, &Layer, &playtest_ui::Action), Without<SaveButton>>,
    mut buttons: Query<(Entity, &mut Node), With<SaveButton>>,
) {
    let (menu, mut timer) = state;
    let battle = battle.map(Res::into_inner);
    let screen = screen.map(Res::into_inner);
    let status = status.map(Res::into_inner);
    let visible = battle
        .as_ref()
        .is_some_and(|b| b.started && !b.commands.journal.replaying())
        && screen.is_some_and(playtest_ui::ResultsScreen::scores);
    let generation = battle
        .filter(|battle| battle.started && screen.is_some_and(playtest_ui::ResultsScreen::scores))
        .map(|battle| battle.generation);
    if timer.generation != generation {
        timer.generation = generation;
        timer.deadline = None;
    }
    let enabled = battle.as_ref().is_some_and(|battle| {
        status
            .as_ref()
            .and_then(|status| status.finished_replay.as_ref())
            .is_some_and(|source| source.generation == battle.generation)
    });
    let modal = menu.into_inner().library_open();
    for (entity, layer, action) in &exits {
        if matches!(layer, Layer::Results) && matches!(action, playtest_ui::Action::ConfirmMenu) {
            if modal {
                commands.entity(entity).insert(super::DisabledButton);
            } else {
                commands.entity(entity).remove::<super::DisabledButton>();
            }
        }
    }
    for (entity, mut node) in &mut buttons {
        node.display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        let mut button = commands.entity(entity);
        if enabled && !modal {
            button
                .remove::<super::DisabledButton>()
                .insert(playtest_ui::Action::Library(Action::Browse(
                    Mode::SaveReplay,
                )));
        } else {
            button
                .remove::<playtest_ui::Action>()
                .insert(super::DisabledButton);
        }
    }
}

pub(super) fn advance(world: &mut World, browser: &mut Browser) -> bool {
    let source = world
        .get_resource::<Match>()
        .and_then(|battle| (!battle.commands.journal.replaying()).then_some(battle.generation))
        .and_then(|generation| {
            world
                .get_resource::<Status>()?
                .finished_replay
                .as_ref()
                .filter(|source| source.generation == generation)
        });
    if browser.replay_save.source.is_none() {
        browser.replay_save.source = source.cloned();
    }
    // A scene transition must not leave a popup pointing at a different match's LastReplay.
    if source.is_none()
        || source
            .zip(browser.replay_save.source.as_ref())
            .is_some_and(|(current, captured)| current.generation != captured.generation)
    {
        return true;
    }
    let generation = source.map(|source| source.generation);
    let now = world.resource::<Time<Real>>().elapsed();
    let mut timer = world.resource_mut::<NoticeTimer>();
    if timer.generation != generation {
        timer.generation = generation;
        timer.deadline = None;
    }
    // ScoreScreenUpdate advances this timer only while PopupReplay is visible.
    // Back hides the layout without clearing the source's pending timeout.
    if timer.deadline.is_some_and(|end| now >= end) {
        timer.deadline = None;
        browser.replay_save.saved_until = None;
        return true;
    }
    false
}

pub(super) fn dispatch(
    world: &mut World,
    browser: &mut Browser,
    action: Action,
    root: &Path,
) -> Result<bool, String> {
    browser.dirty = true;
    if browser.dialog.is_some() {
        if matches!(action, Action::Cancel | Action::Escape) {
            browser.dialog = None;
            browser.replay_save.destination = None;
            browser.notice.clear();
        } else if action == Action::Confirm {
            if browser.dialog.take() == Some(Dialog::Overwrite) {
                let destination = browser
                    .replay_save
                    .destination
                    .take()
                    .ok_or("No replay destination")?;
                copy(world, browser, root, &destination, true)?;
            } else {
                browser.notice.clear();
            }
        }
        return Ok(false);
    }
    if matches!(action, Action::Back | Action::Cancel | Action::Escape) {
        return Ok(true);
    }
    match action {
        Action::Save if !browser.entry.is_empty() => {
            let name = if browser.entry == world.resource::<UiData>().label("GUI:LastReplay") {
                browser
                    .replay_save
                    .source
                    .as_ref()
                    .and_then(|source| source.path.file_stem())
                    .and_then(|stem| stem.to_str())
                    .ok_or("Replay has no filename")?
            } else {
                &browser.entry
            };
            let destination = destination(root, name)?;
            if destination
                .try_exists()
                .map_err(|error| error.to_string())?
            {
                browser.replay_save.destination = Some(destination);
                browser.dialog = Some(Dialog::Overwrite);
            } else {
                copy(world, browser, root, &destination, false)?;
            }
        }
        Action::Row(index) => select(world, browser, index),
        Action::Next(delta) => select(
            world,
            browser,
            browser
                .selected
                .map_or(0, |row| row.saturating_add_signed(delta))
                .min(browser.rows.len().saturating_sub(1)),
        ),
        Action::Scroll(delta) => browser.scroll.set_row(
            browser
                .scroll
                .first()
                .saturating_add_signed(delta)
                .min(browser.rows.len().saturating_sub(1)),
        ),
        _ => {}
    }
    Ok(false)
}

fn select(world: &World, browser: &mut Browser, index: usize) {
    browser.select(index);
    // GLM_SELECTED copies the displayed (localized) list-cell text into the entry.
    if browser.entry.eq_ignore_ascii_case("LastReplay") {
        world
            .resource::<UiData>()
            .label("GUI:LastReplay")
            .clone_into(&mut browser.entry);
    }
}

fn copy(
    world: &mut World,
    browser: &mut Browser,
    root: &Path,
    path: &Path,
    overwrite: bool,
) -> Result<(), String> {
    let source = browser
        .replay_save
        .source
        .as_ref()
        .ok_or("No completed recording is available")?;
    if source.copy_to(path, overwrite)? {
        let generation = source.generation;
        browser.refresh(root)?;
        let focused = browser.replay_save.focused;
        select(world, browser, 0);
        browser.replay_save.focused = focused;
        let deadline = world.resource::<Time<Real>>().elapsed() + SAVED_DURATION;
        browser.replay_save.saved_until = Some(deadline);
        let mut timer = world.resource_mut::<NoticeTimer>();
        timer.generation = Some(generation);
        timer.deadline = Some(deadline);
    }
    Ok(())
}

fn destination(root: &Path, name: &str) -> Result<PathBuf, String> {
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].into_iter().any(|prefix| {
            stem.strip_prefix(prefix)
                .is_some_and(|n| n.len() == 1 && matches!(n.as_bytes()[0], b'1'..=b'9'))
        });
    if name.is_empty()
        || name.encode_utf16().count() >= 64
        || matches!(name, "." | "..")
        || name.ends_with(['.', ' '])
        || reserved
        || name
            .chars()
            .any(|c| c.is_control() || "/\\<>:\"|?*".contains(c))
    {
        return Err("Invalid replay filename".into());
    }
    Ok(root.join("Replays").join(format!("{name}.rep")))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_names_stay_within_the_replay_directory_and_preserve_unicode() {
        for invalid in [
            "",
            ".",
            "..",
            "../escape",
            "folder/name",
            "folder\\name",
            "a:b",
            "a\0b",
            "name.",
            "name ",
            "CON",
            "com1.txt",
            "LPT9",
        ] {
            assert!(
                destination(Path::new("output"), invalid).is_err(),
                "{invalid:?}"
            );
        }
        assert!(destination(Path::new("output"), &"é".repeat(64)).is_err());
        assert_eq!(
            destination(Path::new("output"), "勝利 é").unwrap(),
            Path::new("output/Replays/勝利 é.rep")
        );
    }
}

#[cfg(all(test, local_validation))]
mod installed {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/replay_save_tests.rs"
    ));
}
