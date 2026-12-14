//! Native chooser list cells, progress badges and row highlight artwork.
use super::{
    Action, Labels, Layer, MapSelection, Part, ROW_HEIGHT, ROWS, ReleaseButton, UiData, WindowRect,
    at, scrollbar, text,
};
use bevy::prelude::*;

pub(super) fn setup(commands: &mut Commands, data: &UiData) {
    let window = |name: &str| data.windows[&format!("SkirmishMapSelectMenu.wnd:{name}")];
    let list = window("ListboxMap");
    commands.spawn((
        Layer::MapSelect,
        WindowRect(list),
        Node {
            border: UiRect::all(px(1)),
            ..at(list)
        },
        BackgroundColor(Color::srgba_u8(0, 0, 0, 126)),
        BorderColor::all(Color::srgb_u8(49, 55, 168)),
        ZIndex(47),
    ));
    let content = commands
        .spawn((
            Layer::MapSelect,
            Part::Content,
            ImageNode {
                color: Color::NONE,
                ..default()
            },
            Node {
                overflow: Overflow::clip(),
                ..at(Rect::new(
                    list.min.x + 2.0,
                    list.min.y + 2.0,
                    list.max.x - 23.0,
                    list.max.y - 2.0,
                ))
            },
            ZIndex(48),
        ))
        .id();
    rows(commands, data, list, content, 0..=ROWS);
    scrollbar(commands, data, list);
}

pub(super) fn rows(
    commands: &mut Commands,
    data: &UiData,
    list: Rect,
    content: Entity,
    range: std::ops::RangeInclusive<usize>,
) {
    for row in range {
        let top = f32::from(u16::try_from(row).expect("original visible rows")) * ROW_HEIGHT;
        let parent = commands
            .spawn((
                // GadgetListBoxInput selects on GWM_LEFT_UP.
                Part::Row(row),
                Layer::MapSelect,
                Button,
                Action::MapRow(0),
                ReleaseButton { armed: false },
                data.image("ListBoxHiliteSelectedItemRepeatingCenter"),
                Node {
                    position_type: PositionType::Absolute,
                    left: percent(0),
                    top: percent(top / (list.height() - 4.0) * 100.0),
                    width: percent(100),
                    height: percent(ROW_HEIGHT / (list.height() - 4.0) * 100.0),
                    ..default()
                },
                ZIndex(48),
            ))
            .id();
        commands.entity(content).add_child(parent);
        let label = commands
            .spawn((
                text("", 13.0),
                data.window_fonts
                    .window("SkirmishMapSelectMenu.wnd:ListboxMap"),
                Node {
                    position_type: PositionType::Absolute,
                    left: percent(5),
                    width: percent(95),
                    height: percent(100),
                    overflow: Overflow::clip(),
                    ..default()
                },
                ZIndex(1),
            ))
            .insert(TextLayout::justify(Justify::Left).with_no_wrap())
            .id();
        commands.entity(parent).add_child(label);
        let badge = commands
            .spawn((
                Part::Badge(row),
                ImageNode::default(),
                Node::default(),
                ZIndex(1),
            ))
            .id();
        commands.entity(parent).add_child(badge);
        row_art(commands, data, parent, row);
    }
}

fn row_art(commands: &mut Commands, data: &UiData, parent: Entity, row: usize) {
    use crate::playtest_ui::artwork::{Section, Strip, piece};
    let caps = Vec2::new(
        data.image_size("ListBoxHiliteItemLeftEnd").x,
        data.image_size("ListBoxHiliteItemRightEnd").x,
    );
    for (part, section) in [
        ("LeftEnd", Section::Left),
        ("RepeatingCenter", Section::Center),
        ("SmallRepeatingCenter", Section::Remainder),
        ("RightEnd", Section::Right),
    ] {
        let image = format!("ListBoxHiliteItem{part}");
        let child = piece(
            commands,
            data,
            parent,
            std::array::from_fn(|_| image.clone()),
            Strip::new(
                parent,
                section,
                caps,
                0.0,
                data.image_size("ListBoxHiliteItemRepeatingCenter").x,
                crate::playtest_ui::artwork::Family::ListBox,
            ),
        );
        commands
            .entity(child)
            .remove::<crate::playtest_ui::MenuButtonPart>()
            .insert((Part::RowArt(row, part), Layer::MapSelect));
    }
}

pub(super) fn render_row(
    row: usize,
    selection: &MapSelection,
    (node, image): (&mut Node, &mut ImageNode),
    (action, children): (Option<Mut<Action>>, Option<&Children>),
    labels: &mut Labels,
) -> bool {
    if row > selection.visible_rows() {
        return false;
    }
    let geometry = selection.geometry.expect("configured chooser");
    let top_pixels =
        f32::from(u16::try_from(selection.top).expect("source map count")) * geometry.row_height;
    let offset = selection.display_pos - top_pixels;
    let row_pixels =
        f32::from(u16::try_from(row).expect("visible source rows")) * geometry.row_height;
    node.left = px(-1.0 / geometry.dpi);
    node.top = px((row_pixels - offset + 3.0) / geometry.dpi);
    node.width = px((geometry.list.width() - 21.0).max(0.0) / geometry.dpi);
    node.height = px(geometry.row_height / geometry.dpi);
    let visible_row = selection.top + row;
    let Some(index) = selection.index(visible_row) else {
        return false;
    };
    let Some(map) = selection.maps.get(index) else {
        return false;
    };
    if let Some(mut action) = action {
        *action = Action::MapRow(visible_row);
    }
    image.color = Color::NONE;
    if let Some(children) = children {
        for child in children.iter() {
            if let Ok((mut text, mut color, mut label_node)) = labels.get_mut(child) {
                let column = ((geometry.list.width() - 21.0).max(0.0) * 0.05).trunc();
                label_node.left = px((column + 5.0) / geometry.dpi);
                label_node.width =
                    px((geometry.list.width() - 21.0 - column - 5.0).max(0.0) / geometry.dpi);
                text.0.clone_from(&map.title);
                color.0 = if map.admission.rejection().is_none() {
                    Color::srgb_u8(254, 254, 254)
                } else {
                    Color::srgb_u8(192, 192, 192)
                };
            }
        }
    }
    true
}

pub(super) fn badge(
    row: usize,
    selection: &MapSelection,
    data: &UiData,
    node: &mut Node,
    image: &mut ImageNode,
) -> bool {
    if row > selection.visible_rows() {
        return false;
    }
    let Some(map) = selection.entry_at_row(selection.top + row) else {
        return false;
    };
    let success = data
        .preferences
        .records
        .map_success(&map.path, map.capacity);
    if success == 0 {
        return false;
    }
    let geometry = selection.geometry.expect("configured chooser");
    let column = ((geometry.list.width() - 21.0).max(0.0) * 0.05).trunc();
    let size = data.image_size("Star-Gold").x.min(column);
    let width = (size - 1.0).max(0.0);
    let x = ((column - width) / 2.0).trunc().max(1.0);
    let y = ((geometry.row_height - 1.0 - size).max(0.0) / 2.0).trunc() + 1.0;
    *node = super::super::geometry::node(Rect::new(x, y, x + width, y + size), geometry.dpi);
    *image = data
        .image(["Star-Bronze", "Star-Silver", "Star-Gold", "RedYell_Star"][success - 1])
        .with_mode(NodeImageMode::Stretch);
    true
}
