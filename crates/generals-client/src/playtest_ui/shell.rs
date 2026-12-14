//! Original shell and skirmish setup operate on menu/catalog data before a Match exists.
#[cfg(all(test, local_validation))]
mod combo_color_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/shell/combo_color_tests.rs"
    ));
}
mod exit;
#[cfg(all(test, local_validation))]
mod exit_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/shell/exit_tests.rs"
    ));
}
#[cfg(all(test, local_validation))]
mod hover_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/shell/hover_tests.rs"
    ));
}
mod loading;
#[cfg(all(test, local_validation))]
mod options_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/shell/options_tests.rs"
    ));
}
#[cfg(any(test, local_validation))]
pub mod verification;
use super::{
    Action, Dropdown, Field, Layer, Menu, UiData,
    menu::{self, Page},
    options,
};
use crate::{content::map_selection::MapSelection, playtest::startup::Shell};
use bevy::prelude::*;

pub fn configure(app: &mut App) {
    app.init_resource::<super::release_input::Releases>()
        .init_resource::<menu::keyboard::Selection>()
        .add_systems(
            PreUpdate,
            super::release_input::collect.after(bevy::ui::UiSystems::Focus),
        );
    app.add_systems(
        Update,
        (
            (
                options::pointer,
                menu::keyboard::input,
                buttons,
                options::update.in_set(options::ApplyOptions),
                super::graphics_update,
                super::graphics_present,
            )
                .chain()
                .run_if(crate::playtest::startup::interactive),
            (
                super::name_input,
                crate::content::map_selection::pointer_input,
                super::setup_controls,
                super::update_options,
            )
                .chain()
                .run_if(resource_exists::<MapSelection>)
                .run_if(crate::playtest::startup::interactive),
            (
                super::update_records,
                super::option_labels,
                super::option_checkbox,
                super::option_boxes,
                super::option_thumb,
                super::name_presentation,
            )
                .chain()
                .run_if(resource_exists::<MapSelection>),
            loading::update,
            update,
            super::appearance,
            (
                crate::content::map_selection::update,
                crate::content::map_selection::update_setup_markers,
                super::update_tooltips,
            )
                .chain(),
        )
            .chain()
            .run_if(crate::playtest::startup::shell_active),
    );
}

pub fn setup(
    mut commands: Commands,
    mut data: ResMut<UiData>,
    mut images: ResMut<Assets<Image>>,
    mut fonts: ResMut<Assets<Font>>,
    maps: Option<Res<MapSelection>>,
    battle: Option<Res<crate::playtest::Match>>,
) {
    super::register_assets(
        &mut commands,
        &mut data,
        &mut images,
        &mut fonts,
        if battle.is_some_and(|battle| battle.simulation.is_shell()) {
            ClearColorConfig::None
        } else {
            ClearColorConfig::Custom(Color::BLACK)
        },
    );
    menu::initialize_shell(&mut commands, &data);
    super::replay_controls::setup(&mut commands, &data);
    if let Some(maps) = maps {
        menu::setup_skirmish(&mut commands, &data, maps.maps[maps.current].capacity);
    }
    loading::setup(&mut commands);
}

pub fn enter_setup(world: &mut World) {
    let mut menu = world.resource_mut::<Menu>();
    menu.page = Page::Skirmish;
    menu.clear_confirmation();
}

pub fn map_capacity(world: &mut World, capacity: usize, initial: bool) {
    let mut menu = world.resource_mut::<Menu>();
    if initial {
        menu.capacity = capacity;
        for start in &mut menu.starts {
            *start = start.filter(|start| *start < capacity);
        }
    } else {
        menu.apply_map(capacity);
    }
}

type ShellControls<'w, 's> = (
    ResMut<'w, crate::source_audio::SourceAudio>,
    ResMut<'w, ButtonInput<MouseButton>>,
    ResMut<'w, options::Editor>,
    ResMut<'w, super::release_input::Releases>,
    exit::Exit<'w, 's>,
);

fn buttons(
    mut query: Query<super::ButtonState<'_>>,
    mut menu: ResMut<Menu>,
    mut shell: ResMut<Shell>,
    controls: ShellControls<'_, '_>,
    mut maps: Option<ResMut<MapSelection>>,
    data: Res<UiData>,
    capture: Option<Res<crate::playtest_view::Capture>>,
) {
    let (mut audio, mut pointer, mut options, mut releases, mut exit) = controls;
    let data = data.into_inner();
    let capture = capture.map(Res::into_inner);
    for (entity, released) in super::button_actions(&mut query, &mut releases) {
        if exit.sent() {
            break;
        }
        let Ok((_, interaction, action, image, release)) = query.get_mut(entity) else {
            continue;
        };
        if !super::menu_action_allowed(&menu, action) {
            continue;
        }
        if super::map_button_disabled(action, maps.as_deref(), None) {
            continue;
        }
        if !released
            && (if release.is_some() {
                releases.pressed(entity)
            } else {
                pointer.just_pressed(MouseButton::Left) && *interaction == Interaction::Pressed
            })
            && !matches!(action, Action::ToggleDropdown(_))
        {
            audio.ui("GUIClick");
        }
        if let Some(mut image) = image {
            image.color = if *interaction == Interaction::Hovered {
                Color::srgb(1.15, 1.15, 1.15)
            } else {
                Color::WHITE
            };
        }
        let activated = if release.is_some() {
            released
        } else {
            interaction.is_changed() && *interaction == Interaction::Pressed
        };
        if !activated {
            continue;
        }
        if matches!(action, Action::ToggleDropdown(_)) {
            audio.ui("GUIClick");
        }
        pointer.clear_just_pressed(MouseButton::Left);
        pointer.clear_just_released(MouseButton::Left);
        if matches!(action, Action::Start | Action::MainMenu)
            && matches!(menu.page, Page::Skirmish)
            && capture.is_none_or(|capture| !capture.is_pending())
        {
            menu.save_seed(data, shell.seed());
        }
        if exit.activate(action, &mut menu)
            || options::activate(action, &mut options)
            || maps
                .as_deref_mut()
                .is_some_and(|maps| maps.activate(action))
            || menu::activate_setup(action, &mut menu)
        {
            continue;
        }
        match action {
            Action::Skirmish => shell.open_setup(),
            Action::Start => shell.start(),
            Action::CancelConfirmation => menu.clear_confirmation(),
            _ => {}
        }
    }
}

fn update(
    menu: Res<Menu>,
    data: Res<UiData>,
    shell: Res<Shell>,
    maps: Option<Res<MapSelection>>,
    options: Option<Res<options::Editor>>,
    mut layers: Query<(&Layer, &mut Visibility), Without<loading::Loading>>,
    mut fields: Query<(&Field, &mut Text, &mut TextColor), Without<loading::Loading>>,
) {
    let menu = menu.into_inner();
    let data = data.into_inner();
    let shell = shell.into_inner();
    let maps = maps.map(Res::into_inner);
    let options = options.map(Res::into_inner);
    let skirmish = matches!(menu.page, Page::Skirmish);
    let chooser = maps.is_some_and(|maps| maps.open);
    for (layer, mut visibility) in &mut layers {
        let visible = !shell.loading()
            && match layer {
                Layer::Shell => true,
                Layer::Menu => matches!(menu.page, Page::Main),
                Layer::MenuLogo => !skirmish && !menu.library_open(),
                Layer::LoadReplay => matches!(menu.page, Page::LoadReplay),
                Layer::Library => menu.library_open(),
                Layer::SinglePlayer => matches!(menu.page, Page::SinglePlayer),
                Layer::Options => {
                    menu.options_open
                        && options.is_none_or(|editor| !editor.confirming_resolution())
                }
                Layer::SkirmishUnderlying | Layer::SkirmishPlayer => skirmish,
                Layer::Skirmish | Layer::SkirmishSlot => skirmish && !chooser,
                Layer::MapSelect => skirmish && chooser,
                Layer::Dropdown(dropdown) => {
                    skirmish
                        && menu.open == Some(*dropdown)
                        && (!chooser
                            || matches!(dropdown, Dropdown::Player(_) | Dropdown::StartingCash))
                }
                Layer::Confirmation(kind) => menu.confirmation == Some(*kind),
                _ => false,
            };
        visibility.set_if_neq(if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (field, text, color) in &mut fields {
        menu.update_setup_field(data, field, text, color);
    }
}
