use super::MapSelection;
use crate::playtest_ui::window_geometry::WindowRect;
use crate::{
    control_bar::UiData,
    playtest_ui::{Action, Layer, ReleaseButton, at, menu_button, text},
};
use bevy::prelude::*;

mod list;
use list::{badge, render_row, rows, setup as list};

pub(super) const ROWS: usize = 9;
pub(super) const ROW_HEIGHT: f32 = 16.0;

#[derive(Component)]
pub enum Part {
    Content,
    Badge(usize),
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

type Labels<'w, 's> =
    Query<'w, 's, (&'static mut Text, &'static mut TextColor, &'static mut Node), Without<Part>>;

type Presentation<'w, 's> = (
    Single<'w, 's, (Entity, &'static Window), With<bevy::window::PrimaryWindow>>,
    Res<'w, ButtonInput<MouseButton>>,
    Option<Res<'w, crate::playtest_ui::Releases>>,
    Query<'w, 's, (&'static Action, &'static Interaction), Without<Part>>,
);

pub fn update(
    mut commands: Commands,
    selection: Option<ResMut<MapSelection>>,
    data: Res<UiData>,
    mut keys: MessageReader<bevy::input::keyboard::KeyboardInput>,
    mut parts: Query<PartView>,
    mut labels: Labels,
    presentation: Presentation,
) {
    let data = data.into_inner();
    let Some(mut selection) = selection else {
        return;
    };
    let (view, held, releases, interactions) = presentation;
    let (window_entity, view) = view.into_inner();
    selection.configure_view(data, view);
    prepare_rows(&mut commands, data, &selection, &parts);
    read_keys(&mut selection, &mut keys, window_entity, view);
    let selected = selection
        .previewed
        .and_then(|index| selection.maps.get(index));
    sync_markers(&mut commands, data, selected, &parts);
    let start_rects = selected.map(|map| preview_starts(data, map));
    let held = held.into_inner();
    let cursor = view.physical_cursor_position();
    let hovered_row = releases
        .as_deref()
        .is_none_or(crate::playtest_ui::Releases::pointer_highlights)
        .then(|| hovered_row(&parts, &selection))
        .flatten();
    for (_, part, mut node, mut visibility, mut image, action, children, interaction, border) in
        &mut parts
    {
        *visibility = Visibility::Hidden;
        if !selection.open {
            continue;
        }
        match *part {
            Part::Content => {
                *node = content_node(&selection);
                *visibility = Visibility::Visible;
            }
            Part::Badge(row) => {
                if badge(row, &selection, data, &mut node, &mut image) {
                    *visibility = Visibility::Inherited;
                }
            }
            Part::Row(row) => {
                if render_row(
                    row,
                    &selection,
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
                    view,
                ) {
                    *visibility = Visibility::Visible;
                }
            }
            Part::Thumb | Part::Track => {
                scrollbar_part(part, &selection, &mut node, (cursor, border));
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
                *node = arrow_node(delta, &selection);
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

fn read_keys(
    selection: &mut MapSelection,
    keys: &mut MessageReader<bevy::input::keyboard::KeyboardInput>,
    window_entity: Entity,
    view: &Window,
) {
    for event in keys.read() {
        if event.window != window_entity || !view.focused {
            continue;
        }
        selection.key(event.key_code, event.state);
        if event.state.is_pressed()
            && let bevy::input::keyboard::Key::Character(text) = &event.logical_key
        {
            selection.type_ahead(text);
        }
    }
}

fn preview_starts(data: &UiData, map: &super::MapEntry) -> Vec<Rect> {
    super::preview::starts(
        data.windows["SkirmishMapSelectMenu.wnd:WinMapPreview"],
        map.extent,
        &map.starts,
        data.windows["SkirmishMapSelectMenu.wnd:ButtonMapStartPosition0"].size(),
    )
}

fn prepare_rows(
    commands: &mut Commands,
    data: &UiData,
    selection: &MapSelection,
    parts: &Query<PartView>,
) {
    if let Some(content) = parts
        .iter()
        .find_map(|(entity, part, ..)| matches!(part, Part::Content).then_some(entity))
    {
        let existing = parts
            .iter()
            .filter(|(_, part, ..)| matches!(part, Part::Row(_)))
            .count();
        let wanted = (selection.visible_rows() + 1).min(selection.count());
        if existing < wanted {
            rows(
                commands,
                data,
                data.windows["SkirmishMapSelectMenu.wnd:ListboxMap"],
                content,
                existing..=wanted - 1,
            );
        }
    }
}

fn content_node(selection: &MapSelection) -> Node {
    let geometry = selection.geometry.expect("configured chooser");
    let area = Rect::from_corners(
        geometry.list.min + Vec2::ONE,
        geometry.list.max - Vec2::new(21.0, 1.0),
    );
    Node {
        overflow: Overflow::clip(),
        ..super::geometry::node(area, geometry.dpi)
    }
}

fn arrow_node(delta: isize, selection: &MapSelection) -> Node {
    let geometry = selection.geometry.expect("configured chooser");
    let top = if delta < 0 {
        geometry.list.min.y + 2.0
    } else {
        geometry.list.max.y - 24.0
    };
    super::geometry::node(
        Rect::new(
            geometry.list.max.x - 23.0,
            top,
            geometry.list.max.x - 2.0,
            top + 22.0,
        ),
        geometry.dpi,
    )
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
    view: &Window,
) -> bool {
    let Some(map) = selected else {
        return false;
    };
    let window = data.windows["SkirmishMapSelectMenu.wnd:WinMapPreview"];
    let bounds = crate::hud::radar::projection::fit(window, map.extent);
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
            let physical = crate::playtest_ui::window_geometry::render_rect(
                window,
                view.physical_size().as_vec2(),
            );
            *node = super::geometry::node(
                super::preview::additional(physical, map.extent, position),
                view.scale_factor(),
            );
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
            let list = selection.geometry.expect("configured chooser").list;
            let track = super::pointer::track(list);
            let max = selection.maximum();
            let thumb = super::pointer::thumb(track, selection.thumb_display(), max);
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
    selection: &MapSelection,
    node: &mut Node,
    (cursor, border): (Option<Vec2>, Option<Mut<BorderColor>>),
) {
    let geometry = selection.geometry.expect("configured chooser");
    let list = geometry.list;
    let track = super::pointer::track(list);
    if let Some(mut border) = border {
        let hovered = cursor.is_some_and(|point| track.contains(point));
        *border = BorderColor::all(if hovered {
            Color::srgb_u8(49, 55, 168)
        } else {
            Color::srgb_u8(47, 55, 168)
        });
    }
    let max = selection.maximum();
    let rect = if matches!(part, Part::Track) {
        track
    } else {
        super::pointer::thumb(track, selection.thumb_display(), max)
    };
    *node = super::geometry::node(rect, geometry.dpi);
    if matches!(part, Part::Track) {
        node.border = UiRect::all(Val::Px(1.0 / geometry.dpi));
    }
}

#[cfg(all(test, local_validation))]
mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/map_selection/ui/tests.rs"
    ));
}
