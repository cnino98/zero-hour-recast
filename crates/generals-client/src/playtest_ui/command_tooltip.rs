//! Source command popup child windows and physical-pixel text placement.
use super::{Layer, UiData};
use bevy::prelude::*;
pub mod artwork;
mod content;
mod geometry;
mod production;
mod research;
pub use content::Content;
pub use geometry::{align, prepare};
pub(super) use production::description;

#[derive(Component)]
pub struct Panel;

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Name,
    Cost,
    Description,
}

impl Part {
    const fn window(self) -> &'static str {
        match self {
            Self::Name => "ControlBarPopupDescription.wnd:StaticTextName",
            Self::Cost => "ControlBarPopupDescription.wnd:StaticTextCost",
            Self::Description => "ControlBarPopupDescription.wnd:StaticTextDescription",
        }
    }
}

#[derive(Component)]
pub struct Cell(pub Part);

#[derive(Component)]
pub struct Label(pub Part);

#[derive(Component)]
pub struct Hotkey;

#[derive(Component)]
pub struct TitleSpan(bool);

pub(super) fn setup(commands: &mut Commands, data: &UiData) {
    commands.init_resource::<Content>();
    let panel = commands
        .spawn((
            Panel,
            Layer::Game,
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                flex_direction: FlexDirection::Column,
                ..default()
            },
            ZIndex(15),
        ))
        .id();
    artwork::setup(commands, panel, data);
    for part in [Part::Name, Part::Cost, Part::Description] {
        setup_cell(commands, panel, part, data);
    }
}

fn setup_cell(commands: &mut Commands, panel: Entity, part: Part, data: &UiData) {
    let source = data.window_fonts.window(part.window());
    let mut font = source;
    // These auto-height wrappers own the native clip; do not wrap them again
    // in static_text::prepare, whose ordinary WND rectangles have fixed size.
    font.static_centered = None;
    let colors = source
        .static_draw
        .expect("mounted static text draw state")
        .colors(None);
    let cell = commands
        .spawn((
            Cell(part),
            Node {
                width: percent(100),
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                ..default()
            },
            ChildOf(panel),
            ZIndex(1),
        ))
        .id();
    let label = commands
        .spawn((
            Label(part),
            Text::default(),
            TextFont::default(),
            TextLayout::justify(if source.static_wrap_centered {
                Justify::Center
            } else {
                Justify::Left
            }),
            TextColor(colors.text),
            TextShadow {
                color: colors.text_border,
                ..default()
            },
            font,
            Node {
                width: percent(100),
                flex_shrink: 0.0,
                ..default()
            },
            ChildOf(cell),
        ))
        .id();
    if part == Part::Name {
        for hotkey in [true, false] {
            commands.spawn((
                TitleSpan(hotkey),
                TextSpan::default(),
                font,
                TextColor(if hotkey { Color::NONE } else { colors.text }),
                ChildOf(label),
            ));
        }
        commands.spawn((
            Hotkey,
            Text::default(),
            TextFont::default(),
            data.window_fonts.command_popup_hotkey(),
            TextLayout::justify(Justify::Left),
            Node {
                position_type: PositionType::Absolute,
                ..default()
            },
            ChildOf(cell),
            ZIndex(2),
        ));
    }
}

#[cfg(all(test, local_validation))]
mod tests {
    use super::*;
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/command_tooltip.rs"
    ));
}
