//! Native focused-list keys, plus ordinary mouse-open keyboard traversal.
use super::{Action, Dropdown, Menu, Page};
use crate::playtest_ui::release_input::{InputEvent, Releases};
use crate::{control_bar::UiData, playtest_ui::options, source_audio::SourceAudio};
use bevy::{
    input::keyboard::{Key, KeyboardInput},
    prelude::*,
    window::PrimaryWindow,
};

#[derive(Component)]
pub struct Choice {
    pub dropdown: Dropdown,
    pub index: usize,
    pub initial: Option<char>,
}

#[derive(Resource, Default)]
pub struct Selection {
    open: Option<Dropdown>,
    pub entity: Option<Entity>,
    pub reveal: Option<(Dropdown, usize, bool)>,
}

type InputContext<'w> = (
    Option<Res<'w, crate::content::map_selection::MapSelection>>,
    Option<Res<'w, crate::playtest::Match>>,
    Res<'w, UiData>,
);
type InputResources<'w> = (
    Option<ResMut<'w, options::Editor>>,
    Option<ResMut<'w, SourceAudio>>,
    ResMut<'w, ButtonInput<MouseButton>>,
    ResMut<'w, ButtonInput<KeyCode>>,
);

pub fn input(
    mut keys: MessageReader<KeyboardInput>,
    windows: Query<(Entity, &Window), With<PrimaryWindow>>,
    mut menu: ResMut<Menu>,
    context: InputContext<'_>,
    state: (ResMut<Selection>, ResMut<Releases>),
    rows: Query<(Entity, Option<&Choice>, &Action)>,
    extra: InputResources<'_>,
) {
    let (maps, battle, data) = context;
    let (mut selection, mut releases) = state;
    let (mut editor, mut audio, mut mouse, mut key_state) = extra;
    let Ok((window_entity, window)) = windows.single() else {
        return;
    };
    let setup = battle.as_ref().is_none_or(|battle| !battle.in_game())
        && matches!(menu.page, Page::Skirmish)
        && maps.as_ref().is_none_or(|maps| !maps.open);
    if !setup && !menu.options_open {
        keys.clear();
        releases.ordered.clear();
        return;
    }
    // Winit emits WindowEvent and typed keyboard messages. Other Bevy input
    // producers may emit only typed messages; retain their order after clicks.
    let raw: Vec<_> = keys.read().cloned().collect();
    if !releases.window_keys && window.focused {
        releases.ordered.extend(
            raw.into_iter()
                .filter(|event| event.window == window_entity)
                .map(InputEvent::Key),
        );
    }
    while let Some(event) = releases.ordered.pop_front() {
        let native_click = matches!(&event, InputEvent::Click(_));
        let entity = match event {
            InputEvent::Click(entity) => Some(entity),
            InputEvent::Pointer(event) => {
                if menu.options_open
                    && let Some(editor) = editor.as_deref_mut()
                {
                    options::pointer_event(&event, editor, &data, window);
                }
                None
            }
            InputEvent::ListFocus(focus) => {
                releases.focused_list = focus;
                None
            }
            InputEvent::Key(event) => {
                if event.window != window_entity {
                    continue;
                }
                if menu.options_open {
                    if let Some(editor) = editor.as_deref_mut() {
                        options::key_event(&event, editor, &data, &mut key_state);
                    }
                    None
                } else {
                    key(&event, &rows, &menu, &mut selection, &mut releases)
                }
            }
        };
        let Some(entity) = entity else { continue };
        let Ok((_, _, action)) = rows.get(entity) else {
            continue;
        };
        if !activate_owned(
            action,
            &mut menu,
            editor.as_deref_mut(),
            audio.as_deref_mut(),
        ) {
            // The owning lifecycle dispatcher consumes this click. Later input
            // resumes after that transition, rather than overtaking the click.
            if !native_click {
                releases.activate(entity);
            }
            break;
        }
        releases.forget_click(entity);
        mouse.clear_just_pressed(MouseButton::Left);
        mouse.clear_just_released(MouseButton::Left);
    }
    if releases.ordered.is_empty()
        && window.focused
        && menu.options_open
        && let Some(editor) = editor.as_deref_mut()
    {
        options::drag(
            window.physical_cursor_position(),
            mouse.pressed(MouseButton::Left),
            editor,
            &data,
            window,
        );
    }
}

fn activate_owned(
    action: &Action,
    menu: &mut Menu,
    editor: Option<&mut options::Editor>,
    audio: Option<&mut SourceAudio>,
) -> bool {
    if !crate::playtest_ui::menu_action_allowed(menu, action) {
        return false;
    }
    if matches!(action, Action::Graphics(_))
        && menu.options_open
        && let Some(editor) = editor
    {
        return options::activate(action, editor);
    }
    if !menu.options_open
        && matches!(
            action,
            Action::ToggleDropdown(_)
                | Action::ChooseFaction { .. }
                | Action::ChooseOpponent { .. }
                | Action::ChooseTeam { .. }
                | Action::ChooseColor { .. }
                | Action::ChooseStartingCash(_)
                | Action::CloseDropdown
        )
    {
        if let Action::ToggleDropdown(dropdown) = action
            && menu.enabled(*dropdown)
            && let Some(audio) = audio
        {
            audio.ui("GUIClick");
        }
        return super::activate_setup(action, menu);
    }
    false
}

fn key(
    event: &KeyboardInput,
    rows: &Query<(Entity, Option<&Choice>, &Action)>,
    menu: &Menu,
    selection: &mut Selection,
    releases: &mut Releases,
) -> Option<Entity> {
    let mut choices: Vec<_> = rows
        .iter()
        .filter_map(|(entity, choice, action)| {
            let choice = choice?;
            (menu.open == Some(choice.dropdown)
                && match action {
                    Action::ChooseColor { slot, color } => menu.color_available(*slot, *color),
                    _ => true,
                })
            .then_some((entity, choice, action))
        })
        .collect();
    choices.sort_by_key(|(_, choice, _)| choice.index);
    if selection.open != menu.open {
        selection.open = menu.open;
        selection.entity = choices
            .iter()
            .find(|(_, _, action)| menu.selected(action))
            .map(|(entity, _, _)| *entity);
        selection.reveal = None;
        if menu.open.is_none() {
            releases.focused_list = None;
        }
    }
    if event.key_code == KeyCode::Escape && !event.state.is_pressed() {
        return cancel(rows, menu);
    }
    if choices.is_empty() {
        return None;
    }
    let (next, activate) = navigate(
        event,
        &choices,
        selection.entity,
        releases.focused_list != menu.open,
    );
    if activate.is_some() {
        return activate;
    }
    if let Some(index) = next {
        let (entity, choice, _) = choices[index];
        selection.entity = Some(entity);
        selection.reveal = Some((
            choice.dropdown,
            choice.index,
            !matches!(event.key_code, KeyCode::ArrowUp | KeyCode::ArrowDown),
        ));
        if matches!(event.key_code, KeyCode::ArrowUp | KeyCode::ArrowDown)
            && releases.focused_list == menu.open
        {
            return Some(entity);
        }
    }
    None
}

type ChoiceView<'a> = (Entity, &'a Choice, &'a Action);

fn navigate(
    event: &KeyboardInput,
    choices: &[ChoiceView<'_>],
    selected: Option<Entity>,
    accept: bool,
) -> (Option<usize>, Option<Entity>) {
    let current = choices
        .iter()
        .position(|(entity, _, _)| Some(*entity) == selected);
    match event.key_code {
        KeyCode::ArrowUp if event.state.is_pressed() => (
            Some(current.map_or(0, |index| index.saturating_sub(1))),
            None,
        ),
        KeyCode::ArrowDown if event.state.is_pressed() => (
            Some(current.map_or(0, |index| (index + 1).min(choices.len() - 1))),
            None,
        ),
        KeyCode::Enter | KeyCode::Space if !event.state.is_pressed() && accept => (None, selected),
        _ if event.state.is_pressed() => (
            if let Key::Character(text) = &event.logical_key {
                text.chars().next().and_then(|letter| {
                    (1..=choices.len())
                        .map(|offset| {
                            (current.map_or(choices.len() - 1, |index| index) + offset)
                                % choices.len()
                        })
                        .find(|&index| {
                            choices[index]
                                .1
                                .initial
                                .is_some_and(|initial| initial.eq_ignore_ascii_case(&letter))
                        })
                })
            } else {
                None
            },
            None,
        ),
        _ => (None, None),
    }
}

#[cfg(all(test, local_validation))]
mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/menu/keyboard/installed.rs"
    ));
}

fn cancel(rows: &Query<(Entity, Option<&Choice>, &Action)>, menu: &Menu) -> Option<Entity> {
    let action = if menu.confirmation.is_some() {
        Action::CancelConfirmation
    } else if menu.open.is_some() {
        Action::CloseDropdown
    } else {
        Action::MainMenu
    };
    rows.iter().find_map(|(entity, _, candidate)| {
        matches!(
            (&action, candidate),
            (Action::CloseDropdown, Action::CloseDropdown)
                | (Action::MainMenu, Action::MainMenu)
                | (Action::CancelConfirmation, Action::CancelConfirmation)
        )
        .then_some(entity)
    })
}
