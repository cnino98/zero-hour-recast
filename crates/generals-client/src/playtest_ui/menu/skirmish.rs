//! Original occupied-map slots from `SkirmishGameOptionsMenu` and `GUIUtil`.
use super::{Action, Field, Layer, Menu, ReleaseButton, UiData, at, button, text};
use crate::playtest_ui::{NativeList, window_geometry::WindowRect};
use crate::playtest_ui::{UI_DESIGN_HEIGHT, UI_DESIGN_WIDTH};
use bevy::{prelude::*, ui::FocusPolicy};
use generals_sim::skirmish::OpponentDifficulty;

mod controls;
#[cfg(test)]
mod dropdown_tests;
mod faction_list;
pub(super) mod honors;
mod options;
pub use options::{
    boxes as option_boxes, checkbox as option_checkbox, labels as option_labels,
    thumb as option_thumb, update as update_options,
};
mod name_entry;
#[cfg(local_validation)]
mod name_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/menu/skirmish/name_verification.rs"
    ));
}
#[cfg(local_validation)]
mod options_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/menu/skirmish/options_verification.rs"
    ));
}
pub use name_entry::{input as name_input, presentation as name_presentation};
#[cfg(local_validation)]
mod verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/menu/skirmish/verification.rs"
    ));
}
pub use controls::update as update_setup;
#[cfg(local_validation)]
pub use verification::enable as verify;

// Actions and layer components each retain the same concrete dropdown identity.
#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Dropdown {
    Faction(usize),
    Player(usize),
    Team(usize),
    Color(usize),
    StartingCash,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum OpponentSlot {
    Open,
    Closed,
    Easy,
    Medium,
    Hard,
}

impl OpponentSlot {
    pub const fn difficulty(self) -> Option<OpponentDifficulty> {
        match self {
            Self::Open | Self::Closed => None,
            Self::Easy => Some(OpponentDifficulty::Easy),
            Self::Medium => Some(OpponentDifficulty::Normal),
            Self::Hard => Some(OpponentDifficulty::Hard),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Open => "GUI:Open",
            Self::Closed => "GUI:Closed",
            Self::Easy => "GUI:EasyAI",
            Self::Medium => "GUI:MediumAI",
            Self::Hard => "GUI:HardAI",
        }
    }
}

impl Menu {
    pub fn selected(&self, action: &Action) -> bool {
        match *action {
            Action::ChooseFaction { slot, faction } => self.factions[slot] == faction,
            Action::ChooseOpponent { slot, opponent } => self.opponents[slot] == opponent,
            Action::ChooseTeam { slot, team } => self.teams[slot] == team,
            Action::ChooseColor { slot, color } => self.colors[slot] == color,
            Action::ChooseStartingCash(cash) => self.starting_cash == cash,
            _ => false,
        }
    }

    pub fn enabled(&self, dropdown: Dropdown) -> bool {
        match dropdown {
            Dropdown::Faction(slot)
            | Dropdown::Team(slot)
            | Dropdown::Color(slot)
            | Dropdown::Player(slot)
                if slot >= self.opponents.len() =>
            {
                false
            }
            Dropdown::Faction(slot) | Dropdown::Team(slot) | Dropdown::Color(slot) if slot != 0 => {
                self.opponents[slot].difficulty().is_some()
            }
            _ => true,
        }
    }
}

#[derive(Component)]
pub struct DisabledPart {
    pub dropdown: Dropdown,
    pub image: String,
}

pub(super) fn setup(commands: &mut Commands, data: &UiData, capacity: usize) {
    controls::preview(commands, data);
    let name_entry = name_entry::setup(commands, data);
    local_player_choice(commands, data, name_entry);
    options::setup(commands, data);
    honors::setup(commands, data);
    commands.spawn((
        Layer::SkirmishUnderlying,
        WindowRect(data.windows["SkirmishGameOptionsMenu.wnd:SubParent"]),
        Node {
            border: UiRect::all(px(1)),
            ..at(data.windows["SkirmishGameOptionsMenu.wnd:SubParent"])
        },
        BackgroundColor(Color::srgba_u8(2, 2, 2, 193)),
        BorderColor::all(Color::srgb_u8(47, 55, 168)),
        ZIndex(32),
    ));
    for (window, label, size) in [
        ("StaticTextTitle", "GUI:Skirmish", 20.0),
        ("StaticTextFaction", "GUI:Faction", 14.0),
        ("StaticTextPlayers", "GUI:Players", 14.0),
        ("StaticTextColor", "GUI:Color", 14.0),
        ("StaticTextTeam", "GUI:Team", 14.0),
        ("StaticTextMapPreview", "GUI:MapPreview", 14.0),
        (
            "TextEntryMapDisplay",
            if capacity == 4 {
                "MAP:FallenEmpire"
            } else {
                "MAP:TourneyArena"
            },
            10.0,
        ),
    ] {
        commands.spawn((
            if matches!(window, "StaticTextTitle" | "StaticTextPlayers") {
                Layer::SkirmishUnderlying
            } else {
                Layer::Skirmish
            },
            text(
                if window == "TextEntryMapDisplay" {
                    &data.map_title
                } else {
                    data.label(label)
                },
                size,
            ),
            data.window_fonts
                .window(&format!("SkirmishGameOptionsMenu.wnd:{window}")),
            WindowRect(data.windows[&format!("SkirmishGameOptionsMenu.wnd:{window}")]),
            at(data.windows[&format!("SkirmishGameOptionsMenu.wnd:{window}")]),
            ZIndex(34),
        ));
    }
    for (action, window, label) in [
        (Action::Start, "ButtonStart", "GUI:Start"),
        (Action::SelectMap, "ButtonSelectMap", "GUI:SelectMap"),
        (Action::MainMenu, "ButtonBack", "GUI:GotoMainMenu"),
    ] {
        let layer = if matches!(action, Action::MainMenu) {
            Layer::SkirmishUnderlying
        } else {
            Layer::Skirmish
        };
        button(
            commands,
            data,
            action,
            layer,
            data.windows[&format!("SkirmishGameOptionsMenu.wnd:{window}")],
            data.label(label),
            data.window_fonts
                .window(&format!("SkirmishGameOptionsMenu.wnd:{window}")),
        );
    }
    for slot in 0..crate::settings::skirmish_preferences::MAX_SKIRMISH_SLOTS {
        combo(commands, data, Dropdown::Faction(slot));
        combo(commands, data, Dropdown::Team(slot));
        combo(commands, data, Dropdown::Color(slot));
        if slot > 0 {
            combo(commands, data, Dropdown::Player(slot));
        }
    }
}

// GameWindowManager::gogoGadgetComboBox reserves this width in source creation pixels.
use super::artwork::ENTRY_ARROW_WIDTH as COMBO_ARROW_WIDTH;
// W3DGadgetTextEntryImageDraw uses five source pixels on each text edge.

// Use the native player dropdown arrow beside the
// retained editable name, with AI choices backed by the same occupied slot.
fn local_player_choice(commands: &mut Commands, data: &UiData, name_entry: Entity) {
    let area = data.name_entry.window.area;
    let images =
        ["Enabled", "Hilite", "HiliteSelected"].map(|state| format!("VSliderDownButton{state}"));
    let parent = super::artwork::piece(
        commands,
        data,
        name_entry,
        images.clone(),
        super::artwork::Strip::new(
            name_entry,
            super::artwork::Section::Arrow,
            Vec2::ZERO,
            COMBO_ARROW_WIDTH,
            1.0,
            super::artwork::Family::TextEntry,
        ),
    );
    commands.entity(parent).insert((
        Button,
        FocusPolicy::Block,
        Action::ToggleDropdown(Dropdown::Player(0)),
        ReleaseButton { armed: false },
        Layer::SkirmishPlayer,
        ZIndex(36),
        crate::playtest_ui::MenuButtonPart { parent, images },
    ));
    list(commands, data, Dropdown::Player(0), area);
}

fn combo(commands: &mut Commands, data: &UiData, dropdown: Dropdown) {
    let (window, field, initial) = match dropdown {
        Dropdown::StartingCash => unreachable!("cash has its native option label"),
        Dropdown::Color(slot) => (
            format!("ComboBoxColor{slot}"),
            Field::Color(slot),
            data.label("GUI:???"),
        ),
        Dropdown::Faction(slot) => (
            format!("ComboBoxPlayerTemplate{slot}"),
            Field::Faction(slot),
            data.label("GUI:Random"),
        ),
        Dropdown::Player(slot) => (
            format!("ComboBoxPlayer{slot}"),
            Field::Opponent(slot),
            data.label(if slot == 1 { "GUI:EasyAI" } else { "GUI:Open" }),
        ),
        Dropdown::Team(slot) => (
            format!("ComboBoxTeam{slot}"),
            Field::Team(slot),
            data.label("Team:0"),
        ),
    };
    let area = data.windows[&format!("SkirmishGameOptionsMenu.wnd:{window}")];
    let parent = commands
        .spawn((
            Button,
            Action::ToggleDropdown(dropdown),
            ReleaseButton { armed: false },
            match dropdown {
                Dropdown::Player(_) => Layer::SkirmishPlayer,
                Dropdown::Faction(_) | Dropdown::Team(_) | Dropdown::Color(_) => {
                    Layer::SkirmishSlot
                }
                Dropdown::StartingCash => Layer::SkirmishUnderlying,
            },
            WindowRect(area),
            at(area),
            ZIndex(35),
        ))
        .id();
    combo_art(commands, data, parent, dropdown);
    let clip = super::artwork::entry_clip(commands, parent);
    let label = commands
        .spawn((
            field,
            super::artwork::EntryLabel { parent, clip },
            text(initial, 10.0),
            data.window_fonts
                .window(&format!("SkirmishGameOptionsMenu.wnd:{window}")),
            Node {
                width: percent(100),
                ..default()
            },
            ZIndex(1),
        ))
        .id();
    commands
        .entity(label)
        .insert(TextLayout::justify(Justify::Left).with_no_wrap());
    commands.entity(clip).add_child(label);
    if let Dropdown::Color(slot) = dropdown {
        controls::color_list(commands, data, slot, area);
    } else {
        list(commands, data, dropdown, area);
    }
}

fn combo_art(commands: &mut Commands, data: &UiData, parent: Entity, dropdown: Dropdown) {
    // GameWindowManager::gogoGadgetComboBox reserves 21 source pixels for its arrow.
    let left = data.image_size("TextEntryEnabledLeftEnd").x;
    let right = data.image_size("TextEntryEnabledRightEnd").x;
    let caps = Vec2::new(left, right);
    for (part, section) in [
        ("LeftEnd", super::artwork::Section::Left),
        ("RepeatingCenter", super::artwork::Section::Center),
        ("SmallRepeatingCenter", super::artwork::Section::Remainder),
        ("RightEnd", super::artwork::Section::Right),
        ("Arrow", super::artwork::Section::Arrow),
    ] {
        let (images, disabled) = if part == "Arrow" {
            (
                ["Enabled", "Hilite", "HiliteSelected"]
                    .map(|state| format!("VSliderDownButton{state}")),
                "VSliderDownButtonDisabled".into(),
            )
        } else {
            (
                ["Enabled", "Hilite", "Hilite"].map(|state| format!("TextEntry{state}{part}")),
                format!("TextEntryDisabled{part}"),
            )
        };
        let child = super::artwork::piece(
            commands,
            data,
            parent,
            images,
            super::artwork::Strip::new(
                parent,
                section,
                caps,
                COMBO_ARROW_WIDTH,
                data.image_size("TextEntryEnabledRepeatingCenter").x,
                super::artwork::Family::TextEntry,
            ),
        );
        commands.entity(child).insert(DisabledPart {
            dropdown,
            image: disabled,
        });
    }
}

fn list(commands: &mut Commands, data: &UiData, dropdown: Dropdown, area: Rect) {
    close_list_button(commands, dropdown);
    // GadgetComboBoxInput: 2px row spacing and a 4px border allowance.
    let items: Vec<_> = match dropdown {
        Dropdown::StartingCash => unreachable!("cash list retains native money labels"),
        Dropdown::Color(_) => unreachable!("color lists are rebuilt from available colors"),
        Dropdown::Faction(slot) => std::iter::once((
            Action::ChooseFaction {
                slot,
                faction: None,
            },
            data.label("GUI:Random"),
        ))
        .chain(data.factions.iter().map(|choice| {
            (
                Action::ChooseFaction {
                    slot,
                    faction: Some(choice.faction),
                },
                choice.label.as_str(),
            )
        }))
        .collect(),
        Dropdown::Player(owner) => [
            OpponentSlot::Open,
            OpponentSlot::Closed,
            OpponentSlot::Easy,
            OpponentSlot::Medium,
            OpponentSlot::Hard,
        ]
        .into_iter()
        .filter(|opponent| owner != 0 || *opponent != OpponentSlot::Closed)
        .map(|opponent| {
            (
                Action::ChooseOpponent {
                    slot: owner,
                    opponent,
                },
                if owner == 0 && opponent == OpponentSlot::Open {
                    "Human"
                } else {
                    data.label(opponent.label())
                },
            )
        })
        .collect(),
        Dropdown::Team(slot) => [None, Some(0), Some(1), Some(2), Some(3)]
            .into_iter()
            .map(|team| {
                (
                    Action::ChooseTeam { slot, team },
                    data.label(
                        ["Team:0", "Team:1", "Team:2", "Team:3", "Team:4"]
                            [team.map_or(0, |team| usize::from(team) + 1)],
                    ),
                )
            })
            .collect(),
    };
    if let Dropdown::Faction(slot) = dropdown {
        faction_list::spawn(commands, data, slot, area, items);
        return;
    }
    let row_height = 14.0;
    let count = f32::from(u16::try_from(items.len()).expect("source dropdown item count"));
    let list_height = count * row_height;
    let bounds = Rect::new(
        area.min.x,
        area.max.y,
        area.max.x,
        area.max.y + list_height + 4.0,
    );
    commands.spawn((
        Layer::Dropdown(dropdown),
        NativeList(dropdown),
        FocusPolicy::Block,
        Node {
            border: UiRect::all(px(1)),
            ..at(bounds)
        },
        BackgroundColor(Color::BLACK),
        BorderColor::all(Color::srgb_u8(49, 55, 168)),
        ZIndex(44),
    ));
    for (index, (action, label)) in items.into_iter().enumerate() {
        let offset =
            f32::from(u16::try_from(index).expect("source dropdown item count")) * row_height;
        let top = area.max.y + offset + 2.0;
        row(
            commands,
            data,
            (dropdown, index),
            Rect::new(area.min.x + 2.0, top, area.max.x - 2.0, top + row_height),
            action,
            label,
        );
    }
}

fn row(
    commands: &mut Commands,
    data: &UiData,
    choice: (Dropdown, usize),
    area: Rect,
    action: Action,
    label: &str,
) -> Entity {
    let (dropdown, index) = choice;
    let color = match action {
        Action::ChooseColor {
            color: Some(index), ..
        } => Color::srgb_from_array(data.results.colors[index]),
        _ => Color::srgb_u8(255, 254, 254),
    };
    let parent = commands
        .spawn((
            Button,
            action,
            ReleaseButton { armed: false },
            Layer::Dropdown(dropdown),
            super::keyboard::Choice {
                dropdown,
                index,
                initial: label.chars().next(),
            },
            at(area),
            ZIndex(45),
        ))
        .id();
    let left = data.image_size("ListBoxHiliteItemLeftEnd").x;
    let right = data.image_size("ListBoxHiliteItemRightEnd").x;
    for (image, section) in [
        ("ListBoxHiliteItemLeftEnd", super::artwork::Section::Left),
        (
            "ListBoxHiliteItemRepeatingCenter",
            super::artwork::Section::Center,
        ),
        (
            "ListBoxHiliteItemSmallRepeatingCenter",
            super::artwork::Section::Remainder,
        ),
        ("ListBoxHiliteItemRightEnd", super::artwork::Section::Right),
    ] {
        super::artwork::piece(
            commands,
            data,
            parent,
            [
                "BlackSquare".into(),
                image.into(),
                image.replace("HiliteItem", "HiliteSelectedItem"),
            ],
            super::artwork::Strip::new(
                parent,
                section,
                Vec2::new(left, right),
                0.0,
                data.image_size("ListBoxHiliteItemRepeatingCenter").x,
                super::artwork::Family::ListBox,
            ),
        );
    }
    let child = commands
        .spawn((
            text(label, 10.0),
            dropdown_font(data, dropdown),
            Node {
                width: percent(100),
                ..default()
            },
            ZIndex(1),
        ))
        .id();
    commands
        .entity(child)
        .insert(TextLayout::justify(Justify::Left).with_no_wrap());
    commands.entity(child).insert(TextColor(color));
    commands.entity(parent).add_child(child);
    parent
}

fn dropdown_font(data: &UiData, dropdown: Dropdown) -> crate::control_bar::font_data::WindowFont {
    let name = match dropdown {
        Dropdown::Faction(slot) => format!("ComboBoxPlayerTemplate{slot}"),
        Dropdown::Player(0) => "TextEntryPlayerName".into(),
        Dropdown::Player(slot) => format!("ComboBoxPlayer{slot}"),
        Dropdown::Team(slot) => format!("ComboBoxTeam{slot}"),
        Dropdown::Color(slot) => format!("ComboBoxColor{slot}"),
        Dropdown::StartingCash => "ComboBoxStartingCash".into(),
    };
    data.window_fonts
        .window(&format!("SkirmishGameOptionsMenu.wnd:{name}"))
}

fn close_list_button(commands: &mut Commands, dropdown: Dropdown) {
    commands.spawn((
        Button,
        Action::CloseDropdown,
        Layer::Dropdown(dropdown),
        at(Rect::new(0.0, 0.0, UI_DESIGN_WIDTH, UI_DESIGN_HEIGHT)),
        ZIndex(43),
    ));
}
