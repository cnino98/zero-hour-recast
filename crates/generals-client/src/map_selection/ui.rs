use super::MapSelection;
use crate::playtest_ui::window_geometry::WindowRect;
use crate::playtest_ui::{UI_DESIGN_HEIGHT, UI_DESIGN_WIDTH};
use crate::{
    control_bar::UiData,
    playtest_ui::{Action, Layer, ReleaseButton, at, menu_button, text},
};
use bevy::prelude::*;

pub(super) const ROWS: usize = 9;
pub(super) const ROW_HEIGHT: f32 = 16.0;

#[derive(Component)]
pub enum Part {
    Row(usize),
    RowArt(usize, &'static str),
    Preview,
    Start(usize),
    Supply(usize),
    Tech(usize),
    Thumb,
    Arrow(isize),
    Track,
    Radio(bool, &'static str),
}

pub fn setup(commands: &mut Commands, data: &UiData) {
    let window = |name: &str| data.windows[&format!("SkirmishMapSelectMenu.wnd:{name}")];
    commands.spawn((
        Layer::MapSelect,
        WindowRect(window("WinGadgetBorder")),
        BorderColor::all(Color::srgb_u8(47, 55, 168)),
        Node {
            border: UiRect::all(px(1)),
            ..at(window("WinGadgetBorder"))
        },
        ZIndex(46),
    ));
    commands.spawn((
        Layer::MapSelect,
        text(data.label("GUI:SelectAMapLowerCase"), 14.0),
        data.window_fonts.window("SkirmishMapSelectMenu.wnd:"),
        WindowRect(window("")),
        at(window("")),
        ZIndex(47),
    ));
    for (action, name, label) in [
        (Action::MapAccept, "ButtonOK", "GUI:Accept"),
        (Action::MapBack, "ButtonBack", "GUI:CancelMapSelect"),
    ] {
        menu_button(
            commands,
            data,
            action,
            Layer::MapSelect,
            window(name),
            data.label(label),
            data.window_fonts
                .window(&format!("SkirmishMapSelectMenu.wnd:{name}")),
        );
    }
    radios(commands, data);
    list(commands, data);
    let preview = window("WinMapPreview");
    commands.spawn((
        Layer::MapSelect,
        WindowRect(preview),
        at(preview),
        BackgroundColor(Color::BLACK),
        ZIndex(47),
    ));
    commands.spawn((
        Part::Preview,
        Layer::MapSelect,
        ImageNode::default(),
        Node::default(),
        ZIndex(48),
    ));
    crate::playtest_ui::preview_border::spawn(commands, Layer::MapSelect, preview, 49);
    for start in 0..8 {
        commands.spawn((
            Part::Start(start),
            Layer::MapSelect,
            data.image("PlayerStartDisabled"),
            Node::default(),
            ZIndex(49),
        ));
    }
}

fn radios(commands: &mut Commands, data: &UiData) {
    let window = |name: &str| data.windows[&format!("SkirmishMapSelectMenu.wnd:{name}")];
    for (user, name, label) in [
        (false, "RadioButtonSystemMaps", "GUI:SystemMaps"),
        (true, "RadioButtonUserMaps", "GUI:UserMaps"),
    ] {
        let area = window(name);
        let parent = commands
            .spawn((
                Layer::MapSelect,
                Button,
                Action::MapCategory(user),
                ReleaseButton { armed: false },
                WindowRect(area),
                at(area),
                ZIndex(48),
            ))
            .id();
        let left = data.image_size("RadioButtonEnabledLeft").x;
        let right = data.image_size("RadioButtonEnabledRight").x;
        for (part, section) in [
            ("Left", crate::playtest_ui::artwork::Section::Left),
            ("Middle", crate::playtest_ui::artwork::Section::Center),
            ("Right", crate::playtest_ui::artwork::Section::Right),
        ] {
            let child = crate::playtest_ui::artwork::piece(
                commands,
                data,
                parent,
                std::array::from_fn(|_| format!("RadioButtonEnabled{part}")),
                crate::playtest_ui::artwork::Strip::new(
                    parent,
                    section,
                    Vec2::new(left, right),
                    0.0,
                    data.image_size("RadioButtonEnabledMiddle").x,
                    crate::playtest_ui::artwork::Family::RadioButton,
                ),
            );
            commands
                .entity(child)
                .remove::<crate::playtest_ui::MenuButtonPart>()
                .insert((Part::Radio(user, part), ZIndex(1)));
        }
        let label = commands
            .spawn((
                text(data.label(label), 13.0),
                data.window_fonts
                    .window(&format!("SkirmishMapSelectMenu.wnd:{name}")),
                Node {
                    width: percent(100),
                    height: percent(100),
                    ..default()
                },
                ZIndex(2),
            ))
            .id();
        commands.entity(parent).add_child(label);
    }
}

fn list(commands: &mut Commands, data: &UiData) {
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
    rows(commands, data, list, content);
    scrollbar(commands, data, list);
}

fn rows(commands: &mut Commands, data: &UiData, list: Rect, content: Entity) {
    for row in 0..=ROWS {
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

fn scrollbar(commands: &mut Commands, data: &UiData, list: Rect) {
    for (delta, top, image) in [
        (-1, list.min.y + 2.0, "VSliderUpButtonEnabled"),
        (1, list.max.y - 24.0, "VSliderDownButtonEnabled"),
    ] {
        commands.spawn((
            Layer::MapSelect,
            Button,
            Action::MapScroll(delta),
            Part::Arrow(delta),
            ReleaseButton { armed: false },
            data.image(image),
            at(Rect::new(
                list.max.x - 23.0,
                top,
                list.max.x - 2.0,
                top + 22.0,
            )),
            ZIndex(48),
        ));
    }
    // Listbox sliders use W3D's colored track draw, with the WND's transparent
    // fill and blue border; their thumb uses the authored ScrollBarThumb images.
    commands.spawn((
        Part::Track,
        Layer::MapSelect,
        ImageNode {
            color: Color::NONE,
            ..default()
        },
        BorderColor::all(Color::srgb_u8(47, 55, 168)),
        Node::default(),
        ZIndex(49),
    ));
    commands.spawn((
        Part::Thumb,
        Layer::MapSelect,
        data.image("ScrollBarThumbEnabled")
            .with_mode(NodeImageMode::Stretch),
        Node::default(),
        ZIndex(50),
    ));
}

type PartView = (
    Entity,
    &'static Part,
    &'static mut Node,
    &'static mut Visibility,
    &'static mut ImageNode,
    Option<&'static mut Action>,
    Option<&'static Children>,
    Option<&'static Interaction>,
    Option<&'static mut BorderColor>,
);

type Presentation<'w, 's> = (
    Single<'w, 's, &'static Window, With<bevy::window::PrimaryWindow>>,
    Res<'w, ButtonInput<MouseButton>>,
    Query<'w, 's, (&'static Action, &'static Interaction), Without<Part>>,
);

pub fn update(
    mut commands: Commands,
    selection: Option<ResMut<MapSelection>>,
    data: Res<UiData>,
    mut keys: MessageReader<bevy::input::keyboard::KeyboardInput>,
    mut parts: Query<PartView>,
    mut labels: Query<(&mut Text, &mut TextColor)>,
    presentation: Presentation,
) {
    let data = data.into_inner();
    let Some(mut selection) = selection else {
        return;
    };
    for event in keys.read() {
        selection.key(event.key_code, event.state);
    }
    let selected = selection
        .highlighted
        .and_then(|index| selection.maps.get(index));
    let window = data.windows["SkirmishMapSelectMenu.wnd:WinMapPreview"];
    sync_markers(&mut commands, data, selected, &parts);
    let start_rects = selected.map(|map| {
        super::preview::starts(
            window,
            map.extent,
            &map.starts,
            data.windows["SkirmishMapSelectMenu.wnd:ButtonMapStartPosition0"].size(),
        )
    });
    let (view, held, interactions) = presentation;
    let view = view.into_inner();
    let held = held.into_inner();
    let cursor = view.cursor_position().map(|point| {
        point
            * Vec2::new(
                UI_DESIGN_WIDTH / view.width(),
                UI_DESIGN_HEIGHT / view.height(),
            )
    });
    let hovered_row = hovered_row(&parts, &selection);
    for (_, part, mut node, mut visibility, mut image, action, children, interaction, border) in
        &mut parts
    {
        *visibility = Visibility::Hidden;
        if !selection.open {
            continue;
        }
        match *part {
            Part::Row(row) => {
                if render_row(
                    row,
                    &selection,
                    data,
                    (&mut node, &mut image),
                    (action, children),
                    &mut labels,
                ) {
                    *visibility = Visibility::Visible;
                }
            }
            Part::RowArt(row, suffix) => {
                if row_image(row, suffix, &selection, data, hovered_row, &mut image) {
                    *visibility = Visibility::Inherited;
                }
            }
            Part::Preview | Part::Start(_) | Part::Supply(_) | Part::Tech(_) => {
                if preview_part(
                    part,
                    selected,
                    data,
                    &mut node,
                    &mut image,
                    start_rects.as_deref().unwrap_or(&[]),
                ) {
                    *visibility = Visibility::Visible;
                }
            }
            Part::Thumb | Part::Track => {
                scrollbar_part(part, data, &selection, &mut node, (cursor, border));
                scrollbar_image(
                    part,
                    data,
                    &selection,
                    (cursor, held.pressed(MouseButton::Left), interaction),
                    &mut image,
                );
                *visibility = Visibility::Visible;
            }
            Part::Arrow(delta) => {
                scrollbar_image(
                    &Part::Arrow(delta),
                    data,
                    &selection,
                    (cursor, held.pressed(MouseButton::Left), interaction),
                    &mut image,
                );
                *visibility = Visibility::Visible;
            }
            Part::Radio(user, part) => {
                radio_image(user, part, &selection, data, &interactions, &mut image);
                *visibility = Visibility::Visible;
            }
        }
    }
}

fn hovered_row(parts: &Query<PartView>, selection: &MapSelection) -> Option<usize> {
    if !selection.open {
        return None;
    }
    parts
        .iter()
        .find_map(|(_, part, _, visibility, _, _, _, interaction, _)| {
            if let Part::Row(row) = part {
                (!matches!(visibility, Visibility::Hidden)
                    && interaction.is_some_and(|value| *value != Interaction::None))
                .then(|| selection.index(selection.top + row))
                .flatten()
            } else {
                None
            }
        })
}

fn row_image(
    row: usize,
    suffix: &str,
    selection: &MapSelection,
    data: &UiData,
    hovered: Option<usize>,
    image: &mut Mut<ImageNode>,
) -> bool {
    let current = selection.index(selection.top + row);
    if current.is_none() || current != hovered.or(selection.highlighted) {
        return false;
    }
    let state = if hovered.is_some() {
        "HiliteSelectedItem"
    } else {
        "HiliteItem"
    };
    let mut next = data.image(&format!("ListBox{state}{suffix}"));
    next.image_mode = image.image_mode.clone();
    crate::playtest_ui::set_image(image, next);
    true
}

fn radio_image(
    user: bool,
    part: &str,
    selection: &MapSelection,
    data: &UiData,
    interactions: &Query<(&Action, &Interaction), Without<Part>>,
    image: &mut Mut<ImageNode>,
) {
    let hovered = interactions.iter().any(|(action, interaction)| {
        matches!(action, Action::MapCategory(value) if *value == user)
            && *interaction != Interaction::None
    });
    let state = if selection.user_maps == user || hovered {
        "Hilighted"
    } else {
        "Enabled"
    };
    let mut next = data.image(&format!("RadioButton{state}{part}"));
    next.image_mode = image.image_mode.clone();
    crate::playtest_ui::set_image(image, next);
}

fn render_row(
    row: usize,
    selection: &MapSelection,
    data: &UiData,
    (node, image): (&mut Node, &mut ImageNode),
    (action, children): (Option<Mut<Action>>, Option<&Children>),
    labels: &mut Query<(&mut Text, &mut TextColor)>,
) -> bool {
    let list = data.windows["SkirmishMapSelectMenu.wnd:ListboxMap"];
    let top_pixels =
        f32::from(u16::try_from(selection.top).expect("original list capacity")) * ROW_HEIGHT;
    let offset = selection.display_pos - top_pixels;
    let row_pixels = f32::from(u16::try_from(row).expect("visible row")) * ROW_HEIGHT;
    node.top = percent((row_pixels - offset) / (list.height() - 4.0) * 100.0);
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
            if let Ok((mut text, mut color)) = labels.get_mut(child) {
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

fn sync_markers(
    commands: &mut Commands,
    data: &UiData,
    selected: Option<&super::MapEntry>,
    parts: &Query<PartView>,
) {
    let counts = selected.map_or((0, 0), |map| (map.supplies.len(), map.tech.len()));
    let existing = parts.iter().fold((0, 0), |(supply, tech), (_, part, ..)| {
        (
            supply + usize::from(matches!(part, Part::Supply(_))),
            tech + usize::from(matches!(part, Part::Tech(_))),
        )
    });
    if counts != existing {
        for (entity, part, ..) in parts.iter() {
            if matches!(part, Part::Supply(_) | Part::Tech(_)) {
                commands.entity(entity).despawn();
            }
        }
        for (count, supply) in [(counts.1, false), (counts.0, true)] {
            for index in (0..count).rev() {
                if let Some(image) =
                    data.optional_image(if supply { "Cash" } else { "TecBuilding" })
                {
                    commands.spawn((
                        if supply {
                            Part::Supply(index)
                        } else {
                            Part::Tech(index)
                        },
                        Layer::MapSelect,
                        image.with_mode(NodeImageMode::Stretch),
                        Node::default(),
                        Visibility::Hidden,
                        ZIndex(48),
                    ));
                }
            }
        }
    }
}

fn preview_part(
    part: &Part,
    selected: Option<&super::MapEntry>,
    data: &UiData,
    node: &mut Node,
    image: &mut ImageNode,
    starts: &[Rect],
) -> bool {
    let Some(map) = selected else {
        return false;
    };
    let window = data.windows["SkirmishMapSelectMenu.wnd:WinMapPreview"];
    let bounds = crate::radar::projection::fit(window, map.extent);
    match *part {
        Part::Preview => {
            let preview = data
                .handles
                .get(&map.preview)
                .map(|handle| ImageNode::new(handle.clone()).with_mode(NodeImageMode::Stretch))
                .or_else(|| data.optional_image("UnknownMap"));
            let Some(preview) = preview else {
                return false;
            };
            *image = preview;
            *node = at(bounds);
        }
        Part::Start(index) => {
            let Some(&rect) = starts.get(index) else {
                return false;
            };
            *node = at(rect);
        }
        Part::Supply(index) | Part::Tech(index) => {
            let positions = if matches!(part, Part::Supply(_)) {
                &map.supplies
            } else {
                &map.tech
            };
            let Some(&position) = positions.get(index) else {
                return false;
            };
            *node = at(super::preview::marker(
                bounds,
                map.extent,
                position,
                Vec2::splat(super::preview::MARKER_SIZE),
            ));
        }
        _ => return false,
    }
    true
}

fn scrollbar_image(
    part: &Part,
    data: &UiData,
    selection: &MapSelection,
    pointer: (Option<Vec2>, bool, Option<&Interaction>),
    image: &mut ImageNode,
) {
    let (cursor, held, interaction) = pointer;
    match *part {
        Part::Thumb => {
            let list = data.windows["SkirmishMapSelectMenu.wnd:ListboxMap"];
            let track = super::pointer::track(list);
            let max = super::pointer::maximum(selection.count(), list);
            let thumb = super::pointer::thumb(track, selection.display_pos, max);
            let hovered = cursor.is_some_and(|cursor| thumb.contains(cursor));
            let state = if hovered && held {
                "HiliteSelected"
            } else if hovered {
                "Hilite"
            } else {
                "Enabled"
            };
            *image = data.image(&format!("ScrollBarThumb{state}"));
        }
        Part::Arrow(delta) => {
            let direction = if delta < 0 { "Up" } else { "Down" };
            let state = match interaction {
                Some(Interaction::Pressed) => "HiliteSelected",
                Some(Interaction::Hovered) => "Hilite",
                _ => "Enabled",
            };
            *image = data.image(&format!("VSlider{direction}Button{state}"));
        }
        _ => {}
    }
}

fn scrollbar_part(
    part: &Part,
    data: &UiData,
    selection: &MapSelection,
    node: &mut Node,
    (cursor, border): (Option<Vec2>, Option<Mut<BorderColor>>),
) {
    let list = data.windows["SkirmishMapSelectMenu.wnd:ListboxMap"];
    let track = super::pointer::track(list);
    if let Some(mut border) = border {
        let hovered = cursor.is_some_and(|point| track.contains(point));
        *border = BorderColor::all(if hovered {
            Color::srgb_u8(49, 55, 168)
        } else {
            Color::srgb_u8(47, 55, 168)
        });
    }
    let max = super::pointer::maximum(selection.count(), list);
    let rect = if matches!(part, Part::Track) {
        track
    } else {
        super::pointer::thumb(track, selection.display_pos, max)
    };
    *node = at(rect);
    if matches!(part, Part::Track) {
        node.border = UiRect::all(Val::Px(1.0));
    }
}

#[cfg(all(test, local_validation))]
mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/map_selection/ui/tests.rs"
    ));
}
