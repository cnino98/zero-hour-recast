mod commands;
use crate::content::world_data::SOURCE_TO_RENDER;
use commands::{
    ButtonState, button_actions, dispatch_power, menu_action_allowed, power_science_visible,
};
pub use commands::{
    buttons, control_bar_index, dispatch_command, execute_command, selected_command,
};
pub use menu::keyboard::input as setup_keyboard;
pub use menu::{update_pause, update_records, update_tooltips};
pub use options::graphics::{present as graphics_present, update as graphics_update};
pub mod preview_border;
pub mod static_text;
pub mod window_geometry;
use crate::{
    control_bar::{Command, CommandAction, PowerAim, PowerCommand, UiData},
    input::{CommandMode, Mouse},
    playtest::{CameraRig, Match},
};
use bevy::{prelude::*, window::PrimaryWindow};
use generals_sim::skirmish::Faction;

// Original WND CREATIONRESOLUTION and ControlBarScheme ScreenCreationRes canvas.
// Layout projects this design space into the actual runtime window dimensions.
pub const UI_DESIGN_WIDTH: f32 = 800.0;
pub const UI_DESIGN_HEIGHT: f32 = 600.0;

mod cancellation;
mod command_icons;
pub mod command_tooltip;
pub use command_tooltip::artwork::update as align_command_popup_art;
pub mod library;
mod menu;
mod ocl_timer;
pub mod options;
mod release_input;
pub mod replay_controls;
pub use release_input::Releases;
pub mod shell;
mod text_entry;
pub use cancellation::update as cancellation_update;
pub use command_icons::update as update_command_icons;
pub use ocl_timer::update as ocl_timer_update;
#[cfg(all(test, local_validation))]
mod appearance_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/appearance_tests.rs"
    ));
}
#[cfg(test)]
mod changes_tests;
pub mod observer;
mod power_shortcuts;
mod promotion_icon;
mod promotions;
pub mod results;
#[cfg(all(test, local_validation))]
mod selected_command_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/selected_command_tests.rs"
    ));
}
mod shortcuts;
mod superweapon_timers;
mod transport;
pub use menu::artwork;
pub use menu::button as menu_button;
#[cfg(local_validation)]
pub use menu::verify as verify_setup;
use menu::{Confirmation, Page};
pub use menu::{Dropdown, Menu, OpponentSlot, align_art};
pub use menu::{
    name_input, name_presentation, option_boxes, option_checkbox, option_labels, option_thumb,
    update_options, update_setup as setup_controls,
};
pub use promotion_icon::{PromotionIcon, PromotionIconPlugin};
pub use promotions::{
    PromotionTransition, panel as promotion_panel, transition as promotion_transition,
    update as promotion_icons,
};
pub use results::{
    ResultAction, ResultsScreen, keys as result_keys, player_name as result_player_name,
    tick as result_tick, update as result_update,
};
pub use shortcuts::command_keys;
#[cfg(local_validation)]
pub use transport::chinook::prepare as prepare_chinook;
#[cfg(local_validation)]
pub use transport::heal::{
    frame_camera as frame_barracks_healing, prepare as prepare_barracks_healing,
};

#[cfg(local_validation)]
pub use transport::overlord::{frame_camera as frame_overlord_camera, prepare as prepare_overlord};
#[cfg(local_validation)]
pub use transport::verification::{
    prepare as prepare_transports, structure_inventory as verify_structure_inventory,
};

#[derive(Component)]
pub enum Action {
    Observe(Option<usize>),
    Start,
    SinglePlayer,
    LoadReplay,
    Library(library::Action),
    Skirmish,
    MainMenu,
    ExitGame,
    ConfirmExitGame,
    Options,
    OptionsBack,
    Graphics(options::graphics::Action),
    OptionsAccept,
    OptionsDefaults,
    OptionsAlternate,
    OptionsRetaliation,
    OptionsDoubleClickAttackMove,
    SelectMap,
    MapBack,
    MapAccept,
    MapCategory(bool),
    MapRow(usize),
    MapScroll(isize),
    ChooseFaction {
        slot: usize,
        faction: Option<Faction>,
    },
    ToggleDropdown(Dropdown),
    CloseDropdown,
    ChooseOpponent {
        slot: usize,
        opponent: OpponentSlot,
    },
    ChooseTeam {
        slot: usize,
        team: Option<u8>,
    },
    ChooseColor {
        slot: usize,
        color: Option<usize>,
    },
    ChooseStart(usize),
    ChooseStartingCash(u32),
    ToggleSuperweaponLimit,
    ConfirmMenu,
    ConfirmRestart,
    CancelConfirmation,
    Modal,
    Slot(usize),
    PowerShortcut {
        faction: usize,
        slot: usize,
    },
    CancelConstruction,
    OclTimer,
    CancelProduction(Option<(usize, i32)>),
    CancelUpgrade(Option<(usize, usize)>),
    Menu,
    Pause,
    Restart,
    Worker,
    Promotions,
    ClosePromotions,
    Science {
        faction: usize,
        index: usize,
    },
}

#[derive(Component)]
pub enum Field {
    Money,
    MapCapacityError,
    Faction(usize),
    Opponent(usize),
    Team(usize),
    Color(usize),
    Start(usize),
}

#[derive(Component)]
pub enum Picture {
    Bar,
    Portrait,
    Logo,
    Power(u16),
    PowerNeedle,
}

#[derive(Component)]
pub enum Layer {
    ObserverList(usize),
    ObserverInfo,
    Game,
    SuperweaponTimers,
    Results,
    ResultBanner(bool),
    LocalDefeat,
    ObserverQuit,
    Promotions,
    Shell,
    Menu,
    MenuLogo,
    SinglePlayer,
    LoadReplay,
    Library,
    Skirmish,
    SkirmishUnderlying,
    SkirmishPlayer,
    MapSelect,
    SkirmishSlot,
    Dropdown(Dropdown),
    Pause,
    Confirmation(Confirmation),
    Options,
}

#[derive(Component)]
pub struct MenuButtonPart {
    parent: Entity,
    images: [String; 3],
}

#[derive(Component)]
pub struct FontPoints(f32);

#[derive(Component)]
#[require(Interaction)]
pub struct NativeList(Dropdown);

#[derive(Component)]
pub struct ReleaseButton {
    pub(crate) armed: bool,
}

pub fn captures_pointer(
    battle: &Match,
    window: &Window,
    cursor: Vec2,
    data: &UiData,
    transition: &PromotionTransition,
    bar_visible: bool,
) -> bool {
    if !battle.in_game() || battle.paused || battle.simulation.end_game_at.is_some() {
        return true;
    }
    if !bar_visible {
        return false;
    }
    if over_promotions(battle, window, cursor, data, transition) {
        return true;
    }
    let top = data.schemes[control_bar_index(&battle.simulation)]
        .area
        .min
        .y;
    cursor.y >= window.height() * top / UI_DESIGN_HEIGHT
        || power_shortcuts::pointer_over(battle, data, cursor, window)
}

pub fn over_promotions(
    battle: &Match,
    window: &Window,
    cursor: Vec2,
    data: &UiData,
    transition: &PromotionTransition,
) -> bool {
    battle.promotions_open && transition.visible() && {
        let area =
            promotions::panel_area(data, faction_index(battle.simulation.players[0].faction));
        let source = cursor
            / Vec2::new(
                window.width() / UI_DESIGN_WIDTH,
                window.height() / UI_DESIGN_HEIGHT,
            );
        area.contains(source)
    }
}

pub fn setup(
    battle: Res<Match>,
    mut commands: Commands,
    mut data: ResMut<UiData>,
    mut images: ResMut<Assets<Image>>,
    mut fonts: ResMut<Assets<Font>>,
    mut icons: ResMut<Assets<PromotionIcon>>,
) {
    let battle = battle.into_inner();
    register_assets(
        &mut commands,
        &mut data,
        &mut images,
        &mut fonts,
        ClearColorConfig::None,
    );
    let data = data.into_inner();
    let scheme = &data.schemes[0];
    commands.spawn((
        Picture::Bar,
        Layer::Game,
        data.image(&scheme.background),
        at(scheme.area),
        ZIndex(1),
    ));
    commands.spawn((
        Picture::Logo,
        Layer::Game,
        data.image(&scheme.logo),
        window_geometry::WindowRect(data.windows["ControlBar.wnd:RightHUD"]),
        at(data.windows["ControlBar.wnd:RightHUD"]),
        ZIndex(3),
    ));
    commands.spawn((
        Button,
        Picture::Portrait,
        Layer::Game,
        data.image(&data.units[0].portrait),
        window_geometry::WindowRect(data.windows["ControlBar.wnd:CameoWindow"]),
        at(data.windows["ControlBar.wnd:CameoWindow"]),
        ZIndex(4),
    ));
    let money_font = data.window_fonts.window("ControlBar.wnd:MoneyDisplay");
    commands.spawn((
        Field::Money,
        crate::render::frame_stats::MoneyField,
        Layer::Game,
        text("", money_font.points),
        money_font,
        window_geometry::WindowRect(scheme.money),
        at(scheme.money),
        ZIndex(4),
    ));
    for index in 0..47 {
        commands.spawn((
            Picture::Power(index),
            Layer::Game,
            data.image("PowerPointG"),
            at(scheme.power),
            ZIndex(4),
        ));
    }
    commands.spawn((
        Picture::PowerNeedle,
        Layer::Game,
        data.image("PowerBarSlider"),
        at(scheme.power),
        ZIndex(5),
    ));
    command_icons::setup(&mut commands, data, &mut icons);
    power_shortcuts::setup(&mut commands, data, &mut icons);
    superweapon_timers::setup(&mut commands, data);
    cancellation::setup(&mut commands, data, &mut icons);
    ocl_timer::setup(&mut commands, data, &mut icons);
    commands.spawn((
        Button,
        Action::Pause,
        Layer::Game,
        data.image(&scheme.options[0]),
        at(scheme.options_area),
        ZIndex(5),
    ));
    commands.spawn((
        Button,
        Action::Worker,
        Layer::Game,
        data.image(&scheme.worker[0]),
        at(scheme.worker_area),
        ZIndex(5),
    ));
    tooltip(&mut commands, data);
    menu::setup(&mut commands, data, battle);
    replay_controls::setup(&mut commands, data);
    promotions::setup(&mut commands, data, &mut icons);
    results::setup(&mut commands, data);
    observer::setup(&mut commands, data, &mut icons);
}

fn register_assets(
    commands: &mut Commands,
    data: &mut UiData,
    images: &mut Assets<Image>,
    fonts: &mut Assets<Font>,
    clear_color: ClearColorConfig,
) {
    register_camera(commands, clear_color);
    data.window_fonts.register(fonts);
    if let Some(font) = data.tooltips.ready_font.take() {
        data.tooltips.handle = fonts.add(font);
    }
    for (name, image) in std::mem::take(&mut data.textures) {
        data.handles.insert(name, images.add(image));
    }
    if let Some(font) = data.font.take() {
        data.font_handle = fonts.add(font);
    }
    if let Some(font) = data.serif_font.take() {
        data.serif_handle = fonts.add(font);
    }
    if let Some(countdown) = data
        .power_shortcuts
        .as_mut()
        .map(|shortcuts| &mut shortcuts.countdown)
    {
        if let Some(font) = countdown.normal_font.take() {
            countdown.normal_handle = fonts.add(font);
        }
        if let Some(font) = countdown.ready_font.take() {
            countdown.ready_handle = fonts.add(font);
        }
        countdown.ellipsis_handle = countdown
            .ellipsis_font
            .take()
            .map_or_else(|| countdown.normal_handle.clone(), |font| fonts.add(font));
    }
}

fn register_camera(commands: &mut Commands, clear_color: ClearColorConfig) {
    commands.spawn(crate::render::source_ui::camera(clear_color));
}

fn tooltip(commands: &mut Commands, data: &UiData) {
    command_tooltip::setup(commands, data);
}

pub fn at(rect: Rect) -> Node {
    // ControlBarScheme scales each axis from its 800×600 creation resolution.
    Node {
        position_type: PositionType::Absolute,
        left: percent(rect.min.x / (UI_DESIGN_WIDTH / 100.0)),
        top: percent(rect.min.y / (UI_DESIGN_HEIGHT / 100.0)),
        width: percent(rect.width() / (UI_DESIGN_WIDTH / 100.0)),
        height: percent(rect.height() / (UI_DESIGN_HEIGHT / 100.0)),
        ..default()
    }
}

pub fn text(value: &str, size: f32) -> impl Bundle {
    (
        Text::new(value),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(Color::srgb(0.99, 0.99, 0.99)),
        TextLayout::justify(Justify::Center),
        FontPoints(size),
    )
}

const fn faction_index(faction: Faction) -> usize {
    match faction {
        Faction::Usa | Faction::UsaAirForce | Faction::UsaLaser | Faction::UsaSuperweapon => 0,
        Faction::China | Faction::ChinaTank | Faction::ChinaInfantry | Faction::ChinaNuke => 1,
        Faction::Gla | Faction::GlaToxin | Faction::GlaDemolition | Faction::GlaStealth => 2,
        Faction::Civilian => panic!("Neutral has no player control bar"),
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct UiUpdate<'w> {
    preferences: Option<Res<'w, crate::settings::options_preferences::Preferences>>,
    data: Res<'w, UiData>,
    menu: Res<'w, Menu>,
    screen: Res<'w, ResultsScreen>,
    pointer: Res<'w, Mouse>,
    timings: Option<Res<'w, crate::render::render_performance::Timings>>,
    controls: Option<Res<'w, replay_controls::Controls>>,
    options: Option<Res<'w, options::Editor>>,
    tooltip_content: ResMut<'w, command_tooltip::Content>,
}

pub fn update(
    battle: Res<Match>,
    ui: UiUpdate,
    mut layers: Query<(&Layer, &mut Visibility)>,
    portraits: Query<(&Picture, &Interaction)>,
    mut actions: Query<(&Action, &Interaction, Option<&mut ImageNode>, &mut Node)>,
    mut fields: Query<(&Field, &mut Text, &mut Node, &mut TextColor), Without<Action>>,
    maps: Option<Res<crate::content::map_selection::MapSelection>>,
) {
    let UiUpdate {
        preferences,
        data,
        menu,
        screen,
        pointer,
        timings,
        controls,
        options,
        mut tooltip_content,
    } = ui;
    let _span = timings.map(|timings| timings.into_inner().span("main_ui_labels"));
    let battle = battle.into_inner();
    let data = data.into_inner();
    let menu = menu.into_inner();
    let maps = maps.map(Res::into_inner);
    update_layers(
        battle,
        menu,
        &screen,
        maps,
        controls.as_deref(),
        options.as_deref(),
        &mut layers,
    );
    let mut tooltip = selection_tooltip(battle, data, &portraits);
    update_actions(battle, data, &pointer, &mut actions, &mut tooltip);
    tooltip_content.set_if_neq(if battle.paused {
        command_tooltip::Content::default()
    } else {
        tooltip
    });
    for (field, mut text, mut node, color) in &mut fields {
        if matches!(field, Field::Money) {
            let money = money_field(battle, data, preferences.as_deref(), &mut node);
            text.reborrow()
                .map_unchanged(|text| &mut text.0)
                .set_if_neq(money);
        } else {
            menu.update_setup_field(data, field, text, color);
        }
    }
}

fn money_field(
    battle: &Match,
    data: &UiData,
    preferences: Option<&crate::settings::options_preferences::Preferences>,
    node: &mut Node,
) -> String {
    // Native static text owns the wrapper's clip and integer alignment.
    node.display = if battle.resource_owner().is_some() {
        Display::Flex
    } else {
        Display::None
    };
    battle.resource_owner().map_or_else(String::new, |owner| {
        let player = &battle.simulation.players[owner];
        let show_income = (data.hud.allow_player_income || !battle.local_player_active())
            && preferences.is_some_and(
                crate::settings::options_preferences::Preferences::show_money_per_minute,
            );
        crate::render::frame_stats::money_label(
            data,
            player.cash,
            show_income.then(|| player.cash_per_minute()),
        )
    })
}

fn update_actions(
    battle: &Match,
    data: &UiData,
    pointer: &Mouse,
    actions: &mut Query<(&Action, &Interaction, Option<&mut ImageNode>, &mut Node)>,
    tooltip: &mut command_tooltip::Content,
) {
    let simulation = &battle.simulation;
    let scheme = &data.schemes[control_bar_index(simulation)];
    for (action, interaction, image, mut node) in actions {
        if *interaction != Interaction::None
            && let Some(description) = action_tooltip(action, battle, data)
        {
            *tooltip = description;
        }
        let Some(mut image) = image else {
            continue;
        };
        let state = match interaction {
            Interaction::None => 0,
            Interaction::Hovered => 1,
            Interaction::Pressed => 2,
        };
        let appearance = match *action {
            Action::Promotions => Some((
                &scheme.general[if battle.local_player_active() {
                    state
                } else {
                    3
                }],
                scheme.general_area,
            )),
            Action::Pause => Some((&scheme.options[state], scheme.options_area)),
            Action::Worker => {
                let state = if pointer.idle_workers.is_empty() {
                    3
                } else {
                    state
                };
                Some((&scheme.worker[state], scheme.worker_area))
            }
            _ => None,
        };
        if let Some((name, area)) = appearance {
            set_image(&mut image, data.image(name));
            let mut next = at(area);
            if matches!(action, Action::Worker) && battle.resource_owner().is_none() {
                next.display = Display::None;
            }
            node.set_if_neq(next);
        }
    }
}

fn action_tooltip(
    action: &Action,
    battle: &Match,
    data: &UiData,
) -> Option<command_tooltip::Content> {
    match *action {
        Action::Science { faction, index }
            if battle.promotions_open
                && faction == data.source_faction_index(battle.simulation.players[0].faction) =>
        {
            let science = &data.promotions.buttons[faction][index];
            let cost = data
                .label("TOOLTIP:ScienceCost")
                .replace("%d", &science.cost.to_string());
            let mut content = command_tooltip::Content::new(&science.label, &science.description);
            content.hotkey = science.label_hotkey;
            if science.cost > 0 {
                content.cost = cost;
            }
            Some(content)
        }
        Action::Promotions => {
            let mut content = command_tooltip::Content::new(
                data.label("CONTROLBAR:GeneralsExperienceMenu"),
                data.label("CONTROLBAR:GeneralsExperienceMenuDescription"),
            );
            content.hotkey = data.promotions.label_hotkey;
            Some(content)
        }
        Action::Slot(slot) => {
            let command = selected_command(battle, data, slot)?;
            Some(command_tooltip::description(command, battle, data))
        }
        Action::CancelConstruction => Some(command_tooltip::description(
            &data.cancel_construction,
            battle,
            data,
        )),
        Action::OclTimer => {
            let command = ocl_timer::command(battle, data)?;
            Some(command_tooltip::description(command, battle, data))
        }
        Action::PowerShortcut { faction, slot } => {
            let command = power_shortcuts::command(battle, data, faction, slot)?;
            let (label, description, hotkey) = command_icons::power_text(battle, data, command);
            let mut content = command_tooltip::Content::new(label, description);
            content.hotkey = hotkey;
            Some(content)
        }
        _ => None,
    }
}

fn update_layers(
    battle: &Match,
    menu: &Menu,
    screen: &ResultsScreen,
    maps: Option<&crate::content::map_selection::MapSelection>,
    controls: Option<&replay_controls::Controls>,
    options: Option<&options::Editor>,
    layers: &mut Query<(&Layer, &mut Visibility)>,
) {
    for (layer, mut visibility) in layers {
        let visible = match layer {
            Layer::Options => {
                menu.options_open && options.is_none_or(|editor| !editor.confirming_resolution())
            }
            Layer::ObserverList(index) => {
                battle.started
                    && !screen.scores()
                    && !battle.local_player_active()
                    && battle.observer_look_at_player.is_none()
                    && *index < battle.observer_players.len()
            }
            Layer::ObserverInfo => {
                battle.started
                    && !screen.scores()
                    && !battle.local_player_active()
                    && battle.observer_look_at_player.is_some()
            }
            Layer::Game | Layer::SuperweaponTimers => battle.started && !screen.scores(),
            Layer::Results => battle.started && screen.scores(),
            Layer::ResultBanner(victorious) => battle.started && screen.banner(*victorious),
            Layer::LocalDefeat => battle.started && screen.local_defeat(),
            Layer::ObserverQuit => battle.started && screen.observer_quit(),
            Layer::Promotions => {
                battle.started
                    && !battle.paused
                    && battle.promotions_open
                    && battle.local_player_active()
                    && battle.simulation.end_game_at.is_none()
            }
            Layer::Shell => !battle.started,
            Layer::Menu => !battle.started && matches!(menu.page, Page::Main),
            Layer::MenuLogo => {
                !battle.started && !matches!(menu.page, Page::Skirmish) && !menu.library_open()
            }
            Layer::LoadReplay => !battle.started && matches!(menu.page, Page::LoadReplay),
            Layer::Library => menu.library_open(),
            Layer::SinglePlayer => !battle.started && matches!(menu.page, Page::SinglePlayer),
            Layer::SkirmishUnderlying | Layer::SkirmishPlayer => {
                !battle.started && matches!(menu.page, Page::Skirmish)
            }
            Layer::Skirmish | Layer::SkirmishSlot => {
                !battle.started
                    && matches!(menu.page, Page::Skirmish)
                    && maps.is_none_or(|maps| !maps.open)
            }
            Layer::MapSelect => {
                !battle.started
                    && matches!(menu.page, Page::Skirmish)
                    && maps.is_some_and(|maps| maps.open)
            }
            Layer::Dropdown(dropdown) => {
                !battle.started
                    && (maps.is_none_or(|maps| !maps.open)
                        || matches!(dropdown, Dropdown::Player(_) | Dropdown::StartingCash))
                    && matches!(menu.page, Page::Skirmish)
                    && menu.open == Some(*dropdown)
            }
            Layer::Pause => {
                !menu.library_open() && battle.started && battle.paused && !screen.scores()
            }
            Layer::Confirmation(kind) => {
                menu.confirmation == Some(*kind)
                    && if matches!(
                        kind,
                        Confirmation::MapUnavailable | Confirmation::TooManyPlayers
                    ) {
                        !battle.started
                    } else {
                        battle.started && battle.paused
                    }
            }
        };
        let visible = visible
            && (controls.is_none_or(replay_controls::Controls::bar_visible)
                || !matches!(
                    layer,
                    Layer::Game | Layer::Promotions | Layer::ObserverList(_) | Layer::ObserverInfo
                ));
        visibility.set_if_neq(if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

fn selection_tooltip(
    battle: &Match,
    data: &UiData,
    portraits: &Query<(&Picture, &Interaction)>,
) -> command_tooltip::Content {
    if portraits.iter().any(|(picture, interaction)| {
        matches!(picture, Picture::Portrait) && *interaction == Interaction::Hovered
    }) && let Some(unit) = battle
        .selected
        .first()
        .and_then(|&id| battle.simulation.entities.get(id))
        .filter(|unit| unit.alive())
    {
        return command_tooltip::Content::new(
            &data.units[unit.type_index].name,
            format!("{:.0} / {:.0}", unit.health, unit.max_health),
        );
    }
    command_tooltip::Content::default()
}

fn show_portrait(
    game: &generals_sim::skirmish::Skirmish,
    unit: &generals_sim::skirmish::Entity,
    ui: &crate::control_bar::UnitUi,
) -> bool {
    (unit.owner == 0
        || !game.catalog[unit.type_index]
            .kind_of
            .iter()
            .any(|kind| kind == "SHOW_PORTRAIT_WHEN_CONTROLLED"))
        && (unit.queue.is_empty()
            || !game.player_active(0)
            || game
                .slots
                .first()
                .is_some_and(|slot| slot.difficulty.is_some()))
        && !ui.portrait.is_empty()
}

pub fn pictures(
    battle: Res<Match>,
    data: Res<UiData>,
    mut pictures: Query<(&Picture, &mut ImageNode, &mut Node), Without<Action>>,
) {
    let battle = battle.into_inner();
    let data = data.into_inner();
    let simulation = &battle.simulation;
    let scheme = &data.schemes[control_bar_index(simulation)];
    let selected = battle
        .selected
        .first()
        .and_then(|&id| simulation.entities.get(id))
        .filter(|unit| unit.alive());
    let (production, consumption) = power(battle);
    let show_power = battle
        .resource_owner()
        .is_some_and(|owner| simulation.players[owner].faction != Faction::Gla);
    for (picture, mut image, mut node) in &mut pictures {
        match *picture {
            Picture::Bar => {
                set_image(&mut image, data.image(&scheme.background));
                node.set_if_neq(at(scheme.area));
            }
            Picture::Logo => {
                set_image(&mut image, data.image(&scheme.logo));
                node.reborrow()
                    .map_unchanged(|node| &mut node.display)
                    .set_if_neq(if selected.is_none() {
                        Display::Flex
                    } else {
                        Display::None
                    });
            }
            Picture::Portrait => {
                node.reborrow()
                    .map_unchanged(|node| &mut node.display)
                    .set_if_neq(
                        if selected.is_some_and(|unit| {
                            show_portrait(simulation, unit, &data.units[unit.type_index])
                        }) {
                            Display::Flex
                        } else {
                            Display::None
                        },
                    );
                if let Some(unit) =
                    selected.filter(|unit| !data.units[unit.type_index].portrait.is_empty())
                {
                    set_image(
                        &mut image,
                        data.image(&data.units[unit.type_index].portrait),
                    );
                }
            }
            Picture::Power(index) => {
                let width = data.image_size("PowerPointG").x;
                let start = f32::from(index) * width;
                let range = power_range(production, data) * scheme.power.width();
                let image_name = if consumption > production {
                    "PowerPointR"
                } else if consumption > production - f32::from(data.power_yellow) {
                    "PowerPointY"
                } else {
                    "PowerPointG"
                };
                set_image(&mut image, data.image(image_name));
                let mut next = at(Rect::new(
                    scheme.power.min.x + start,
                    scheme.power.min.y,
                    scheme.power.min.x + (start + width).min(range),
                    scheme.power.max.y,
                ));
                next.display = if start < range && show_power {
                    Display::Flex
                } else {
                    Display::None
                };
                node.set_if_neq(next);
            }
            Picture::PowerNeedle => {
                let size = data.image_size("PowerBarSlider");
                let consumption = if (consumption - 1.0).abs() < f32::EPSILON {
                    1.5
                } else {
                    consumption
                };
                let position = power_range(consumption, data) * scheme.power.width();
                let half_width = size.x * 0.5;
                let x = (position - half_width).clamp(0.0, scheme.power.width() - size.x);
                let mut next = at(Rect::from_corners(
                    Vec2::new(scheme.power.min.x + x, scheme.power.max.y - size.y),
                    Vec2::new(scheme.power.min.x + x + size.x, scheme.power.max.y),
                ));
                next.display = if production > 0.0 && show_power {
                    Display::Flex
                } else {
                    Display::None
                };
                node.set_if_neq(next);
            }
        }
    }
}

fn power(battle: &Match) -> (f32, f32) {
    battle.resource_owner().map_or((0.0, 0.0), |owner| {
        battle.simulation.players[owner].energy()
    })
}

fn power_range(value: f32, data: &UiData) -> f32 {
    // W3DPowerDraw uses logarithmic production and consumption markers.
    if value <= 0.0 {
        0.0
    } else {
        (value.log(data.power_base) / data.power_intervals).clamp(0.0, 1.0)
    }
}

type FontLabels<'w, 's> = Query<
    'w,
    's,
    (
        AnyOf<(
            &'static FontPoints,
            &'static crate::control_bar::font_data::WindowFont,
        )>,
        &'static mut TextFont,
        &'static mut bevy::text::LineHeight,
        Option<&'static promotions::SerifFont>,
    ),
>;

fn update_fonts(data: &UiData, window: &Window, fonts: &mut FontLabels) {
    let render = window.physical_size().as_vec2();
    let output_scale = 1.0 / window.scale_factor();
    for ((size, source), mut font, mut line, serif) in fonts {
        if let Some(source) = source {
            data.window_fonts
                .apply(source, render, output_scale, &mut font, &mut line);
            continue;
        }
        let Some(size) = size else { continue };
        let handle = if serif.is_some() {
            data.serif_handle.clone()
        } else {
            data.font_handle.clone()
        };
        set_font(
            &mut font,
            handle,
            size.0 * window.height() / UI_DESIGN_HEIGHT,
        );
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct UiAppearance<'w, 's> {
    disabled_library: Query<'w, 's, (), With<library::DisabledButton>>,
    data: Res<'w, UiData>,
    menu: Res<'w, Menu>,
    battle: Option<Res<'w, Match>>,
    timings: Option<Res<'w, crate::render::render_performance::Timings>>,
    keyboard: Option<Res<'w, menu::keyboard::Selection>>,
    releases: Option<Res<'w, Releases>>,
}

pub fn appearance(
    resources: UiAppearance,
    maps: Option<Res<crate::content::map_selection::MapSelection>>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut fonts: FontLabels,
    interactions: Query<(&Action, &Interaction, Option<&observer::RightPress>)>,
    lists: Query<(&NativeList, &Interaction)>,
    mut parts: Query<(&MenuButtonPart, Option<&menu::DisabledPart>, &mut ImageNode)>,
) {
    let UiAppearance {
        disabled_library,
        data,
        menu,
        battle,
        timings,
        keyboard,
        releases,
    } = resources;
    let _span = timings.map(|timings| timings.into_inner().span("main_ui_appearance"));
    let battle = battle.map(Res::into_inner);
    let maps = maps.map(Res::into_inner);
    let data = data.into_inner();
    let menu = menu.into_inner();
    let window = window.into_inner();
    update_fonts(data, window, &mut fonts);
    let pointer = releases.as_deref().is_none_or(Releases::pointer_highlights);
    let row_hovered = pointer
        && interactions.iter().any(|(action, interaction, _)| {
            *interaction != Interaction::None
                && row_dropdown(action).is_some_and(|list| menu.open == Some(list))
        });
    let list_hovered = row_hovered
        || pointer
            && lists.iter().any(|(list, interaction)| {
                menu.open == Some(list.0) && *interaction != Interaction::None
            });
    for (part, disabled, mut image) in &mut parts {
        if disabled_library.contains(part.parent)
            || interactions
                .get(part.parent)
                .is_ok_and(|(action, _, _)| map_button_disabled(action, maps, battle))
        {
            let mut next = data.image(&part.images[0].replacen("Buttons-", "Buttons-Disabled-", 1));
            next.image_mode = image.image_mode.clone();
            set_image(&mut image, next);
            continue;
        }
        if let Some(disabled) = disabled
            && !menu.enabled(disabled.dropdown)
        {
            let mut next = data.image(&disabled.image);
            next.image_mode = image.image_mode.clone();
            set_image(&mut image, next);
            continue;
        }
        let state = match interactions.get(part.parent) {
            Ok((action, interaction, _)) if row_dropdown(action).is_some() => {
                // Requested pointer-row feedback is visual only; native selection
                // still commits through the existing release dispatch.
                if pointer && *interaction != Interaction::None {
                    2
                } else if row_hovered {
                    0
                } else if keyboard
                    .as_ref()
                    .and_then(|keyboard| keyboard.entity)
                    .map_or_else(|| menu.selected(action), |entity| entity == part.parent)
                {
                    1 + usize::from(list_hovered)
                } else {
                    0
                }
            }
            Ok((_, _, Some(observer::RightPress(true))) | (_, Interaction::Pressed, _)) => 2,
            Ok((_, Interaction::Hovered, _)) => 1,
            _ => 0,
        };
        let mut next = data.image(&part.images[state]);
        next.image_mode = image.image_mode.clone();
        set_image(&mut image, next);
    }
}

fn map_button_disabled(
    action: &Action,
    maps: Option<&crate::content::map_selection::MapSelection>,
    battle: Option<&Match>,
) -> bool {
    maps.is_some_and(|maps| {
        (matches!(action, Action::Start)
            && if battle.is_some_and(|battle| !battle.simulation.is_shell()) {
                !maps.maps[maps.current].admission.is_verified()
            } else {
                maps.maps[maps.current].admission.rejection().is_some()
            })
            || (maps.open && matches!(action, Action::MainMenu))
    })
}

const fn row_dropdown(action: &Action) -> Option<Dropdown> {
    match *action {
        Action::ChooseFaction { slot, .. } => Some(Dropdown::Faction(slot)),
        Action::ChooseOpponent { slot, .. } => Some(Dropdown::Player(slot)),
        Action::ChooseTeam { slot, .. } => Some(Dropdown::Team(slot)),
        Action::ChooseColor { slot, .. } => Some(Dropdown::Color(slot)),
        Action::ChooseStartingCash(_) => Some(Dropdown::StartingCash),
        _ => None,
    }
}

fn set_font(font: &mut Mut<TextFont>, handle: Handle<Font>, size: f32) {
    let mut next = font.clone();
    next.font_size = FontSize::Px(size);
    next.font = FontSource::Handle(handle);
    font.set_if_neq(next);
}

pub fn set_image(image: &mut Mut<ImageNode>, next: ImageNode) {
    if image.image != next.image
        || image.color != next.color
        || image.rect != next.rect
        || image.texture_atlas != next.texture_atlas
        || image.flip_x != next.flip_x
        || image.flip_y != next.flip_y
        || image.image_mode != next.image_mode
        || image.visual_box != next.visual_box
    {
        **image = next;
    }
}

fn overcharge_selected(battle: &mut Match) {
    for id in battle.command_message_members() {
        if crate::input::locally_controlled(battle, id)
            && let Err(error) = battle.simulation.toggle_overcharge(id)
        {
            eprintln!("Overcharge command rejected: {error}");
        }
    }
}

#[cfg(local_validation)]
pub use results::{Cell as ResultCell, Label as ResultLabel};
