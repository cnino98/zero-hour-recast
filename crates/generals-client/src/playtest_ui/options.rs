//! Original `OptionsMenu` edits a snapshot and applies only on Accept.
use super::{Action, Layer, Menu, ReleaseButton, UiData, at, text};
use crate::playtest_ui::{UI_DESIGN_HEIGHT, UI_DESIGN_WIDTH};
use crate::{
    input::Mouse,
    playtest::CameraRig,
    settings::options_preferences::{Draft, Preferences},
    source_audio::SourceAudio,
};
use bevy::{
    ecs::system::SystemParam,
    input::{ButtonState, keyboard::KeyboardInput, mouse::MouseButtonInput},
    prelude::*,
    window::PrimaryWindow,
};

mod display;
pub mod graphics;
pub(super) mod slider;
#[cfg(any(test, local_validation))]
pub mod verification;
use slider::Slider;

// The shell and match register separate, conditionally active Options handlers.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ApplyOptions;

pub enum Request {
    Open,
    Back,
    Accept,
    Defaults,
    Alternate,
    Retaliation,
    DoubleClickAttackMove,
    KeepResolution,
    RevertResolution,
}
#[derive(Resource)]
pub struct Editor {
    display: display::Selection,
    graphics: graphics::Edit,
    request: Option<Request>,
    draft: Draft,
    focused: Option<Slider>,
    dragging: Option<(Slider, f32)>,
    track: Option<Slider>,
}

impl Editor {
    pub const fn confirming_resolution(&self) -> bool {
        self.display.previous.is_some()
    }
}

pub fn activate(action: &Action, editor: &mut Editor) -> bool {
    if editor.display.previous.is_some() {
        return matches!(
            action,
            Action::Options
                | Action::OptionsBack
                | Action::OptionsAccept
                | Action::OptionsDefaults
                | Action::OptionsAlternate
                | Action::OptionsRetaliation
                | Action::OptionsDoubleClickAttackMove
        );
    }
    if let Action::Graphics(action) = action {
        if matches!(action, graphics::Action::Open(_)) {
            editor.focused = None;
        }
        let resolution = editor
            .graphics
            .resolution_choice(*action)
            .and_then(|row| editor.display.modes.get(row).copied());
        editor.graphics.activate(*action);
        if let Some(resolution) = resolution {
            editor.draft.resolution = resolution;
        }
        return true;
    }
    if editor.graphics.advanced() {
        return true;
    }
    editor.request = Some(match action {
        Action::Options => Request::Open,
        Action::OptionsBack => Request::Back,
        Action::OptionsAccept => Request::Accept,
        Action::OptionsDefaults => Request::Defaults,
        Action::OptionsAlternate => Request::Alternate,
        Action::OptionsRetaliation => Request::Retaliation,
        Action::OptionsDoubleClickAttackMove => Request::DoubleClickAttackMove,
        _ => return false,
    });
    true
}

#[derive(Component)]
pub struct BoxPart {
    slider: Slider,
    index: usize,
    highlight: bool,
}
#[derive(Component)]
pub struct Thumb(Slider);
#[derive(Component)]
pub enum Checkbox {
    Alternate,
    Retaliation,
    DoubleClickAttackMove,
}

impl Checkbox {
    const fn name(&self) -> &'static str {
        match self {
            Self::Alternate => "CheckAlternateMouse",
            Self::Retaliation => "Retaliation",
            Self::DoubleClickAttackMove => "CheckDoubleClickAttackMove",
        }
    }
    const fn checked(&self, draft: &Draft) -> bool {
        match self {
            Self::Alternate => draft.alternate_mouse,
            Self::Retaliation => draft.retaliation,
            Self::DoubleClickAttackMove => draft.double_click_attack_move,
        }
    }
}

pub fn setup(commands: &mut Commands, data: &UiData) {
    commands.insert_resource(Editor {
        display: display::Selection::new(),
        graphics: graphics::Edit::default(),
        request: None,
        draft: Draft {
            resolution: [800, 600],
            gamma: 50,
            music: 0,
            sfx: 0,
            voice: 0,
            scroll: 0,
            alternate_mouse: false,
            retaliation: true,
            double_click_attack_move: false,
        },
        focused: None,
        dragging: None,
        track: None,
    });
    backdrop(commands, data);
    for label in &data.options.labels {
        let font = label.font_tag.as_ref().map_or_else(
            || data.window_fonts.window(&label.name),
            |tag| data.window_fonts.label("OptionsMenu.wnd", tag),
        );
        commands
            .spawn((
                Layer::Options,
                super::window_geometry::WindowRect(label.area),
                Node {
                    align_items: AlignItems::Center,
                    ..at(label.area)
                },
                ZIndex(62),
            ))
            .with_children(|parent| {
                parent.spawn((text(&label.text, font.points), font));
            });
    }
    for (action, name, label) in [
        (Action::OptionsBack, "ButtonBack", "GUI:Cancel"),
        (Action::OptionsAccept, "ButtonAccept", "GUI:Accept"),
        (Action::OptionsDefaults, "ButtonDefaults", "GUI:Defaults"),
    ] {
        let entity = super::menu::button_at_size(
            commands,
            data,
            action,
            Layer::Options,
            data.options.area(name),
            data.label(label),
            data.window_fonts.window(&format!("OptionsMenu.wnd:{name}")),
        );
        commands.entity(entity).insert(ZIndex(65));
    }
    checkboxes(commands, data);
    display::setup(commands, data);
    // The two physical-pixel gaps only reduce the source box count.
    for slider in Slider::ALL {
        let capacity = num_traits::ToPrimitive::to_usize(
            &(slider.area(data).width() / data.image_size("hilightedbox").x).ceil(),
        )
        .expect("source box capacity")
            + 2;
        for index in 0..capacity {
            for highlight in [true, false] {
                commands.spawn((
                    BoxPart {
                        slider,
                        index,
                        highlight,
                    },
                    at(Rect::default()),
                    data.image(if highlight {
                        "linebox"
                    } else {
                        "dehilightedbox"
                    }),
                    ZIndex(if highlight { 63 } else { 62 }),
                ));
            }
        }
        commands.spawn((
            Thumb(slider),
            at(Rect::default()),
            data.image("arrow"),
            ZIndex(64),
        ));
    }
}

fn backdrop(commands: &mut Commands, data: &UiData) {
    commands.spawn((
        Layer::Options,
        at(data.options.background),
        BackgroundColor(Color::srgba_u8(2, 2, 2, 126)),
        ZIndex(59),
    ));
    commands.spawn((
        Layer::Options,
        super::window_geometry::WindowRect(data.options.area("OptionsMenuParentOld")),
        super::window_geometry::WindowBorder,
        Node {
            border: UiRect::all(px(1)),
            ..at(data.options.area("OptionsMenuParentOld"))
        },
        BackgroundColor(Color::srgba_u8(2, 2, 2, 175)),
        BorderColor::all(Color::srgb_u8(47, 55, 168)),
        ZIndex(60),
    ));
}

fn checkboxes(commands: &mut Commands, data: &UiData) {
    for (kind, action, label) in [
        (
            Checkbox::Alternate,
            Action::OptionsAlternate,
            "GUI:AlternateMouse",
        ),
        (
            Checkbox::Retaliation,
            Action::OptionsRetaliation,
            "GUI:RetaliationTitle",
        ),
        (
            Checkbox::DoubleClickAttackMove,
            Action::OptionsDoubleClickAttackMove,
            "GUI:DoubleClickAttackMove",
        ),
    ] {
        checkbox(commands, data, kind, action, label);
    }
}

fn checkbox(commands: &mut Commands, data: &UiData, kind: Checkbox, action: Action, label: &str) {
    let area = data.options.area(kind.name());
    let font = data
        .window_fonts
        .window(&format!("OptionsMenu.wnd:{}", kind.name()));
    commands
        .spawn((
            Layer::Options,
            action,
            Button,
            ReleaseButton { armed: false },
            at(area),
            ZIndex(65),
        ))
        .with_children(|parent| {
            parent.spawn((kind, Node::default(), data.image("Active-Unchecked")));
            parent
                .spawn(Node {
                    left: percent(area.height() / area.width() * 100.0),
                    width: percent((area.width() - area.height()) / area.width() * 100.0),
                    height: percent(100),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|parent| {
                    parent
                        .spawn((text(data.label(label), font.points), font))
                        .insert(TextLayout::justify(Justify::Left).with_no_wrap());
                });
        });
}

#[derive(SystemParam)]
pub struct Input<'w, 's> {
    editor: ResMut<'w, Editor>,
    menu: Res<'w, Menu>,
    data: Res<'w, UiData>,
    window: Single<'w, 's, (Entity, &'static Window), With<PrimaryWindow>>,
}

fn slider_input_ready(editor: &mut Editor, data: &UiData, scale: Vec2) -> bool {
    let drawable = scale.min_element() > 0.0;
    if !drawable
        || editor
            .focused
            .is_some_and(|slider| !slider::drawable(slider::scale(slider.area(data), scale)))
    {
        editor.dragging = None;
        editor.track = None;
        editor.focused = None;
    }
    drawable
}

pub fn pointer(mut input: Input) {
    let (_, window) = *input.window;
    let scale = window.physical_size().as_vec2() / Vec2::new(UI_DESIGN_WIDTH, UI_DESIGN_HEIGHT);
    if !input.menu.options_open
        || !window.focused
        || !slider_input_ready(&mut input.editor, &input.data, scale)
    {
        input.editor.dragging = None;
        input.editor.track = None;
        input.editor.graphics.cancel_drag();
    }
}

pub(super) fn pointer_event(
    event: &super::release_input::PointerEvent,
    editor: &mut Editor,
    data: &UiData,
    window: &Window,
) {
    use super::release_input::PointerEvent;
    let scale = window.physical_size().as_vec2() / Vec2::new(UI_DESIGN_WIDTH, UI_DESIGN_HEIGHT);
    if !slider_input_ready(editor, data, scale) {
        return;
    }
    match event {
        PointerEvent::Button(event, point) => {
            mouse_event(event, *point, editor, data, window, scale);
        }
        PointerEvent::Move(point) => drag(*point, true, editor, data, window),
        PointerEvent::Blur => {
            editor.dragging = None;
            editor.track = None;
            editor.graphics.cancel_drag();
        }
        PointerEvent::Wheel(y, point) => {
            editor.graphics.wheel_at(*y < 0.0, *point, data, window);
        }
    }
}

fn mouse_event(
    event: &MouseButtonInput,
    point: Option<Vec2>,
    editor: &mut Editor,
    data: &UiData,
    window: &Window,
    scale: Vec2,
) {
    if editor.graphics.mouse(event, point, data, window) {
        return;
    }
    if event.button != MouseButton::Left {
        return;
    }
    let Some(point) = point else {
        return;
    };
    if editor.display.previous.is_some() {
        if event.state == ButtonState::Released {
            editor.request = display::confirmation_request(data, point / scale);
        }
        return;
    }
    if event.state == ButtonState::Pressed {
        for slider in Slider::ALL {
            let area = slider::scale(slider.area(data), scale);
            let Some(thumb) = slider::thumb(area, slider.value(&editor.draft), slider.bounds())
            else {
                continue;
            };
            if thumb.contains(point) {
                editor.dragging = Some((slider, point.x - thumb.min.x));
                editor.focused = Some(slider);
            } else if area.contains(point) {
                editor.track = Some(slider);
                editor.focused = Some(slider);
            }
        }
    } else {
        if editor.dragging.take().is_none()
            && let Some(slider) = editor.track.take()
        {
            let area = slider::scale(slider.area(data), scale);
            if let Some(value) =
                slider::page(area, slider.value(&editor.draft), point.x, slider.bounds())
            {
                slider.set(&mut editor.draft, value);
            }
        }
        editor.track = None;
    }
}

pub(super) fn drag(
    point: Option<Vec2>,
    held: bool,
    editor: &mut Editor,
    data: &UiData,
    window: &Window,
) {
    editor.graphics.drag(point, held, data, window);
    let scale = window.physical_size().as_vec2() / Vec2::new(UI_DESIGN_WIDTH, UI_DESIGN_HEIGHT);
    if let Some((kind, offset)) = editor.dragging
        && let Some(point) = point
    {
        if held {
            if let Some(value) = slider::drag(
                slider::scale(kind.area(data), scale),
                point.x - offset,
                point.x,
                kind.bounds(),
            ) {
                kind.set(&mut editor.draft, value);
            }
        } else {
            editor.dragging = None;
        }
    }
}

pub(super) fn key_event(
    event: &KeyboardInput,
    editor: &mut Editor,
    data: &UiData,
    key_state: &mut ButtonInput<KeyCode>,
) {
    let selected = editor.graphics.selected_mode();
    if editor.graphics.key(event, data) {
        if selected != editor.graphics.selected_mode()
            && let Some(mode) = editor.display.modes.get(editor.graphics.selected_mode())
        {
            editor.draft.resolution = *mode;
        }
        if event.key_code == KeyCode::Escape {
            key_state.clear_just_pressed(KeyCode::Escape);
            key_state.clear_just_released(KeyCode::Escape);
        }
        return;
    }
    if event.key_code == KeyCode::Escape && event.state == ButtonState::Released {
        editor.request = Some(if editor.display.previous.is_some() {
            Request::RevertResolution
        } else {
            Request::Back
        });
        key_state.clear_just_pressed(KeyCode::Escape);
        key_state.clear_just_released(KeyCode::Escape);
    } else if event.state == ButtonState::Pressed
        && editor.display.previous.is_none()
        && let Some(slider) = editor.focused
    {
        let value = slider.value(&editor.draft);
        let [min, max] = slider.bounds();
        // Native horizontal-slider arrows are reversed and move by two.
        if event.key_code == KeyCode::ArrowRight && value > min + 1 {
            slider.set(&mut editor.draft, value - 2);
        } else if event.key_code == KeyCode::ArrowLeft && value < max - 1 {
            slider.set(&mut editor.draft, value + 2);
        }
    }
}

type BoxView<'a> = (
    &'a BoxPart,
    &'a mut Node,
    &'a mut ImageNode,
    &'a mut Visibility,
);
type ThumbView<'a> = (&'a Thumb, &'a mut Node, &'a mut Visibility);
type CheckView<'a> = (&'a Checkbox, &'a mut Node, &'a mut ImageNode);
type BoxFilter = (Without<Thumb>, Without<Checkbox>, Without<display::Part>);
type ThumbFilter = (Without<BoxPart>, Without<Checkbox>, Without<display::Part>);
type CheckFilter = (
    With<Checkbox>,
    Without<BoxPart>,
    Without<Thumb>,
    Without<display::Part>,
);

#[derive(SystemParam)]
pub struct Presentation<'w, 's> {
    commands: Commands<'w, 's>,
    window_entity: Single<'w, 's, Entity, With<PrimaryWindow>>,
    editor: ResMut<'w, Editor>,
    menu: ResMut<'w, Menu>,
    data: Res<'w, UiData>,
    visible: Local<'s, bool>,
    preferences: Option<ResMut<'w, Preferences>>,
    lod: Option<Res<'w, crate::settings::graphics_settings::GameLod>>,
    audio: Option<ResMut<'w, SourceAudio>>,
    mouse: Option<ResMut<'w, Mouse>>,
    camera: Option<ResMut<'w, CameraRig>>,
    battle: Option<ResMut<'w, crate::playtest::Match>>,
    window: Single<'w, 's, &'static mut Window, With<PrimaryWindow>>,
    monitors: Query<'w, 's, &'static bevy::window::Monitor>,
    current_monitor: Query<'w, 's, &'static bevy::window::OnMonitor, With<PrimaryWindow>>,
    display_images: Query<'w, 's, (&'static display::Part, &'static mut ImageNode)>,
    display_texts: Query<
        'w,
        's,
        (
            &'static display::Part,
            &'static mut Text,
            &'static mut TextColor,
        ),
    >,
    display_visibility: Query<'w, 's, (&'static display::Part, &'static mut Visibility)>,
    boxes: Query<'w, 's, BoxView<'static>, BoxFilter>,
    thumbs: Query<'w, 's, ThumbView<'static>, ThumbFilter>,
    checks: Query<'w, 's, CheckView<'static>, CheckFilter>,
}

pub fn update(mut view: Presentation) {
    if !requests(&mut view) {
        return;
    }
    if !view.menu.options_open && !*view.visible {
        return;
    }
    *view.visible = view.menu.options_open;
    display::present(
        &view.editor,
        view.menu.options_open,
        &view.data,
        &mut view.display_images,
        &mut view.display_texts,
        &mut view.display_visibility,
    );
    let base_open = view.menu.options_open && !view.editor.confirming_resolution();
    let window = &*view.window;
    let scale = window.physical_size().as_vec2() / Vec2::new(UI_DESIGN_WIDTH, UI_DESIGN_HEIGHT);
    if window.physical_size().min_element() == 0 {
        for (_, _, _, mut visibility) in &mut view.boxes {
            *visibility = Visibility::Hidden;
        }
        for (_, _, mut visibility) in &mut view.thumbs {
            *visibility = Visibility::Hidden;
        }
        return;
    }

    let cursor = window
        .cursor_position()
        .map(|point| point * window.scale_factor());
    for (part, mut node, mut image, mut visibility) in &mut view.boxes {
        let area = slider::scale(part.slider.area(&view.data), scale);
        let hovered = cursor.is_some_and(|point| area.contains(point));
        let layout = slider::boxes(
            area,
            scale.x,
            view.data.image_size("hilightedbox").x,
            part.slider.value(&view.editor.draft),
            part.slider.bounds(),
        );
        let rect = if part.highlight && hovered {
            layout.highlight(part.index)
        } else if !part.highlight {
            layout.box_rect(part.index)
        } else {
            None
        };
        *visibility = if base_open && rect.is_some() {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if let Some(rect) = rect {
            *node = at(slider::scale(rect, Vec2::ONE / scale));
            *image = view.data.image(if part.highlight {
                "linebox"
            } else if part.index < layout.selected {
                "hilightedbox"
            } else {
                "dehilightedbox"
            });
        }
    }
    for (part, mut node, mut visibility) in &mut view.thumbs {
        let Some(thumb) = slider::thumb(
            slider::scale(part.0.area(&view.data), scale),
            part.0.value(&view.editor.draft),
            part.0.bounds(),
        ) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        *node = at(slider::scale(thumb, Vec2::ONE / scale));
        let hovered = cursor
            .is_some_and(|point| slider::scale(part.0.area(&view.data), scale).contains(point));
        *visibility = if base_open && hovered {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    present_checks(&mut view, scale, cursor);
}

fn present_checks(view: &mut Presentation, scale: Vec2, cursor: Option<Vec2>) {
    for (kind, mut node, mut image) in &mut view.checks {
        let area = slider::scale(view.data.options.area(kind.name()), scale);
        let size = area.height() - 6.0;
        *node = Node {
            position_type: PositionType::Absolute,
            left: percent(0),
            top: percent(3.0 / area.height() * 100.0),
            width: percent(size / area.width() * 100.0),
            height: percent(size / area.height() * 100.0),
            ..default()
        };
        let hovered = cursor.is_some_and(|point| area.contains(point));
        *image = view.data.image(if kind.checked(&view.editor.draft) {
            "Active-Checked"
        } else if hovered {
            "Active-HiLighted"
        } else {
            "Active-Unchecked"
        });
    }
}

fn restore_resolution(
    editor: &mut Editor,
    preferences: &mut Preferences,
    window: &mut Window,
    entity: Entity,
    commands: &mut Commands,
) -> bool {
    let Some((previous, mode)) = editor.display.previous else {
        return true;
    };
    let mut draft = preferences.draft();
    draft.resolution = previous;
    if let Err(error) = preferences.save(&draft) {
        error!("Unable to revert display options: {error}");
        return false;
    }
    editor.display.previous = None;
    window.mode = mode;
    super::window_geometry::request_size(commands, entity, window, previous);
    true
}

fn accept_resolution(view: &mut Presentation, resolution: [u32; 2]) {
    let previous = view.window.physical_size().to_array();
    if view.editor.display.enabled && resolution != previous {
        view.editor.display.previous = Some((previous, view.window.mode));
        super::window_geometry::request_resolution(
            &mut view.commands,
            *view.window_entity,
            &mut view.window,
            resolution,
        );
    } else {
        view.menu.options_open = false;
    }
}

fn initialize_editor(
    editor: &mut Editor,
    preferences: &Preferences,
    lod: Option<&crate::settings::graphics_settings::GameLod>,
    data: &UiData,
    monitor: Option<&bevy::window::Monitor>,
    window: &Window,
    enabled: bool,
) {
    editor.draft = preferences.draft();
    editor.graphics.load(preferences, lod, enabled, data);
    let current = window.physical_size().to_array();
    editor.draft.resolution = current;
    editor.display.load(monitor, current, enabled);
    editor.graphics.set_modes(&editor.display.modes, current);
    editor.focused = None;
}

fn requests(view: &mut Presentation) -> bool {
    if let Some(request) = view.editor.request.take() {
        let Some(preferences) = view.preferences.as_deref_mut() else {
            return false;
        };
        if view.editor.display.previous.is_some()
            && !matches!(request, Request::RevertResolution | Request::KeepResolution)
        {
            return true;
        }
        match request {
            Request::Open => {
                let monitor = view
                    .current_monitor
                    .iter()
                    .next()
                    .and_then(|id| view.monitors.get(id.0).ok());
                initialize_editor(
                    &mut view.editor,
                    preferences,
                    view.lod.as_deref(),
                    &view.data,
                    monitor,
                    &view.window,
                    view.battle.as_ref().is_none_or(|battle| !battle.in_game()),
                );
                view.menu.options_open = true;
            }
            Request::KeepResolution => {
                view.editor.display.previous = None;
                view.menu.options_open = false;
            }
            Request::Back | Request::RevertResolution => {
                if !restore_resolution(
                    &mut view.editor,
                    preferences,
                    &mut view.window,
                    *view.window_entity,
                    &mut view.commands,
                ) {
                    return false;
                }
                view.editor.graphics.close_list();
                view.menu.options_open = false;
                view.editor.dragging = None;
            }
            Request::Defaults => {
                if view.editor.display.previous.is_none() {
                    let resolution = view.editor.draft.resolution;
                    view.editor.draft = preferences.defaults();
                    view.editor.draft.resolution = resolution;
                }
            }
            Request::Alternate => {
                view.editor.draft.alternate_mouse = !view.editor.draft.alternate_mouse;
            }
            Request::Retaliation => view.editor.draft.retaliation = !view.editor.draft.retaliation,
            Request::DoubleClickAttackMove => {
                view.editor.draft.double_click_attack_move =
                    !view.editor.draft.double_click_attack_move;
            }
            Request::Accept => {
                view.editor.graphics.close_list();
                view.editor.dragging = None;
                view.editor.track = None;
                if !view.editor.display.enabled {
                    view.editor.draft.resolution = view.window.physical_size().to_array();
                }
                match preferences.save_graphics(&view.editor.draft, &view.editor.graphics.fields())
                {
                    Ok(values) => {
                        if let Some(audio) = view.audio.as_deref_mut() {
                            audio.apply_volumes(
                                values.music,
                                values.sound,
                                values.sound3d,
                                values.voice,
                            );
                            audio.apply_money_transaction_volume(values.money_transaction_volume);
                        }
                        if let Some(mouse) = view.mouse.as_deref_mut() {
                            mouse.set_alternate_mouse(values.alternate_mouse);
                            mouse.set_double_click_attack_move(values.double_click_attack_move);
                        }
                        if let Some(camera) = view.camera.as_deref_mut() {
                            camera.settings.scroll_factor = values.scroll_factor;
                        }
                        if let Some(battle) = view.battle.as_deref_mut() {
                            battle.simulation.set_retaliation(0, values.retaliation);
                        }
                        accept_resolution(view, values.resolution);
                    }
                    Err(error) => error!("Unable to save original options: {error}"),
                }
            }
        }
    }
    true
}

#[cfg(all(test, local_validation))]
mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/options/tests.rs"
    ));
}
