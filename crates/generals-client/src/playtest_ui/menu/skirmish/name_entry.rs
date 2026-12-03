//! `GadgetTextEntryInput` and `W3DGadgetTextEntryImageDraw` for the original name field.
use super::{Layer, Menu, UiData, at};
use crate::playtest::Match;
use bevy::{
    ecs::system::SystemParam,
    input::{ButtonState, keyboard::Key},
    prelude::*,
    text::TextLayoutInfo,
    window::{Ime, PrimaryWindow, WindowEvent},
};

// W3DTextEntry.cpp: drawTextEntryText and the image-draw text/caret margins.
use super::super::artwork::ENTRY_INSET as CLIP_INSET_PIXELS;
use super::super::artwork::ENTRY_TEXT_OFFSET;
const CARET_OFFSET_PIXELS: i32 = 7;
const CARET_INSET_PIXELS: f32 = 3.0;
const CARET_WIDTH_PIXELS: f32 = 2.0;

#[derive(Component)]
pub struct NameEntry;
#[derive(Component)]
pub struct NameText;
#[derive(Component)]
pub struct Caret;
#[derive(Component)]
pub struct Clip;
#[derive(Component)]
pub struct EntryPart(pub(super) [String; 2]);

#[derive(Resource)]
pub struct Edit {
    focused: bool,
    draw_count: u8,
    composition: String,
}

pub(super) fn setup(commands: &mut Commands, data: &UiData) -> Entity {
    commands.insert_resource(Edit {
        focused: false,
        draw_count: 0,
        composition: String::new(),
    });
    let area = data.name_entry.window.area;
    let parent = commands
        .spawn((
            NameEntry,
            Button,
            Layer::SkirmishUnderlying,
            at(area),
            ZIndex(35),
        ))
        .id();
    let clip = commands
        .spawn((
            Clip,
            Node {
                left: px(5),
                right: px(26),
                top: px(5),
                position_type: PositionType::Absolute,
                overflow: Overflow::clip(),
                ..default()
            },
            ZIndex(1),
        ))
        .id();
    let label = commands
        .spawn((
            NameText,
            data.window_fonts
                .window("SkirmishGameOptionsMenu.wnd:TextEntryPlayerName"),
            crate::playtest_ui::FontPoints(data.name_entry.window.font_size),
            Text::new(&data.preferences.name),
            TextFont {
                font: data.font_handle.clone().into(),
                font_size: FontSize::Px(data.name_entry.window.font_size),
                ..default()
            },
            TextColor(data.name_entry.window.text_color),
            Node {
                position_type: PositionType::Absolute,
                left: px(2),
                ..default()
            },
            TextShadow {
                offset: Vec2::ONE,
                color: data.name_entry.window.text_border,
            },
        ))
        .id();
    commands
        .entity(label)
        .insert(TextLayout::justify(Justify::Left).with_no_wrap());
    commands.entity(clip).add_child(label);
    commands.entity(parent).add_child(clip);
    let caret = commands
        .spawn((
            Caret,
            Node {
                position_type: PositionType::Absolute,
                top: px(3),
                bottom: px(3),
                width: px(2),
                ..default()
            },
            Visibility::Hidden,
            BackgroundColor(data.name_entry.window.text_color),
            ZIndex(2),
        ))
        .id();
    commands.entity(parent).add_child(caret);
    artwork(commands, data, parent);
    parent
}

fn artwork(commands: &mut Commands, data: &UiData, parent: Entity) {
    use super::super::artwork::{Family, Section, Strip, piece};
    let caps = Vec2::new(
        data.image_size("TextEntryEnabledLeftEnd").x,
        data.image_size("TextEntryEnabledRightEnd").x,
    );
    for (part, section) in [
        ("LeftEnd", Section::Left),
        ("RepeatingCenter", Section::Center),
        ("SmallRepeatingCenter", Section::Remainder),
        ("RightEnd", Section::Right),
    ] {
        let images = ["Enabled", "Hilite"].map(|state| format!("TextEntry{state}{part}"));
        let child = piece(
            commands,
            data,
            parent,
            [images[0].clone(), images[1].clone(), images[1].clone()],
            Strip::new(
                parent,
                section,
                caps,
                super::COMBO_ARROW_WIDTH,
                data.image_size("TextEntryEnabledRepeatingCenter").x,
                Family::TextEntry,
            ),
        );
        commands
            .entity(child)
            .remove::<crate::playtest_ui::MenuButtonPart>()
            .insert(EntryPart(images));
    }
}

#[derive(SystemParam)]
pub struct InputEvents<'w, 's> {
    text: MessageReader<'w, 's, WindowEvent>,
    window: Single<'w, 's, (Entity, &'static mut Window), With<PrimaryWindow>>,
}

pub fn input(
    context: (Option<Res<Match>>, Res<Menu>),
    mut data: ResMut<UiData>,
    mut edit: ResMut<Edit>,
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    entry: Single<&Interaction, With<NameEntry>>,
    mut events: InputEvents,
) {
    let (battle, menu) = context;
    let menu = menu.into_inner();
    let buttons = buttons.into_inner();
    let keys = keys.into_inner();
    let (window_entity, window) = &mut *events.window;
    if battle.as_ref().is_some_and(|battle| battle.started)
        || !matches!(menu.page, super::super::Page::Skirmish)
        || menu.opponents[0].difficulty().is_some()
        || menu.open.is_some()
        || !window.focused
    {
        edit.focused = false;
        edit.composition.clear();
        window.ime_enabled = false;
        events.text.clear();
        return;
    }
    if buttons.just_pressed(MouseButton::Left) {
        edit.focused = *entry.into_inner() == Interaction::Pressed;
    }
    window.ime_enabled = edit.focused;
    if !edit.focused {
        edit.composition.clear();
    }
    let modified = keys.any_pressed([
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
        KeyCode::AltLeft,
        KeyCode::AltRight,
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
    ]);
    let maximum = data.name_entry.max_length - 1;
    // WindowEvent retains OS order across IME and keyboard events. A commit or
    // cancelled preedit must release ordinary input immediately, even when the
    // next key arrives in this same display frame.
    for event in events.text.read() {
        if edit.focused {
            edit_text(
                &mut edit.composition,
                &mut data.preferences.name,
                event,
                *window_entity,
                maximum,
                modified,
            );
        }
    }
}

fn edit_text(
    composition: &mut String,
    name: &mut String,
    event: &WindowEvent,
    window: Entity,
    maximum: usize,
    modified: bool,
) {
    match event {
        WindowEvent::Ime(Ime::Preedit {
            window: target,
            value,
            ..
        }) if *target == window => {
            composition.clone_from(value);
        }
        WindowEvent::Ime(Ime::Commit {
            window: target,
            value,
        }) if *target == window => {
            composition.clear();
            append_bounded(name, value, maximum);
        }
        WindowEvent::Ime(Ime::Disabled { window: target }) if *target == window => {
            composition.clear();
        }
        WindowEvent::KeyboardInput(event)
            if event.window == window
                && composition.is_empty()
                && event.state == ButtonState::Pressed
                && !modified =>
        {
            match event.logical_key {
                Key::Backspace => {
                    name.pop();
                }
                // Skirmish never registers a tab list; winNextTab/winPrevTab return.
                Key::Tab
                | Key::ArrowLeft
                | Key::ArrowRight
                | Key::ArrowUp
                | Key::ArrowDown
                | Key::Enter => {}
                _ => {
                    if let Some(value) = &event.text {
                        append_bounded(name, value, maximum);
                    }
                }
            }
        }
        _ => {}
    }
}

fn append_bounded(name: &mut String, value: &str, maximum: usize) {
    let mut count = name.encode_utf16().count();
    for character in value.chars().filter(|character| !character.is_control()) {
        if count + character.len_utf16() > maximum {
            break;
        }
        name.push(character);
        count += character.len_utf16();
    }
}

type CaretView<'w, 's> = Single<
    'w,
    's,
    (
        &'static mut Node,
        &'static mut Visibility,
        &'static mut BackgroundColor,
    ),
    (With<Caret>, Without<NameText>),
>;

#[derive(SystemParam)]
pub struct View<'w, 's> {
    window: Single<'w, 's, &'static mut Window, With<PrimaryWindow>>,
    entry: Single<
        'w,
        's,
        (
            &'static Interaction,
            &'static ComputedNode,
            &'static UiGlobalTransform,
        ),
        With<NameEntry>,
    >,
    label: Single<
        'w,
        's,
        (
            &'static mut Text,
            &'static mut TextColor,
            &'static mut TextShadow,
            &'static mut Node,
            &'static TextLayoutInfo,
        ),
        With<NameText>,
    >,
    caret: CaretView<'w, 's>,
    clip: ClipView<'w, 's>,
    parts: Query<'w, 's, (&'static EntryPart, &'static mut ImageNode)>,
}

type ClipView<'w, 's> =
    Single<'w, 's, &'static mut Node, (With<Clip>, Without<NameText>, Without<Caret>)>;

pub fn presentation(
    context: (Option<Res<Match>>, Res<Menu>, Res<UiData>),
    mut edit: ResMut<Edit>,
    view: View,
) {
    let View {
        window,
        entry,
        label,
        caret,
        clip,
        mut parts,
    } = view;
    let (battle, menu, data) = context;
    let menu = menu.into_inner();
    if battle.as_ref().is_some_and(|battle| battle.started)
        || !matches!(menu.page, super::super::Page::Skirmish)
    {
        return;
    }
    let data = data.into_inner();
    let mut window = window.into_inner();
    let (interaction, geometry, transform) = entry.into_inner();
    let inverse_scale = geometry.inverse_scale_factor();
    let hovered = *interaction != Interaction::None;
    let source = &data.name_entry;
    let color = if hovered {
        source.hilite
    } else {
        source.window.text_color
    };
    let border = if hovered {
        source.hilite_border
    } else {
        source.window.text_border
    };
    let (mut label, mut label_color, mut shadow, mut node, layout) = label.into_inner();
    let mut displayed = if menu.opponents[0].difficulty().is_some() {
        data.label(menu.opponents[0].label()).to_owned()
    } else {
        data.preferences.name.clone()
    };
    append_bounded(&mut displayed, &edit.composition, source.max_length - 1);
    label
        .reborrow()
        .map_unchanged(|label| &mut label.0)
        .set_if_neq(displayed);
    label_color.set_if_neq(TextColor(color));
    shadow.set_if_neq(TextShadow {
        offset: Vec2::splat(inverse_scale),
        color: border,
    });
    let mut clip = clip.into_inner();
    let (mut caret, mut visible, mut background) = caret.into_inner();
    position_content(
        (geometry, transform),
        layout.size,
        &mut window,
        &mut node,
        &mut clip,
        &mut caret,
    );
    background.set_if_neq(BackgroundColor(color));
    visible.set_if_neq(if edit.focused && (edit.draw_count >> 3) & 1 != 0 {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    if edit.focused {
        edit.draw_count = edit.draw_count.wrapping_add(1);
    }
    for (part, mut image) in &mut parts {
        let mut next = data.image(&part.0[usize::from(hovered)]);
        next.image_mode = image.image_mode.clone();
        crate::playtest_ui::set_image(&mut image, next);
    }
}

fn position_content(
    (geometry, transform): (&ComputedNode, &UiGlobalTransform),
    measured: Vec2,
    window: &mut Window,
    node: &mut Mut<Node>,
    clip: &mut Mut<Node>,
    caret: &mut Mut<Node>,
) {
    let inverse_scale = geometry.inverse_scale_factor();
    // W3DTextEntry uses integer physical pixels for its 5px margins,
    // half-width scrolling and +2px text/+7px caret positions. Reserve the
    // own-slot combo arrow in that same frame, then return to Bevy logical UI.
    let content = super::super::artwork::entry_content(geometry, transform);
    let content_width = content.size().as_ivec2().x;
    let measured = (measured / inverse_scale).as_ivec2();
    let offset = text_offset(measured.x, content_width);
    let physical_positions = IVec2::new(
        i32::from(ENTRY_TEXT_OFFSET) - offset,
        CARET_OFFSET_PIXELS + measured.x - offset,
    )
    .as_vec2();
    let positions = physical_positions * inverse_scale;
    let origin = transform.translation - geometry.size() * 0.5;
    window.ime_position = (origin
        + Vec2::new(
            physical_positions.y,
            CARET_INSET_PIXELS + measured.as_vec2().y,
        ))
        * inverse_scale;
    node.reborrow()
        .map_unchanged(|node| &mut node.left)
        .set_if_neq(px(positions.x));
    let next_clip = Node {
        left: px(CLIP_INSET_PIXELS * inverse_scale),
        right: px((CLIP_INSET_PIXELS + super::COMBO_ARROW_WIDTH) * inverse_scale),
        top: px(CLIP_INSET_PIXELS * inverse_scale),
        height: px(measured.as_vec2().y * inverse_scale),
        ..clip.clone()
    };
    clip.set_if_neq(next_clip);
    let next_caret = Node {
        left: px(positions.y),
        top: px(CARET_INSET_PIXELS * inverse_scale),
        bottom: px(CARET_INSET_PIXELS * inverse_scale),
        width: px(CARET_WIDTH_PIXELS * inverse_scale),
        ..caret.clone()
    };
    caret.set_if_neq(next_caret);
}

fn text_offset(text_width: i32, width: i32) -> i32 {
    let half = (width / 2).max(1);
    if text_width < width {
        0
    } else {
        (text_width / half - 1) * half
    }
}

#[cfg(test)]
mod tests {
    use super::{append_bounded, edit_text, text_offset};
    use bevy::{
        input::{
            ButtonState,
            keyboard::{Key, KeyboardInput},
        },
        prelude::{Entity, KeyCode},
        window::{Ime, WindowEvent},
    };

    fn key(window: Entity, text: Option<&str>) -> WindowEvent {
        WindowEvent::KeyboardInput(KeyboardInput {
            key_code: if text.is_some() {
                KeyCode::KeyA
            } else {
                KeyCode::Backspace
            },
            logical_key: text.map_or(Key::Backspace, |value| Key::Character(value.into())),
            state: ButtonState::Pressed,
            text: text.map(Into::into),
            repeat: false,
            window,
        })
    }

    #[test]
    fn ordered_ime_commit_and_cancel_release_keyboard_input_in_the_same_frame() {
        let window = Entity::from_bits(1);
        let mut name = "P".to_owned();
        let mut composition = String::new();
        let events = [
            key(window, Some("A")),
            WindowEvent::Ime(Ime::Preedit {
                window,
                value: "仮".into(),
                cursor: Some((0, 3)),
            }),
            key(window, None),
            WindowEvent::Ime(Ime::Preedit {
                window,
                value: String::new(),
                cursor: None,
            }),
            WindowEvent::Ime(Ime::Commit {
                window,
                value: "文".into(),
            }),
            // Winit suppresses the committing key itself. A later ordinary key
            // is independent even when its text equals the committed character.
            key(window, Some("文")),
            WindowEvent::Ime(Ime::Preedit {
                window,
                value: "消".into(),
                cursor: Some((0, 3)),
            }),
            WindowEvent::Ime(Ime::Preedit {
                window,
                value: String::new(),
                cursor: None,
            }),
            key(window, None),
            key(window, Some("Z")),
        ];
        for event in &events {
            edit_text(&mut composition, &mut name, event, window, 11, false);
        }
        assert_eq!(name, "PA文Z");
        assert!(composition.is_empty());
    }

    #[test]
    fn composition_replacement_disabled_and_foreign_window_keep_committed_text_exact() {
        let window = Entity::from_bits(1);
        let other = Entity::from_bits(2);
        let mut name = "Player".to_owned();
        let mut composition = String::new();
        for value in ["あ", "候補"] {
            edit_text(
                &mut composition,
                &mut name,
                &WindowEvent::Ime(Ime::Preedit {
                    window,
                    value: value.to_owned(),
                    cursor: Some((0, 3)),
                }),
                window,
                11,
                false,
            );
            assert_eq!(name, "Player");
            assert_eq!(composition, value);
        }
        for event in [
            WindowEvent::Ime(Ime::Commit {
                window: other,
                value: "別".into(),
            }),
            key(other, Some("X")),
        ] {
            edit_text(&mut composition, &mut name, &event, window, 11, false);
        }
        assert_eq!(composition, "候補");
        edit_text(
            &mut composition,
            &mut name,
            &WindowEvent::Ime(Ime::Disabled { window }),
            window,
            11,
            false,
        );
        edit_text(
            &mut composition,
            &mut name,
            &key(window, Some("🚀X")),
            window,
            11,
            false,
        );
        assert_eq!(name, "Player🚀X");
        assert!(composition.is_empty());
    }

    #[test]
    fn ime_commit_respects_remaining_utf16_capacity_without_splitting_a_scalar() {
        let window = Entity::from_bits(1);
        let mut name = "123456789".to_owned();
        let mut composition = "候補".to_owned();
        edit_text(
            &mut composition,
            &mut name,
            &WindowEvent::Ime(Ime::Commit {
                window,
                value: "🚀X".into(),
            }),
            window,
            11,
            false,
        );
        assert_eq!(name, "123456789🚀");
        assert!(composition.is_empty());
    }

    #[test]
    fn original_scroll_uses_integer_half_width_steps() {
        assert_eq!(text_offset(134, 135), 0);
        assert_eq!(text_offset(135, 135), 67);
        assert_eq!(text_offset(201, 135), 134);
    }

    #[test]
    fn native_limit_counts_utf16_units_and_backspace_preserves_valid_text() {
        let mut name = "123456789".to_owned();
        append_bounded(&mut name, "🚀X", 11);
        assert_eq!(name, "123456789🚀");
        name.pop();
        append_bounded(&mut name, "AB\nC", 11);
        assert_eq!(name, "123456789AB");
    }
}

#[cfg(all(test, local_validation))]
mod geometry_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/menu/skirmish/name_entry/geometry_tests.rs"
    ));
}
