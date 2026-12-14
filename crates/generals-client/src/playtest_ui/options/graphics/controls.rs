//! Original graphics combo, custom-panel and native slider image geometry.
use super::SWITCHES;
use super::{
    Action, Combo, Edit, Editor, Layer, Menu, Slider, UiData, WindowRect, label, menu, playtest_ui,
};
use crate::playtest_ui::{artwork, window_geometry::render_rect};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

#[derive(Component)]
pub struct Control;
#[derive(Component)]
pub enum Art {
    Row {
        parent: Entity,
        row: usize,
        suffix: &'static str,
    },
    Check {
        parent: Entity,
        checked: bool,
    },
}
#[derive(Component)]
pub struct Hover(Rect);

#[derive(Component)]
pub struct CheckText {
    parent: Entity,
    colors: [[Color; 2]; 3],
}

pub fn update(
    mut commands: Commands,
    menu: Res<Menu>,
    mut editor: ResMut<Editor>,
    data: Res<UiData>,
    window: Single<&Window, With<PrimaryWindow>>,
    old: Query<Entity, With<Control>>,
) {
    let menu = menu.into_inner();
    let data = data.into_inner();
    let window = window.into_inner();
    let active = menu.options_open && editor.display.previous.is_none();
    let edit = &mut editor.graphics;
    edit.list.geometry = edit.list.open.map(|combo| popup(data, window, edit, combo));
    let rendered = (window.physical_size(), window.scale_factor().to_bits());
    if edit.render.active == active
        && (!active || (!edit.render.dirty && edit.render.viewport == Some(rendered)))
    {
        return;
    }
    for id in &old {
        commands.entity(id).despawn();
    }
    edit.render.active = active;
    edit.render.dirty = false;
    edit.render.viewport = Some(rendered);
    if !active {
        return;
    }
    for (tag, source, outer) in &data.options.graphics.chrome {
        if !edit.advanced || *outer {
            window_art(
                &mut commands,
                data,
                window,
                tag,
                source,
                source.text.is_empty(),
                61,
            );
        }
    }
    for combo in [Combo::Detail, Combo::Antialias, Combo::Resolution] {
        if edit.shown[combo.index()] {
            combo_control(&mut commands, data, edit, window, combo);
        }
    }
    if edit.advanced {
        advanced(&mut commands, data, edit, window);
    }
}

pub(super) fn popup(data: &UiData, window: &Window, edit: &Edit, combo: Combo) -> (Rect, f32) {
    let area = render_rect(
        data.options.area(combo.name()),
        window.physical_size().as_vec2(),
    );
    let font = data
        .window_fonts
        .window(&format!("OptionsMenu.wnd:{}", combo.name()));
    let cell = data
        .window_fonts
        .line_height(&font, window.physical_size().as_vec2(), 1.0);
    let row_step = cell + 2.0;
    let content_height = row_step * number(edit.visible(combo));
    let bottom = area.max.y + content_height;
    let width = area.width()
        + if edit.count(combo) <= edit.visible(combo) {
            16.0
        } else {
            0.0
        };
    (
        Rect::new(area.min.x, area.max.y, area.min.x + width, bottom + 4.0),
        cell + 1.0,
    )
}
fn number(value: usize) -> f32 {
    f32::from(u16::try_from(value).expect("native graphics item count"))
}
fn physical(area: Rect, window: &Window) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(area.min.x / window.scale_factor()),
        top: px(area.min.y / window.scale_factor()),
        width: px(area.width() / window.scale_factor()),
        height: px(area.height() / window.scale_factor()),
        ..default()
    }
}
fn combo_control(
    commands: &mut Commands,
    data: &UiData,
    edit: &Edit,
    window: &Window,
    combo: Combo,
) {
    let enabled = combo == Combo::Antialias || edit.enabled;
    let area = data.options.area(combo.name());
    let font = data
        .window_fonts
        .window(&format!("OptionsMenu.wnd:{}", combo.name()));
    let parent = commands
        .spawn((
            Control,
            Layer::Options,
            Button,
            playtest_ui::ReleaseButton { armed: false },
            playtest_ui::Action::Graphics(Action::Open(combo)),
            WindowRect(area),
            playtest_ui::at(area),
            ZIndex(66),
        ))
        .id();
    if !enabled {
        commands
            .entity(parent)
            .remove::<playtest_ui::Action>()
            .remove::<playtest_ui::ReleaseButton>();
    }
    combo_art(commands, data, parent, enabled, combo);
    if combo == Combo::Resolution {
        commands
            .entity(parent)
            .insert(super::super::display::Part::Combo);
    }
    let clip = artwork::entry_clip(commands, parent);
    let child = commands
        .spawn((
            artwork::EntryLabel { parent, clip },
            playtest_ui::text(
                &label(
                    data,
                    edit,
                    combo,
                    match combo {
                        Combo::Detail => edit.level,
                        Combo::Antialias => edit.msaa,
                        Combo::Resolution => edit.mode_selected,
                    },
                ),
                font.points,
            ),
            font,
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
    if combo == Combo::Resolution {
        commands
            .entity(child)
            .insert(super::super::display::Part::Combo);
    }
    commands.entity(child).insert(TextColor(if enabled {
        Color::WHITE
    } else {
        Color::srgb_u8(192, 192, 192)
    }));
    commands.entity(clip).add_child(child);
    if edit.list.open == Some(combo) {
        list(commands, data, edit, window, combo);
    }
}
fn combo_art(commands: &mut Commands, data: &UiData, parent: Entity, enabled: bool, combo: Combo) {
    let caps = Vec2::new(
        data.image_size("TextEntryEnabledLeftEnd").x,
        data.image_size("TextEntryEnabledRightEnd").x,
    );
    for (part, section) in [
        ("LeftEnd", artwork::Section::Left),
        ("RepeatingCenter", artwork::Section::Center),
        ("SmallRepeatingCenter", artwork::Section::Remainder),
        ("RightEnd", artwork::Section::Right),
        ("Arrow", artwork::Section::Arrow),
    ] {
        let image = |state: &str| {
            if part == "Arrow" {
                format!("VSliderDownButton{state}")
            } else {
                format!("TextEntry{state}{part}")
            }
        };
        let images = if enabled {
            [
                image("Enabled"),
                image("Hilite"),
                image(if part == "Arrow" {
                    "HiliteSelected"
                } else {
                    "Hilite"
                }),
            ]
        } else {
            [image("Disabled"), image("Disabled"), image("Disabled")]
        };
        let piece = artwork::piece(
            commands,
            data,
            parent,
            images,
            artwork::Strip::new(
                parent,
                section,
                caps,
                21.0,
                data.image_size("TextEntryEnabledRepeatingCenter").x,
                artwork::Family::TextEntry,
            ),
        );
        if combo == Combo::Resolution && part == "Arrow" {
            commands
                .entity(piece)
                .insert(super::super::display::Part::Arrow);
        }
    }
}

fn list(commands: &mut Commands, data: &UiData, edit: &Edit, window: &Window, combo: Combo) {
    commands.spawn((
        Control,
        Layer::Options,
        Button,
        playtest_ui::ReleaseButton { armed: false },
        playtest_ui::Action::Graphics(Action::Close),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        ZIndex(67),
    ));
    let (area, row_height) = popup(data, window, edit, combo);
    let clip = commands
        .spawn((
            Control,
            Layer::Options,
            crate::playtest_ui::release_input::GraphicsList(combo),
            bevy::ui::FocusPolicy::Block,
            Node {
                overflow: Overflow::clip(),
                ..physical(area, window)
            },
            BackgroundColor(Color::BLACK),
            ZIndex(68),
        ))
        .id();
    let gutter = if edit.count(combo) > edit.visible(combo) {
        21.0
    } else {
        0.0
    };
    for row in edit.list.first..edit.count(combo) {
        let row_pixels = number(row) * row_height;
        let top = 4.0 + row_pixels;
        let top = top - edit.list.position(row_height);
        let bounds = Rect::new(2.0, top, area.width() - 2.0 - gutter, top + row_height);
        let parent = commands
            .spawn((
                Button,
                playtest_ui::ReleaseButton { armed: false },
                playtest_ui::Action::Graphics(Action::Choose(combo, row)),
                physical(bounds, window),
                ChildOf(clip),
                ZIndex(69),
            ))
            .id();
        row_art(commands, data, parent, row);
        let font = data
            .window_fonts
            .window(&format!("OptionsMenu.wnd:{}", combo.name()));
        let child = commands
            .spawn((
                playtest_ui::text(&label(data, edit, combo, row), font.points),
                font,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(5.0 / window.scale_factor()),
                    width: percent(100),
                    height: percent(100),
                    ..default()
                },
                ZIndex(1),
            ))
            .id();
        commands
            .entity(child)
            .insert(TextLayout::justify(Justify::Left).with_no_wrap());
        commands.entity(parent).add_child(child);
    }
    if gutter > 0.0 {
        scrollbar(commands, data, edit, window, area);
    }
}
fn row_art(commands: &mut Commands, data: &UiData, parent: Entity, row: usize) {
    for (suffix, section) in [
        ("LeftEnd", artwork::Section::Left),
        ("RepeatingCenter", artwork::Section::Center),
        ("SmallRepeatingCenter", artwork::Section::Remainder),
        ("RightEnd", artwork::Section::Right),
    ] {
        let image = format!("ListBoxHiliteItem{suffix}");
        let caps = Vec2::new(
            data.image_size("ListBoxHiliteItemLeftEnd").x,
            data.image_size("ListBoxHiliteItemRightEnd").x,
        );
        let child = artwork::piece(
            commands,
            data,
            parent,
            ["BlackSquare".into(), image.clone(), image],
            artwork::Strip::new(
                parent,
                section,
                caps,
                0.0,
                data.image_size("ListBoxHiliteItemRepeatingCenter").x,
                artwork::Family::ListBox,
            ),
        );
        commands
            .entity(child)
            .remove::<playtest_ui::MenuButtonPart>()
            .insert(Art::Row {
                parent,
                row,
                suffix,
            });
    }
}

fn scrollbar(commands: &mut Commands, data: &UiData, edit: &Edit, window: &Window, area: Rect) {
    for (delta, top, name) in [
        (-1, area.min.y + 2.0, "VSliderUpButtonEnabled"),
        (1, area.max.y - 24.0, "VSliderDownButtonEnabled"),
    ] {
        commands.spawn((
            Control,
            Layer::Options,
            Button,
            playtest_ui::ReleaseButton { armed: false },
            playtest_ui::Action::Graphics(Action::Scroll(delta)),
            data.image(name),
            physical(
                Rect::new(area.max.x - 23.0, top, area.max.x - 2.0, top + 22.0),
                window,
            ),
            ZIndex(70),
        ));
    }
    let top = area.min.y + 25.0;
    let travel = (area.height() - 66.0).max(0.0);
    let maximum = edit.list.maximum();
    let position = edit.list.thumb_position.unwrap_or_else(|| {
        edit.list
            .position(edit.list.geometry.expect("configured list").1)
    });
    let offset = if maximum > 0.0 {
        (travel * position / maximum).clamp(0.0, travel).trunc()
    } else {
        0.0
    };
    commands.spawn((
        Control,
        Layer::Options,
        data.image("ScrollBarThumbEnabled")
            .with_mode(NodeImageMode::Stretch),
        physical(
            Rect::new(
                area.max.x - 23.0,
                top + offset,
                area.max.x - 2.0,
                top + offset + 16.0,
            ),
            window,
        ),
        ZIndex(70),
    ));
}
fn window_art(
    commands: &mut Commands,
    data: &UiData,
    window: &Window,
    tag: &str,
    source: &crate::control_bar::results::Window,
    border: bool,
    order: i32,
) {
    // These are separate UI roots. Equal-Z roots can move between ECS
    // archetypes when labels gain children, so insertion order cannot preserve
    // WND foreground drawing over opaque USER panels and separator rules.
    let order = order + i32::from(!source.text.is_empty());
    let parent = commands
        .spawn((
            Control,
            Layer::Options,
            WindowRect(source.area),
            Node {
                border: UiRect::all(px(if border {
                    1.0 / window.scale_factor()
                } else {
                    0.0
                })),
                align_items: AlignItems::Center,
                justify_content: if source.centered {
                    JustifyContent::Center
                } else {
                    JustifyContent::FlexStart
                },
                ..playtest_ui::at(source.area)
            },
            BackgroundColor(source.background),
            BorderColor::all(source.border),
            ZIndex(order),
        ))
        .id();
    if !source.text.is_empty() {
        let child = commands
            .spawn((
                playtest_ui::text(&source.text, source.font_size),
                data.window_fonts.label("OptionsMenu.wnd", tag),
                // Static-text preparation transfers these bounds to its
                // clip wrapper. Auto bounds collapse this nested label.
                Node {
                    width: percent(100),
                    height: percent(100),
                    ..default()
                },
                TextShadow {
                    offset: Vec2::splat(window.scale_factor().recip()),
                    color: source.text_border,
                },
            ))
            .id();
        commands.entity(child).insert((
            TextColor(source.text_color),
            TextLayout::justify(if source.wrap_centered {
                Justify::Center
            } else {
                Justify::Left
            }),
        ));
        commands.entity(parent).add_child(child);
    }
}

fn advanced(commands: &mut Commands, data: &UiData, edit: &Edit, window: &Window) {
    for (tag, source, border) in &data.options.graphics.windows {
        window_art(commands, data, window, tag, source, *border, 75);
    }
    for (index, (name, key, _)) in SWITCHES.iter().enumerate() {
        checkbox(
            commands,
            data,
            window,
            Action::Toggle(index),
            name,
            if *key == "DynamicLOD" {
                !edit.switches[index]
            } else {
                edit.switches[index]
            },
        );
    }
    checkbox(
        commands,
        data,
        window,
        Action::ToggleFps,
        "CheckUnlockFPS",
        !edit.fps_limit,
    );
    for slider in Slider::ALL {
        slider_images(commands, data, edit, window, slider);
    }
    for (action, name) in [
        (Action::Keep, "ButtonAdvanceAccept"),
        (Action::Back, "ButtonAdvanceBack"),
    ] {
        let entity = menu::button_at_size(
            commands,
            data,
            playtest_ui::Action::Graphics(action),
            Layer::Options,
            data.options.area(name),
            &data.options.graphics.labels[name],
            data.window_fonts.window(&format!("OptionsMenu.wnd:{name}")),
        );
        commands.entity(entity).insert((Control, ZIndex(77)));
    }
}
fn checkbox(
    commands: &mut Commands,
    data: &UiData,
    window: &Window,
    action: Action,
    name: &str,
    checked: bool,
) {
    let area = data.options.area(name);
    let source = &data.options.graphics.checks[name];
    let font = data.window_fonts.window(&format!("OptionsMenu.wnd:{name}"));
    let parent = commands
        .spawn((
            Control,
            Layer::Options,
            Button,
            playtest_ui::ReleaseButton { armed: false },
            playtest_ui::Action::Graphics(action),
            WindowRect(area),
            playtest_ui::at(area),
            ZIndex(76),
        ))
        .id();
    let physical_area = render_rect(area, window.physical_size().as_vec2());
    let text_height = data
        .window_fonts
        .line_height(&font, window.physical_size().as_vec2(), 1.0);
    let size = (physical_area.height() - 6.0).max(0.0) / window.scale_factor();
    let child = commands
        .spawn((
            Art::Check { parent, checked },
            data.image(if checked {
                "Active-Checked"
            } else {
                "Active-Unchecked"
            }),
            Node {
                position_type: PositionType::Absolute,
                top: px(3.0 / window.scale_factor()),
                width: px(size),
                height: px(size),
                ..default()
            },
        ))
        .id();
    commands.entity(parent).add_child(child);
    let child = commands
        .spawn((
            playtest_ui::text(&data.options.graphics.labels[name], font.points),
            font,
            CheckText {
                parent,
                colors: source.text_states,
            },
            TextShadow {
                offset: Vec2::splat(window.scale_factor().recip()),
                color: source.text_border,
            },
            Node {
                position_type: PositionType::Absolute,
                // W3DCheckBox::drawCheckBoxText uses physical control height
                // as its x inset and separately truncates the two half heights.
                left: px(physical_area.height() / window.scale_factor()),
                top: px(
                    ((physical_area.height() * 0.5).trunc() - (text_height * 0.5).trunc())
                        / window.scale_factor(),
                ),
                width: px((physical_area.width() - physical_area.height()) / window.scale_factor()),
                height: px(text_height / window.scale_factor()),
                ..default()
            },
        ))
        .id();
    commands
        .entity(child)
        .insert((TextColor(source.text_color), TextLayout::no_wrap()));
    commands.entity(parent).add_child(child);
}
fn slider_images(
    commands: &mut Commands,
    data: &UiData,
    edit: &Edit,
    window: &Window,
    kind: Slider,
) {
    let area = render_rect(
        data.options.area(kind.name()),
        window.physical_size().as_vec2(),
    );
    let scale = window.physical_size().as_vec2().x / crate::playtest_ui::UI_DESIGN_WIDTH;
    let boxes = super::super::slider::boxes(
        area,
        scale,
        data.image_size("hilightedbox").x,
        kind.value(edit),
        kind.bounds(data),
    );
    for index in 0..boxes.count {
        if let Some(rect) = boxes.highlight(index) {
            commands.spawn((
                Control,
                Hover(area),
                data.image("linebox"),
                physical(rect, window),
                ZIndex(77),
            ));
        }
    }
    for index in 0..boxes.count {
        if let Some(rect) = boxes.box_rect(index) {
            commands.spawn((
                Control,
                Layer::Options,
                data.image(if index < boxes.selected {
                    "hilightedbox"
                } else {
                    "dehilightedbox"
                }),
                physical(rect, window),
                ZIndex(76),
            ));
        }
    }
    if let Some(rect) = super::super::slider::thumb(area, kind.value(edit), kind.bounds(data)) {
        commands.spawn((
            Control,
            Hover(area),
            data.image("arrow"),
            physical(rect, window),
            ZIndex(78),
        ));
    }
}
pub fn present(
    editor: Res<Editor>,
    data: Res<UiData>,
    window: Single<&Window, With<PrimaryWindow>>,
    rows: Query<&Interaction>,
    mut art: Query<(&Art, &mut ImageNode)>,
    mut hover: Query<(&Hover, &mut Visibility)>,
    mut check_text: Query<(&CheckText, &mut TextColor, &mut TextShadow)>,
) {
    let editor = editor.into_inner();
    let data = data.into_inner();
    let window = window.into_inner();
    let hovered = art.iter().find_map(|(part, _)| match part {
        Art::Row { parent, row, .. } => rows
            .get(*parent)
            .ok()
            .filter(|interaction| **interaction != Interaction::None)
            .map(|_| *row),
        Art::Check { .. } => None,
    });
    for (part, mut color, mut shadow) in &mut check_text {
        let state = usize::from(
            rows.get(part.parent)
                .is_ok_and(|interaction| *interaction != Interaction::None),
        );
        color.set_if_neq(TextColor(part.colors[state][0]));
        shadow.color = part.colors[state][1];
    }
    for (part, mut image) in &mut art {
        let name = match part {
            Art::Row { row, suffix, .. } => {
                if hovered.unwrap_or(editor.graphics.list.cursor) == *row {
                    format!(
                        "ListBox{}{}",
                        if hovered.is_some() {
                            "HiliteSelectedItem"
                        } else {
                            "HiliteItem"
                        },
                        suffix
                    )
                } else {
                    "BlackSquare".into()
                }
            }
            Art::Check { parent, checked } => if *checked {
                "Active-Checked"
            } else if rows
                .get(*parent)
                .is_ok_and(|interaction| *interaction != Interaction::None)
            {
                "Active-HiLighted"
            } else {
                "Active-Unchecked"
            }
            .to_owned(),
        };
        playtest_ui::set_image(&mut image, data.image(&name));
    }
    let point = window.physical_cursor_position();
    for (area, mut visible) in &mut hover {
        visible.set_if_neq(
            if editor.graphics.render.active && point.is_some_and(|point| area.0.contains(point)) {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            },
        );
    }
}
