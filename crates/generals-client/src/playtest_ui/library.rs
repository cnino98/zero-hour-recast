//! `MainMenu`, `PopupSaveLoad` and `ReplayMenu` use port-owned files under the chosen runtime.
pub(super) mod caption;
mod credits;
mod date_time;
mod entry;
mod files;
mod pointer;
mod render;
pub(super) mod replay_save;
use super::{Menu, menu::Page};
use crate::{
    persistence::{Request, Requests, Status},
    playtest::saved_match,
};
use bevy::{
    prelude::*,
    window::{PrimaryWindow, WindowEvent},
};
pub(super) use render::DisabledButton;
use std::{
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Load,
    SaveLoad,
    Replays,
    SaveReplay,
    Credits,
}
impl Mode {
    const fn parent(self) -> Page {
        match self {
            Self::Load | Self::Replays => Page::LoadReplay,
            Self::SaveLoad | Self::SaveReplay | Self::Credits => Page::Main,
        }
    }
    const fn file(self) -> &'static str {
        match self {
            Self::Load => "SaveLoad",
            Self::SaveLoad => "PopupSaveLoad",
            Self::Replays => "ReplayMenu",
            Self::SaveReplay => "PopupReplay",
            Self::Credits => "CreditsMenu",
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Browse(Mode),
    Row(usize),
    Next(isize),
    Scroll(isize),
    Slider,
    DescriptionField,
    Back,
    Escape,
    Load,
    Save,
    Delete,
    Copy,
    Confirm,
    Cancel,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dialog {
    Load,
    Overwrite,
    Delete,
    Description,
    Copy,
    NoSelection,
    MissingMap,
    InvalidReplay,
    ReplayVersion,
    Error,
}

pub(super) struct Browser {
    mode: Mode,
    rows: Vec<files::Entry>,
    replay_maps: Option<BTreeMap<String, String>>,
    selected: Option<usize>,
    scroll: pointer::Scroll,
    last_release: Option<std::time::Duration>,
    dialog: Option<Dialog>,
    entry: String,
    composition: String,
    capacity: usize,
    enter_consumed: bool,
    default_description: String,
    render_size: Vec2,
    notice: String,
    pending: VecDeque<Action>,
    directory: Option<PathBuf>,
    dirty: bool,
    replay_save: replay_save::State,
}
impl Browser {
    pub(super) fn replay_tip(&self, row: usize) -> Option<&str> {
        (matches!(self.mode, Mode::Replays | Mode::SaveReplay) && self.dialog.is_none())
            .then(|| self.rows.get(row))?
            .map(|entry| entry.tooltip.as_str())
    }
    const fn new(mode: Mode) -> Self {
        Self {
            mode,
            rows: Vec::new(),
            replay_maps: None,
            selected: None,
            scroll: pointer::Scroll::new(),
            last_release: None,
            dialog: None,
            entry: String::new(),
            composition: String::new(),
            capacity: 0,
            enter_consumed: false,
            default_description: String::new(),
            render_size: Vec2::ZERO,
            notice: String::new(),
            pending: VecDeque::new(),
            directory: None,
            dirty: true,
            replay_save: replay_save::State::new(),
        }
    }
    fn entry_focused(&self) -> bool {
        self.dialog == Some(Dialog::Description)
            || (self.mode == Mode::SaveReplay && self.dialog.is_none() && self.replay_save.focused)
    }
    fn entry_visible(&self) -> bool {
        self.dialog == Some(Dialog::Description) || self.mode == Mode::SaveReplay
    }
    fn base_order(&self) -> i32 {
        if self.mode == Mode::SaveReplay {
            66
        } else {
            60
        }
    }
    fn current(&self) -> Option<&files::Entry> {
        self.rows.get(self.selected?)
    }
    fn navigate(&mut self, key: KeyCode, pressed: bool, editing: bool) {
        if key == KeyCode::Escape {
            if !pressed {
                self.pending.push_back(
                    if matches!(self.mode, Mode::Replays | Mode::SaveReplay)
                        && self.dialog.is_some()
                    {
                        Action::Cancel
                    } else {
                        Action::Escape
                    },
                );
            }
            return;
        }
        if self.mode == Mode::Credits {
            return;
        }
        if matches!(key, KeyCode::Enter | KeyCode::NumpadEnter) {
            if pressed {
                self.enter_consumed = self.dialog.is_some();
            } else if std::mem::take(&mut self.enter_consumed) {
                return;
            }
        }
        let action = match key {
            KeyCode::ArrowUp if pressed && !editing => Action::Next(-1),
            KeyCode::ArrowDown if pressed && !editing => Action::Next(1),
            KeyCode::Enter | KeyCode::NumpadEnter if pressed && self.dialog.is_some() => {
                Action::Confirm
            }
            KeyCode::Enter | KeyCode::NumpadEnter if !pressed && self.mode == Mode::SaveReplay => {
                Action::Save
            }
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space
                if !pressed && self.dialog.is_none() && !editing =>
            {
                Action::Load
            }
            _ => return,
        };
        self.pending.push_back(action);
    }

    fn select(&mut self, index: usize) {
        if index >= self.rows.len() {
            return;
        }
        self.selected = Some(index);
        if self.mode == Mode::SaveReplay {
            self.entry.clone_from(&self.rows[index].name);
            self.composition.clear();
            self.replay_save.focused = false;
        }
        self.scroll.reveal(index);
        self.dirty = true;
    }
    fn refresh(&mut self, root: &Path) -> Result<(), String> {
        let directory = root.join(if matches!(self.mode, Mode::Replays | Mode::SaveReplay) {
            "Replays"
        } else {
            "Save"
        });
        self.rows = files::read(&directory, self.mode)?;
        self.replay_maps = None;
        self.directory = Some(directory);
        self.selected = None;
        self.last_release = None;
        self.scroll.set_row(0);
        if self.mode == Mode::SaveReplay {
            // PopulateReplayFileListbox selects row zero; PopupReplayInit then
            // independently clears/focuses the name field without a GLM_SELECTED.
            self.selected = (!self.rows.is_empty()).then_some(0);
        } else if self.mode != Mode::Replays {
            self.select(0);
        }
        self.dirty = true;
        Ok(())
    }
    fn confirm(
        &mut self,
        path: Option<PathBuf>,
        root: &Path,
        requests: &mut Requests,
    ) -> Result<(), String> {
        match self.dialog.take() {
            Some(Dialog::Load) => {
                if let Some(path) = path {
                    requests.0.push_back(if self.mode == Mode::Replays {
                        Request::PlayReplay(path)
                    } else {
                        Request::Load(path)
                    });
                }
            }
            Some(Dialog::Overwrite) => {
                if let Some(path) = path {
                    requests.0.push_back(Request::Save {
                        path,
                        description: self.current().map(|row| row.name.clone()),
                    });
                }
            }
            Some(Dialog::Delete) => {
                if let Some(path) = path {
                    std::fs::remove_file(path).map_err(|e| e.to_string())?;
                    self.refresh(root)?;
                }
            }
            Some(Dialog::Copy) => {
                let source = path.ok_or("Select a replay to copy")?;
                files::copy_to_desktop(&source)?;
            }
            Some(Dialog::Description) => {
                let directory = self.directory.as_ref().ok_or("File list unavailable")?;
                let path = files::destination(directory)?;
                requests.0.push_back(Request::CreateSave {
                    path,
                    description: Some(self.entry.clone()),
                });
            }
            Some(Dialog::ReplayVersion) => {
                if let Some(path) = path {
                    requests.0.push_back(Request::PlayReplay(path));
                }
            }
            None
            | Some(
                Dialog::NoSelection | Dialog::MissingMap | Dialog::InvalidReplay | Dialog::Error,
            ) => {}
        }
        Ok(())
    }
    fn dispatch(
        &mut self,
        action: Action,
        root: &Path,
        requests: &mut Requests,
    ) -> Result<bool, String> {
        self.dirty = true;
        let path = self.current().and_then(|entry| entry.path.clone());
        match action {
            Action::Browse(_) => {}
            Action::Back | Action::Cancel if self.dialog.is_some() => self.dialog = None,
            Action::Back | Action::Cancel | Action::Escape => return Ok(true),
            Action::Confirm => self.confirm(path, root, requests)?,
            _ if self.dialog.is_some() => {}
            Action::Row(index) => self.select(index),
            Action::Next(delta) => self.select(
                self.selected
                    .map_or(0, |index| index.saturating_add_signed(delta))
                    .min(self.rows.len().saturating_sub(1)),
            ),
            Action::Scroll(delta) => {
                let first = self
                    .scroll
                    .first()
                    .saturating_add_signed(delta)
                    .min(self.rows.len().saturating_sub(1));
                self.scroll.set_row(first);
            }
            Action::Save if self.mode == Mode::SaveLoad => {
                self.dialog = Some(if path.is_some() {
                    Dialog::Overwrite
                } else {
                    Dialog::Description
                });
                self.entry.clone_from(&self.default_description);
                self.composition.clear();
            }
            Action::Load if path.is_some() => {
                let path = path.expect("selected game file");
                match self.mode {
                    Mode::Replays => {
                        if crate::persistence::file_info(&path, true).is_err() {
                            self.refresh(root)?;
                            self.dialog = Some(Dialog::InvalidReplay);
                        } else if self.current().is_some_and(|e| e.missing_map) {
                            self.dialog = Some(Dialog::MissingMap);
                        } else if self.current().is_some_and(|e| !e.compatible) {
                            self.dialog = Some(Dialog::ReplayVersion);
                        } else {
                            requests.0.push_back(Request::PlayReplay(path));
                        }
                    }
                    Mode::Load => requests.0.push_back(Request::Load(path)),
                    Mode::SaveLoad => self.dialog = Some(Dialog::Load),
                    Mode::Credits | Mode::SaveReplay => {}
                }
            }
            Action::Delete if path.is_some() => self.dialog = Some(Dialog::Delete),
            Action::Copy if path.is_some() && self.mode == Mode::Replays => {
                self.dialog = Some(Dialog::Copy);
            }
            Action::Load | Action::Delete | Action::Copy if self.mode == Mode::Replays => {
                self.dialog = Some(Dialog::NoSelection);
            }
            _ => {}
        }
        Ok(false)
    }
}

pub(super) fn activate(menu: &mut Menu, action: Action) {
    if let Page::Library(browser) = &mut menu.page {
        if action == Action::DescriptionField {
            browser.replay_save.focused = true;
        } else {
            browser.pending.push_back(action);
        }
    } else if let Action::Browse(mode) = action {
        menu.page = Page::Library(Box::new(Browser::new(mode)));
    }
}

pub fn configure(app: &mut App) {
    app.init_resource::<CreditsMusic>()
        .init_resource::<replay_save::NoticeTimer>()
        .add_systems(
            Update,
            (
                keyboard,
                pointer::input,
                drive,
                entry::present,
                credits::advance,
                music,
                replay_save::availability,
                caption::update,
            )
                .chain()
                .run_if(resource_exists::<Menu>),
        );
}

#[derive(Resource, Default)]
struct CreditsMusic(bool);

fn music(
    menu: Res<Menu>,
    mut active: ResMut<CreditsMusic>,
    audio: Option<ResMut<crate::source_audio::SourceAudio>>,
) {
    let credits = matches!(&menu.into_inner().page,Page::Library(b) if b.mode==Mode::Credits);
    if active.0 != credits
        && let Some(mut audio) = audio
    {
        audio.credits_music(credits);
        active.0 = credits;
    }
}

fn keyboard(
    mut events: MessageReader<WindowEvent>,
    mut windows: Query<(Entity, &mut Window), With<PrimaryWindow>>,
    mut modifiers: ResMut<ButtonInput<KeyCode>>,
    mut menu: ResMut<Menu>,
    mut previously_editing: Local<bool>,
) {
    let Ok((entity, mut window)) = windows.single_mut() else {
        return;
    };
    let Page::Library(browser) = &mut menu.page else {
        if *previously_editing {
            window.ime_enabled = false;
            *previously_editing = false;
        }
        events.clear();
        return;
    };
    let editing = window.focused && browser.entry_focused();
    window.ime_enabled = editing;
    *previously_editing = editing;
    let modified = modifiers.any_pressed([
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
        KeyCode::AltLeft,
        KeyCode::AltRight,
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
    ]);
    for event in events.read() {
        if !window.focused {
            continue;
        }
        if editing {
            let was_empty = browser.entry.is_empty();
            super::text_entry::edit_text(
                &mut browser.composition,
                &mut browser.entry,
                event,
                entity,
                browser.capacity.saturating_sub(1),
                modified,
            );
            // Entry presentation updates its text in place. Rebuild only when
            // Save admission changes, never on hover/down/up or key releases.
            browser.dirty |=
                browser.mode == Mode::SaveReplay && was_empty != browser.entry.is_empty();
        }
        let WindowEvent::KeyboardInput(event) = event else {
            continue;
        };
        if event.window != entity || !browser.composition.is_empty() {
            continue;
        }
        // PopupReplayInput consumes Escape even when its release closes the popup.
        // The score-screen key system must not reuse that release later this frame.
        if event.key_code == KeyCode::Escape {
            modifiers.clear_just_pressed(KeyCode::Escape);
            modifiers.clear_just_released(KeyCode::Escape);
        }
        browser.navigate(event.key_code, event.state.is_pressed(), editing);
    }
}

fn drive(world: &mut World) {
    let is_open = world.resource::<Menu>().library_open();
    if !is_open {
        render::clear(world);
        return;
    }
    let output = saved_match::output_root(world);
    world.resource_scope(|world, mut menu: Mut<Menu>| {
        let Page::Library(browser) = &mut menu.page else {
            return;
        };
        if browser.mode == Mode::SaveReplay && replay_save::advance(world, browser) {
            menu.page = browser.mode.parent();
            render::clear(world);
            return;
        }
        if browser.mode == Mode::Credits {
            if !browser.pending.is_empty() {
                menu.page = browser.mode.parent();
                render::clear(world);
                return;
            }
        } else if let Some(root) = output {
            if dispatch_pending(world, browser, &root) {
                menu.page = browser.mode.parent();
                render::clear(world);
                return;
            }
        } else {
            if browser
                .pending
                .drain(..)
                .any(|action| matches!(action, Action::Back | Action::Cancel | Action::Escape))
            {
                menu.page = browser.mode.parent();
                render::clear(world);
                return;
            }
            if browser.notice.is_empty() {
                browser.notice = "Game output directory unavailable".into();
                browser.dirty = true;
            }
        }
        let render = world
            .query_filtered::<&Window, With<PrimaryWindow>>()
            .single(world)
            .map_or(Vec2::new(800.0, 600.0), |w| w.physical_size().as_vec2());
        if browser.dirty || browser.render_size != render {
            browser.render_size = render;
            if matches!(browser.mode, Mode::Replays | Mode::SaveReplay)
                && let Err(error) = resolve_replay_maps(world, browser)
            {
                browser.notice = error.to_string();
                for row in &mut browser.rows {
                    row.missing_map = true;
                }
            }
            render::clear(world);
            world.resource_scope(|world, data: Mut<super::UiData>| {
                if let Err(error) = render::measure(world, &data, browser, render) {
                    browser.notice = error;
                }
                render::draw(&mut world.commands(), &data, browser, render);
            });
            world.flush();
            browser.dirty = false;
        }
    });
}

fn dispatch_pending(world: &mut World, browser: &mut Browser, root: &Path) -> bool {
    if prepare_rows(world, browser, root) {
        return true;
    }
    while let Some(action) = browser.pending.pop_front() {
        if let Action::Row(row) = action {
            double_click(world, browser, row);
        }
        let result = if browser.mode == Mode::SaveReplay {
            replay_save::dispatch(world, browser, action, root)
        } else {
            browser.dispatch(action, root, &mut world.resource_mut::<Requests>())
        };
        match result {
            Ok(true) => return true,
            Err(error) => {
                browser.notice = error;
                if browser.mode == Mode::SaveReplay {
                    browser.dialog = Some(Dialog::Error);
                }
                browser.dirty = true;
            }
            Ok(false) => {}
        }
    }
    false
}

fn resolve_replay_maps(
    world: &World,
    browser: &mut Browser,
) -> Result<(), Box<dyn std::error::Error>> {
    if browser.rows.is_empty() {
        return Ok(());
    }
    if browser.replay_maps.is_none() {
        let root = saved_match::runtime_root(world).ok_or("Replay map directory unavailable")?;
        let assets = crate::content::content_overlay::assets(
            root,
            world.get_resource::<crate::content::content_overlay::ContentOverlay>(),
        )?;
        let paths = browser
            .rows
            .iter()
            .map(|row| row.map.replace('\\', "/").to_lowercase())
            .collect();
        browser.replay_maps = Some(crate::content::map_selection::replay_titles(
            &assets,
            world.resource::<super::UiData>(),
            &paths,
        )?);
    }
    let maps = browser
        .replay_maps
        .as_ref()
        .expect("loaded replay map catalog");
    for row in &mut browser.rows {
        let path = row.map.replace('\\', "/");
        let found = maps.get(&path.to_lowercase());
        row.missing_map = found.is_none();
        row.map_title = found
            .cloned()
            .unwrap_or_else(|| path.rsplit('/').next().unwrap_or(&path).into());
    }
    Ok(())
}

fn double_click(world: &World, browser: &mut Browser, row: usize) {
    let now = world.resource::<Time<Real>>().elapsed();
    let interval = world.get_resource::<crate::content::map_selection::DoubleClickInterval>();
    if browser.mode != Mode::SaveReplay
        && browser.dialog.is_none()
        && browser
            .rows
            .get(row)
            .is_some_and(|entry| entry.path.is_some())
        && interval.is_some_and(|interval| {
            interval.matches_list_release(browser.last_release, now, browser.selected, row)
        })
    {
        browser.pending.push_front(Action::Load);
    }
    browser.last_release = Some(now);
}

/// Consume asynchronous file results before dispatching the next input.
fn prepare_rows(world: &mut World, browser: &mut Browser, root: &Path) -> bool {
    if let Some(mut status) = world.get_resource_mut::<Status>() {
        if let Some(error) = status.error.take() {
            if browser.mode == Mode::Replays {
                eprintln!("Replay playback failed: {error}");
                browser.directory = None;
                browser.dialog = Some(Dialog::InvalidReplay);
            } else {
                browser.notice = error;
            }
            browser.dirty = true;
        } else if let Some(message) = status.message.take() {
            if message == "Game saved" {
                if let Some(mut battle) = world.get_resource_mut::<crate::playtest::Match>() {
                    battle.paused = false;
                }
                return true;
            }
            browser.notice = message;
            browser.dirty = true;
        }
    }
    if browser.directory.is_none() {
        browser.default_description = crate::persistence::current_map_name(world)
            .and_then(|name| name.rsplit(['/', '\\']).next())
            .and_then(|name| Path::new(name).file_stem())
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .into();
        if let Err(error) = browser.refresh(root) {
            browser.notice = error;
            browser.directory = Some(root.to_owned());
        }
    }
    false
}

#[cfg(test)]
mod tests;
