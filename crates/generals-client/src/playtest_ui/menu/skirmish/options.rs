//! Native starting-money combo, superweapon checkbox and horizontal speed gadget.
use super::{Action, Dropdown, Layer, Menu, ReleaseButton, UiData, at, text};
use crate::playtest_ui::{
    NativeList,
    options::slider,
    window_geometry::{WindowRect, render_rect},
};
use crate::playtest_ui::{UI_DESIGN_HEIGHT, UI_DESIGN_WIDTH};
use bevy::{prelude::*, ui::FocusPolicy, window::PrimaryWindow};

#[derive(Component)]
pub enum OptionText {
    Cash,
    Speed,
}

#[derive(Component)]
pub struct Checkbox;

#[derive(Component)]
pub struct SpeedBox {
    index: usize,
}

#[derive(Component)]
pub struct SpeedHighlight {
    index: usize,
}

#[derive(Component)]
pub struct SpeedSlider;

#[derive(Component)]
pub struct SpeedThumb;

#[derive(Resource, Default)]
pub struct SpeedInput {
    dragging: Option<f32>,
    focused: bool,
}

fn cash_label(format: &str, cash: u32) -> String {
    format.replace("%u", &cash.to_string())
}

pub(super) fn setup(commands: &mut Commands, data: &UiData) {
    commands.init_resource::<SpeedInput>();
    commands.spawn((
        Layer::SkirmishUnderlying,
        text(data.label("GUI:GameSpeed"), 10.0),
        data.window_fonts
            .window("SkirmishGameOptionsMenu.wnd:StaticTextBattleHonors1"),
        WindowRect(data.windows["SkirmishGameOptionsMenu.wnd:StaticTextBattleHonors1"]),
        at(data.windows["SkirmishGameOptionsMenu.wnd:StaticTextBattleHonors1"]),
        ZIndex(34),
    ));
    cash_setup(commands, data);
    checkbox_setup(commands, data);
    speed_setup(commands, data);
}

fn cash_setup(commands: &mut Commands, data: &UiData) {
    // The authored starting-money label has no name in the WND.
    commands.spawn((
        Layer::SkirmishUnderlying,
        text(data.label("GUI:StartingMoney"), 10.0),
        data.window_fonts
            .label("SkirmishGameOptionsMenu.wnd", "GUI:StartingMoney"),
        WindowRect(Rect::new(360.0, 334.0, 453.0, 358.0)),
        at(Rect::new(360.0, 334.0, 453.0, 358.0)),
        ZIndex(34),
    ));
    let area = data.windows["SkirmishGameOptionsMenu.wnd:ComboBoxStartingCash"];
    let parent = commands
        .spawn((
            Button,
            Action::ToggleDropdown(Dropdown::StartingCash),
            ReleaseButton { armed: false },
            Layer::SkirmishUnderlying,
            WindowRect(area),
            at(area),
            ZIndex(35),
        ))
        .id();
    super::combo_art(commands, data, parent, Dropdown::StartingCash);
    let clip = super::super::artwork::entry_clip(commands, parent);
    let child = commands
        .spawn((
            OptionText::Cash,
            super::super::artwork::EntryLabel { parent, clip },
            text("", 10.0),
            data.window_fonts
                .window("SkirmishGameOptionsMenu.wnd:ComboBoxStartingCash"),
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
    commands.entity(clip).add_child(child);
    commands.spawn((
        Button,
        Action::CloseDropdown,
        Layer::Dropdown(Dropdown::StartingCash),
        at(Rect::new(0.0, 0.0, UI_DESIGN_WIDTH, UI_DESIGN_HEIGHT)),
        ZIndex(43),
    ));
    let mut choices = data.starting_cash.clone();
    let cash = data
        .preferences
        .starting_cash
        .unwrap_or(data.default_starting_cash);
    if !choices.contains(&cash) {
        choices.push(cash);
    }
    let count = f32::from(u16::try_from(choices.len()).expect("native money choices"));
    let list_height = count * 14.0;
    let bottom = area.max.y + list_height + 4.0;
    commands.spawn((
        Layer::Dropdown(Dropdown::StartingCash),
        NativeList(Dropdown::StartingCash),
        FocusPolicy::Block,
        Node {
            border: UiRect::all(px(1)),
            ..at(Rect::new(area.min.x, area.max.y, area.max.x, bottom))
        },
        BackgroundColor(Color::BLACK),
        BorderColor::all(Color::srgb_u8(49, 55, 168)),
        ZIndex(44),
    ));
    for (index, cash) in choices.into_iter().enumerate() {
        let offset = f32::from(u16::try_from(index).expect("native money choices")) * 14.0;
        let top = area.max.y + offset + 2.0;
        super::row(
            commands,
            data,
            (Dropdown::StartingCash, index),
            Rect::new(area.min.x + 2.0, top, area.max.x - 2.0, top + 14.0),
            Action::ChooseStartingCash(cash),
            &cash_label(data.label("GUI:StartingMoneyFormat"), cash),
        );
    }
}

fn checkbox_setup(commands: &mut Commands, data: &UiData) {
    let area = data.windows["SkirmishGameOptionsMenu.wnd:CheckboxLimitSuperweapons"];
    let parent = commands
        .spawn((
            Button,
            Action::ToggleSuperweaponLimit,
            ReleaseButton { armed: false },
            Layer::SkirmishUnderlying,
            WindowRect(area),
            at(area),
            ZIndex(35),
        ))
        .id();
    let child = commands
        .spawn((
            Checkbox,
            data.image("Active-Unchecked"),
            Node {
                position_type: PositionType::Absolute,
                top: percent(3.0 / area.height() * 100.0),
                width: percent((area.height() - 6.0) / area.width() * 100.0),
                height: percent((area.height() - 6.0) / area.height() * 100.0),
                ..default()
            },
        ))
        .id();
    commands.entity(parent).add_child(child);
    let child = commands
        .spawn((
            text(data.label("GUI:LimitSuperweapons"), 10.0),
            data.window_fonts
                .window("SkirmishGameOptionsMenu.wnd:CheckboxLimitSuperweapons"),
            Node {
                position_type: PositionType::Absolute,
                left: percent(area.height() / area.width() * 100.0),
                top: percent(5.0 / area.height() * 100.0),
                ..default()
            },
        ))
        .id();
    commands.entity(parent).add_child(child);
}

fn speed_setup(commands: &mut Commands, data: &UiData) {
    commands.spawn((
        OptionText::Speed,
        crate::playtest_ui::static_text::StaticTextEnabled(true),
        TextShadow {
            offset: Vec2::ONE,
            color: Color::BLACK,
        },
        Layer::SkirmishUnderlying,
        text("", 10.0),
        data.window_fonts
            .window("SkirmishGameOptionsMenu.wnd:StaticTextGameSpeed"),
        WindowRect(data.windows["SkirmishGameOptionsMenu.wnd:StaticTextGameSpeed"]),
        at(data.windows["SkirmishGameOptionsMenu.wnd:StaticTextGameSpeed"]),
        ZIndex(35),
    ));
    let area = data.windows["SkirmishGameOptionsMenu.wnd:SliderGameSpeed"];
    let parent = commands
        .spawn((
            SpeedSlider,
            Layer::SkirmishUnderlying,
            WindowRect(area),
            at(area),
            ZIndex(35),
        ))
        .id();
    let thumb = commands
        .spawn((SpeedThumb, data.image("arrow"), Node::default(), ZIndex(3)))
        .id();
    commands.entity(parent).add_child(thumb);
}

fn speed_bounds() -> [i32; 2] {
    [
        i32::from(crate::settings::skirmish_preferences::MIN_GAME_SPEED),
        i32::from(crate::settings::skirmish_preferences::UNLIMITED_GAME_SPEED),
    ]
}

fn local_node(rect: Rect, parent: Rect, dpi: f32) -> Node {
    let rect = Rect::from_corners((rect.min - parent.min) / dpi, (rect.max - parent.min) / dpi);
    Node {
        position_type: PositionType::Absolute,
        left: px(rect.min.x),
        top: px(rect.min.y),
        width: px(rect.width()),
        height: px(rect.height()),
        ..default()
    }
}

fn thumb_position(area: Rect, speed: u8) -> Option<f32> {
    slider::thumb(area, i32::from(speed), speed_bounds()).map(|thumb| thumb.min.x - area.min.x)
}

fn dragged_speed(area: Rect, left: f32, mouse: f32) -> Option<u8> {
    slider::drag(area, left, mouse, speed_bounds())
        .map(|speed| u8::try_from(speed).expect("source speed range"))
}

fn speed_input(
    menu: &mut Menu,
    input: &mut SpeedInput,
    buttons: &ButtonInput<MouseButton>,
    area: Rect,
    cursor: Option<Vec2>,
    active: bool,
) {
    let active = active && slider::drawable(area);
    let hovered = cursor.is_some_and(|cursor| area.contains(cursor));
    if !active {
        input.dragging = None;
        input.focused = false;
    }
    if active && menu.open.is_none() {
        if buttons.just_pressed(MouseButton::Left) {
            input.focused = hovered;
        }
        if buttons.just_pressed(MouseButton::Left) && hovered {
            let x = cursor.expect("hovered cursor").x - area.min.x;
            let thumb = thumb_position(area, menu.game_speed).expect("active source slider travel");
            input.dragging = (thumb..=thumb + 13.0).contains(&x).then_some(x - thumb);
        }
        if let Some(offset) = input.dragging {
            if buttons.pressed(MouseButton::Left)
                && let Some(cursor) = cursor
                && let Some(speed) = dragged_speed(area, cursor.x - offset, cursor.x)
            {
                menu.game_speed = speed;
            }
        } else if buttons.just_released(MouseButton::Left)
            && hovered
            && let Some(speed) = slider::page(
                area,
                i32::from(menu.game_speed),
                cursor.expect("hovered cursor").x,
                speed_bounds(),
            )
        {
            menu.game_speed = u8::try_from(speed).expect("source speed range");
        }
    }
    if buttons.just_released(MouseButton::Left) {
        input.dragging = None;
    }
}

fn pointer(window: &Window) -> Option<Vec2> {
    window.physical_cursor_position()
}

pub fn update(
    mut menu: ResMut<Menu>,
    data: Res<UiData>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut keys: MessageReader<bevy::input::keyboard::KeyboardInput>,
    battle: Option<Res<crate::playtest::Match>>,
    windows: Query<(Entity, &Window), With<PrimaryWindow>>,
    mut input: ResMut<SpeedInput>,
) {
    let data = data.into_inner();
    let buttons = buttons.into_inner();
    let battle = battle.map(Res::into_inner);
    let active = battle.as_ref().is_none_or(|battle| !battle.in_game())
        && matches!(menu.page, super::super::Page::Skirmish);
    let Ok((window_entity, window)) = windows.single() else {
        return;
    };
    let area = render_rect(
        data.windows["SkirmishGameOptionsMenu.wnd:SliderGameSpeed"],
        window.physical_size().as_vec2(),
    );
    let cursor = pointer(window);
    speed_input(
        &mut menu,
        &mut input,
        buttons,
        area,
        cursor,
        active && window.focused,
    );
    for event in keys.read() {
        if event.window == window_entity
            && active
            && window.focused
            && menu.open.is_none()
            && input.focused
        {
            speed_key(&mut menu, event);
        }
    }
}

// GadgetHorizontalSlider::GWM_CHAR intentionally reverses horizontal keys.
// Every DOWN, including OS repeats, steps by two. Empty skirmish TabList leaves
// focus unchanged for Tab/Up/Down; Escape propagates to the parent on release.
fn speed_key(menu: &mut Menu, event: &bevy::input::keyboard::KeyboardInput) {
    if !event.state.is_pressed() {
        return;
    }
    match event.key_code {
        KeyCode::ArrowRight
            if menu.game_speed > crate::settings::skirmish_preferences::MIN_GAME_SPEED + 1 =>
        {
            menu.game_speed -= 2;
        }
        KeyCode::ArrowLeft
            if menu.game_speed < crate::settings::skirmish_preferences::MAX_LIMITED_GAME_SPEED =>
        {
            menu.game_speed += 2;
        }
        _ => {}
    }
}

type OptionLabels<'w, 's> = Query<
    'w,
    's,
    (
        &'static OptionText,
        &'static mut Text,
        &'static mut TextColor,
        Option<&'static mut crate::playtest_ui::static_text::StaticTextEnabled>,
        Option<&'static mut TextShadow>,
    ),
>;

pub fn labels(menu: Res<Menu>, data: Res<UiData>, mut labels: OptionLabels) {
    let menu = menu.into_inner();
    let data = data.into_inner();
    for (field, mut label, mut color, enabled, shadow) in &mut labels {
        let value = match field {
            OptionText::Cash => {
                cash_label(data.label("GUI:StartingMoneyFormat"), menu.starting_cash)
            }
            OptionText::Speed => {
                let active = menu.game_speed
                    > crate::settings::skirmish_preferences::MAX_LIMITED_GAME_SPEED
                    || menu.game_speed != data.default_game_speed;
                if let Some(mut enabled) = enabled {
                    enabled.0 = active;
                }
                let draw = data
                    .window_fonts
                    .window("SkirmishGameOptionsMenu.wnd:StaticTextGameSpeed")
                    .static_draw
                    .expect("native speed static draw data")
                    .colors(Some(active));
                color.set_if_neq(TextColor(draw.text));
                if let Some(mut shadow) = shadow {
                    shadow.color = draw.text_border;
                }
                if menu.game_speed > crate::settings::skirmish_preferences::MAX_LIMITED_GAME_SPEED {
                    "--".into()
                } else {
                    format!("{:2}", menu.game_speed)
                }
            }
        };
        label.0 = value;
    }
}

pub fn checkbox(
    menu: Res<Menu>,
    data: Res<UiData>,
    mut checks: Query<&mut ImageNode, With<Checkbox>>,
    actions: Query<(&Action, &Interaction)>,
) {
    let menu = menu.into_inner();
    let data = data.into_inner();
    let hovered = actions.iter().any(|(action, interaction)| {
        matches!(action, Action::ToggleSuperweaponLimit) && *interaction != Interaction::None
    });
    for mut image in &mut checks {
        image.image = data
            .image(if menu.superweapon_restricted {
                "Active-Checked"
            } else if hovered {
                "Active-HiLighted"
            } else {
                "Active-Unchecked"
            })
            .image;
    }
}

type BoxNodes<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SpeedBox,
        &'static mut Node,
        &'static mut ImageNode,
    ),
    Without<SpeedHighlight>,
>;
type HighlightNodes<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SpeedHighlight,
        &'static mut Node,
        &'static mut Visibility,
    ),
    Without<SpeedBox>,
>;

pub fn boxes(
    mut commands: Commands,
    resources: (Res<Menu>, Res<UiData>, Option<Res<crate::playtest::Match>>),
    window: Single<&Window, With<PrimaryWindow>>,
    parent: Single<Entity, With<SpeedSlider>>,
    mut pieces: (BoxNodes, HighlightNodes),
) {
    let (menu, data, battle) = resources;
    let window = window.into_inner();
    let parent = parent.into_inner();
    let area = render_rect(
        data.windows["SkirmishGameOptionsMenu.wnd:SliderGameSpeed"],
        window.physical_size().as_vec2(),
    );
    let hovered = battle.as_ref().is_none_or(|battle| !battle.in_game())
        && matches!(menu.page, super::super::Page::Skirmish)
        && pointer(window).is_some_and(|cursor| area.contains(cursor));
    let geometry = slider::boxes(
        area,
        window.physical_size().as_vec2().x / UI_DESIGN_WIDTH,
        data.image_size("hilightedbox").x,
        i32::from(menu.game_speed),
        speed_bounds(),
    );
    let old_boxes = pieces.0.iter().count();
    let old_highlights = pieces.1.iter().count();
    for (entity, part, mut node, mut image) in &mut pieces.0 {
        let Some(rect) = geometry.box_rect(part.index) else {
            commands.entity(entity).despawn();
            continue;
        };
        node.set_if_neq(local_node(rect, area, window.scale_factor()));
        image.image = data
            .image(if part.index < geometry.selected {
                "hilightedbox"
            } else {
                "dehilightedbox"
            })
            .image;
    }
    for (entity, part, mut node, mut visibility) in &mut pieces.1 {
        let Some(rect) = geometry.highlight(part.index) else {
            commands.entity(entity).despawn();
            continue;
        };
        node.set_if_neq(local_node(rect, area, window.scale_factor()));
        visibility.set_if_neq(if hovered {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    spawn_boxes(
        &mut commands,
        &data,
        parent,
        &geometry,
        area,
        window.scale_factor(),
        old_boxes,
    );
    spawn_highlights(
        &mut commands,
        &data,
        parent,
        &geometry,
        area,
        (window.scale_factor(), hovered),
        old_highlights,
    );
}

fn spawn_boxes(
    commands: &mut Commands,
    data: &UiData,
    parent: Entity,
    geometry: &slider::Boxes,
    area: Rect,
    dpi: f32,
    first: usize,
) {
    for index in first..geometry.count {
        let child = commands
            .spawn((
                SpeedBox { index },
                data.image(if index < geometry.selected {
                    "hilightedbox"
                } else {
                    "dehilightedbox"
                }),
                local_node(geometry.box_rect(index).expect("box index"), area, dpi),
                ZIndex(1),
            ))
            .id();
        commands.entity(parent).add_child(child);
    }
}

fn spawn_highlights(
    commands: &mut Commands,
    data: &UiData,
    parent: Entity,
    geometry: &slider::Boxes,
    area: Rect,
    state: (f32, bool),
    first: usize,
) {
    let (dpi, hovered) = state;
    for index in first..geometry.count {
        let Some(rect) = geometry.highlight(index) else {
            continue;
        };
        let child = commands
            .spawn((
                SpeedHighlight { index },
                // The aligned outline has a transparent center. Draw its
                // authored edge above opaque cells and below the thumb.
                ZIndex(2),
                data.image("linebox"),
                local_node(rect, area, dpi),
                if hovered {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                },
            ))
            .id();
        commands.entity(parent).add_child(child);
    }
}

pub fn thumb(
    menu: Res<Menu>,
    data: Res<UiData>,
    battle: Option<Res<crate::playtest::Match>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut thumbs: Query<(&mut Node, &mut Visibility), With<SpeedThumb>>,
) {
    let menu = menu.into_inner();
    let data = data.into_inner();
    let Ok(window) = windows.single() else {
        return;
    };
    let area = render_rect(
        data.windows["SkirmishGameOptionsMenu.wnd:SliderGameSpeed"],
        window.physical_size().as_vec2(),
    );
    let battle = battle.map(Res::into_inner);
    let hovered = battle.as_ref().is_none_or(|battle| !battle.in_game())
        && matches!(menu.page, super::super::Page::Skirmish)
        && pointer(window).is_some_and(|cursor| area.contains(cursor));
    for (mut node, mut visibility) in &mut thumbs {
        let Some(thumb) = slider::thumb(area, i32::from(menu.game_speed), speed_bounds()) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        node.set_if_neq(local_node(thumb, area, window.scale_factor()));
        *visibility = if hovered {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/menu/skirmish/options/tests/installed_items.rs"
    ));

    #[test]
    fn native_speed_drag_preserves_bounds_and_truncated_thumb_coordinates() {
        let area = Rect::new(176.0, 344.0, 266.0, 371.0);
        assert_eq!(dragged_speed(area, 164.0, 170.0), Some(15));
        assert_eq!(dragged_speed(area, 264.0, 270.0), Some(61));
        assert_eq!(dragged_speed(area, 201.0, 207.0), Some(29));
        assert_eq!(
            thumb_position(area, 30).unwrap().to_bits(),
            25.0_f32.to_bits()
        );
        assert_eq!(
            thumb_position(area, 61).unwrap().to_bits(),
            77.0_f32.to_bits()
        );
    }

    #[test]
    fn source_speed_geometry_uses_integer_render_boxes_and_two_pixel_gaps() {
        let authored = Rect::new(176.0, 344.0, 266.0, 371.0);
        for (viewport, count, first, last_thumb_x) in [
            (
                Vec2::new(800.0, 600.0),
                7,
                Rect::new(176.0, 344.0, 187.0, 355.0),
                266.0_f32,
            ),
            (
                Vec2::new(1600.0, 1200.0),
                7,
                Rect::new(358.0, 688.0, 380.0, 710.0),
                532.0,
            ),
            (
                Vec2::new(3600.0, 2260.0),
                7,
                Rect::new(816.0, 1295.0, 865.0, 1344.0),
                1197.0,
            ),
            (
                Vec2::new(1111.0, 777.0),
                7,
                Rect::new(247.0, 445.0, 262.0, 460.0),
                368.0,
            ),
            (
                Vec2::new(317.0, 239.0),
                6,
                Rect::new(69.0, 137.0, 73.0, 141.0),
                105.0,
            ),
        ] {
            let area = render_rect(authored, viewport);
            let geometry = slider::boxes(area, viewport.x / 800.0, 11.0, 30, [15, 61]);
            assert_eq!(geometry.count, count);
            assert_eq!(geometry.box_rect(0), Some(first));
            let next = geometry.box_rect(1).unwrap();
            assert_eq!((next.min.x - first.max.x).to_bits(), 2.0_f32.to_bits());
            assert!(geometry.box_rect(count).is_none());
            let thumb = slider::thumb(area, 61, [15, 61]).unwrap();
            assert_eq!(thumb.width().to_bits(), 13.0_f32.to_bits());
            // Native f32 ticks then integer truncation can stop one pixel short.
            assert_eq!(thumb.max.x.to_bits(), last_thumb_x.to_bits());
            for dpi in [1.0, 1.25, 2.0] {
                let node = local_node(first, area, dpi);
                let (Val::Px(width), Val::Px(left)) = (node.width, node.left) else {
                    panic!("render-space slider rectangles require logical pixel dimensions");
                };
                // Taffy rounds logical geometry back to physical pixel edges.
                assert_eq!((width * dpi).round().to_bits(), first.width().to_bits());
                assert_eq!(
                    (left * dpi).round().to_bits(),
                    (first.min.x - area.min.x).to_bits()
                );
            }
        }
    }
}
