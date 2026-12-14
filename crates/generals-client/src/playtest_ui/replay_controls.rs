//! Native `ReplayControl.wnd`, control-bar visibility and replay fast-forward input.
use super::{UiData, at, text, window_geometry::WindowRect};
use crate::{control_bar::results, playtest::Match};
use bevy::{
    input::keyboard::Key,
    prelude::*,
    ui::FocusPolicy,
    window::{PrimaryWindow, WindowEvent},
};
use generals_assets::{content, virtual_assets::VirtualAssets};
use num_traits::ToPrimitive;
use std::{collections::BTreeMap, error::Error};

pub struct Data {
    windows: Vec<AuthoredWindow>,
    bar_key: String,
    fast_key: String,
    pause: [Pause; 2],
}
struct Pause {
    parent: results::Window,
    logo: results::Window,
}
fn pause_data(
    assets: &VirtualAssets,
    labels: &BTreeMap<String, String>,
    file: &str,
    logo: &str,
) -> Result<Pause, Box<dyn Error>> {
    let source = assets.read(&format!("window/menus/{}.wnd", file.to_ascii_lowercase()))?;
    let mut windows = BTreeMap::new();
    for block in std::str::from_utf8(&source.bytes)?
        .split("WINDOWTYPE = ")
        .skip(1)
    {
        let name = results::quoted(results::property(block, "NAME")?)?;
        windows.insert(name.to_owned(), results::window(block, labels)?);
    }
    Ok(Pause {
        parent: windows
            .remove(&format!("{file}.wnd:QuitMenuParent"))
            .ok_or("missing native quit parent")?,
        logo: windows
            .remove(&format!("{file}.wnd:{logo}"))
            .ok_or("missing native quit logo")?,
    })
}
struct AuthoredWindow {
    name: String,
    window: results::Window,
    button: bool,
    entry: bool,
    border: bool,
    colors: [[Color; 2]; 2],
    images: [Option<String>; 3],
}
impl AuthoredWindow {
    fn read(block: &str, labels: &BTreeMap<String, String>) -> Result<Self, Box<dyn Error>> {
        let image = |property: &str| -> Result<Option<String>, Box<dyn Error>> {
            let line = results::property(block, property)?;
            Ok(line
                .split("IMAGE:")
                .nth(1)
                .and_then(|part| part.split(',').next())
                .map(str::trim)
                .filter(|name| !name.eq_ignore_ascii_case("NoImage"))
                .map(str::to_owned))
        };
        let mut window = results::window(block, labels)?;
        if block.starts_with("ENTRYFIELD") {
            // setWindowText translates entry labels as literal text, unlike
            // push-button labels fetched through GameText.
            results::quoted(results::property(block, "TEXT")?)?.clone_into(&mut window.text);
        }
        let text_color = results::property(block, "TEXTCOLOR")?;
        let colors = [
            [
                results::color(text_color, "ENABLED:")?,
                results::color(text_color, "ENABLEDBORDER:")?,
            ],
            [
                results::color(text_color, "HILITE:")?,
                results::color(text_color, "HILITEBORDER:")?,
            ],
        ];
        Ok(Self {
            name: results::quoted(results::property(block, "NAME")?)?.to_owned(),
            window,
            button: block.starts_with("PUSHBUTTON"),
            entry: block.starts_with("ENTRYFIELD"),
            border: block.starts_with("USER")
                && results::property(block, "STATUS")?
                    .split('+')
                    .any(|flag| flag == "BORDER"),
            colors,
            images: [
                image("ENABLEDDRAWDATA")?,
                image("HILITEDRAWDATA")?,
                results::property(block, "HILITEDRAWDATA")?
                    .split("IMAGE:")
                    .nth(2)
                    .and_then(|part| part.split(',').next())
                    .map(str::trim)
                    .filter(|name| !name.eq_ignore_ascii_case("NoImage"))
                    .map(str::to_owned),
            ],
        })
    }
}
impl Data {
    pub fn load(
        assets: &VirtualAssets,
        labels: &BTreeMap<String, String>,
    ) -> Result<Self, Box<dyn Error>> {
        let source = assets.read("window/replaycontrol.wnd")?;
        let windows = std::str::from_utf8(&source.bytes)?
            .split("WINDOWTYPE = ")
            .skip(1)
            .map(|block| AuthoredWindow::read(block, labels))
            .collect::<Result<_, _>>()?;
        let maps = content::scan(assets.read("data/english/commandmap.ini")?)?;
        let binding = |name| -> Result<String, Box<dyn Error>> {
            let definition =
                crate::skirmish_data::definition(std::slice::from_ref(&maps), "CommandMap", name)?;
            for (key, value) in [
                ("Transition", "DOWN"),
                ("Modifiers", "NONE"),
                ("UseableIn", "GAME"),
            ] {
                if crate::skirmish_data::scalar(
                    crate::skirmish_data::field(&definition.lines, 0, key)
                        .ok_or("missing replay binding field")?,
                )? != value
                {
                    return Err(format!("unsupported replay interface binding {name} {key}").into());
                }
            }
            Ok(crate::skirmish_data::scalar(
                crate::skirmish_data::field(&definition.lines, 0, "Key")
                    .ok_or("missing replay binding key")?,
            )?
            .to_owned())
        };
        Ok(Self {
            windows,
            bar_key: binding("TOGGLE_CONTROL_BAR")?,
            fast_key: binding("TOGGLE_FAST_FORWARD_REPLAY")?,
            pause: [
                pause_data(assets, labels, "QuitMenu", "WinLoad")?,
                pause_data(assets, labels, "QuitNoSave", "WinLogo")?,
            ],
        })
    }
    pub fn pause(&self, replay: bool) -> (&results::Window, &results::Window) {
        let pause = &self.pause[usize::from(replay)];
        (&pause.parent, &pause.logo)
    }
    pub fn images(&self) -> impl Iterator<Item = &str> {
        self.windows
            .iter()
            .flat_map(|window| window.images.iter().filter_map(Option::as_deref))
            .chain(self.pause.iter().flat_map(|pause| {
                [pause.parent.image.as_deref(), pause.logo.image.as_deref()]
                    .into_iter()
                    .flatten()
            }))
            .chain([
                "TextEntryEnabledLeftEnd",
                "TextEntryEnabledRightEnd",
                "TextEntryEnabledRepeatingCenter",
                "TextEntryEnabledSmallRepeatingCenter",
            ])
    }
}

#[derive(Resource)]
pub struct Controls {
    generation: Option<u32>,
    bar_visible: bool,
    fast_forward: bool,
    logic_paused: bool,
    step_frame: Option<u64>,
    restart_generation: Option<u32>,
    offset: Vec2,
    drag: Option<Vec2>,
}
impl Default for Controls {
    fn default() -> Self {
        Self {
            generation: None,
            bar_visible: true,
            fast_forward: false,
            logic_paused: false,
            step_frame: None,
            restart_generation: None,
            offset: Vec2::ZERO,
            drag: None,
        }
    }
}
impl Controls {
    pub const fn bar_visible(&self) -> bool {
        self.bar_visible
    }
    pub const fn fast_forward(&self) -> bool {
        self.fast_forward
    }
    pub const fn logic_paused(&self) -> bool {
        self.logic_paused
    }
    pub(crate) const fn pause_on_mismatch(&mut self) {
        self.logic_paused = true;
        self.step_frame = None;
    }
    pub const fn request_restart(&mut self, generation: u32) {
        self.restart_generation = Some(generation);
    }
    pub const fn take_restart(&mut self) -> Option<u32> {
        self.restart_generation.take()
    }
    fn synchronize(&mut self, battle: &Match) {
        if self.generation != Some(battle.generation) {
            self.generation = Some(battle.generation);
            self.bar_visible = true;
            self.fast_forward = false;
            self.logic_paused = false;
            self.step_frame = None;
            self.restart_generation = None;
            self.offset = Vec2::ZERO;
            self.drag = None;
        }
        if !battle.commands.journal.replaying() {
            self.fast_forward = false;
        }
    }
}

#[derive(Component)]
pub struct Panel;
#[derive(Component)]
pub struct Piece(usize);
#[derive(Component)]
pub struct SpeedEntry;
#[derive(Component)]
pub struct SpeedClip;
#[derive(Component)]
pub struct SpeedText;
#[derive(Component)]
pub struct ReplayLabel(usize);

pub(super) fn setup(commands: &mut Commands, data: &UiData) {
    commands.init_resource::<Controls>();
    let parent = commands
        .spawn((
            Panel,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..default()
            },
            FocusPolicy::Pass,
            Visibility::Hidden,
            ZIndex(20),
        ))
        .id();
    for (index, item) in data.replay_controls.windows.iter().enumerate() {
        let mut entity = commands.spawn((
            Piece(index),
            WindowRect(item.window.area),
            at(item.window.area),
            ChildOf(parent),
            ZIndex(i32::from(item.button)),
        ));
        if item.button {
            entity.insert((
                Button,
                Node {
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..at(item.window.area)
                },
            ));
            if let Some(image) = item.images[0]
                .as_deref()
                .and_then(|name| data.optional_image(name))
            {
                entity.insert(image);
            }
        } else if !item.entry {
            entity.insert((
                BackgroundColor(item.window.background),
                BorderColor::all(item.window.border),
            ));
        }
        if index == 0 {
            entity.insert(Button);
        }
        let id = entity.id();
        if item.entry {
            speed_entry(commands, data, id, item, index);
        } else if !item.window.text.is_empty() {
            commands
                .spawn((
                    ReplayLabel(index),
                    text(&item.window.text, item.window.font_size),
                    TextShadow {
                        offset: Vec2::ONE,
                        color: item.colors[0][1],
                    },
                    data.window_fonts.window(&item.name),
                    Node {
                        width: percent(100),
                        align_self: AlignSelf::Center,
                        ..default()
                    },
                    FocusPolicy::Pass,
                    ChildOf(id),
                    ZIndex(1),
                ))
                .insert(TextColor(item.colors[0][0]));
        }
    }
}

fn speed_entry(
    commands: &mut Commands,
    data: &UiData,
    parent: Entity,
    item: &AuthoredWindow,
    index: usize,
) {
    use super::menu::artwork::{self, Family, Section, Strip};
    commands.entity(parent).insert(SpeedEntry);
    let caps = Vec2::new(
        data.image_size("TextEntryEnabledLeftEnd").x,
        data.image_size("TextEntryEnabledRightEnd").x,
    );
    for (suffix, section) in [
        ("LeftEnd", Section::Left),
        ("RepeatingCenter", Section::Center),
        ("SmallRepeatingCenter", Section::Remainder),
        ("RightEnd", Section::Right),
    ] {
        let name = format!("TextEntryEnabled{suffix}");
        artwork::piece(
            commands,
            data,
            parent,
            [name.clone(), name.clone(), name],
            Strip::new(
                parent,
                section,
                caps,
                0.,
                data.image_size("TextEntryEnabledRepeatingCenter").x,
                Family::TextEntry,
            ),
        );
    }
    let clip = commands
        .spawn((
            SpeedClip,
            Node {
                position_type: PositionType::Absolute,
                overflow: Overflow::clip(),
                ..default()
            },
            FocusPolicy::Pass,
            ChildOf(parent),
            ZIndex(1),
        ))
        .id();
    commands
        .spawn((
            SpeedText,
            ReplayLabel(index),
            TextShadow {
                offset: Vec2::ONE,
                color: item.colors[0][1],
            },
            text(&item.window.text, item.window.font_size),
            data.window_fonts.window(&item.name),
            Node {
                position_type: PositionType::Absolute,
                ..default()
            },
            FocusPolicy::Pass,
            ChildOf(clip),
        ))
        .insert((TextLayout::no_wrap(), TextColor(item.colors[0][0])));
}

pub fn speed_text(
    entry: Single<&ComputedNode, With<SpeedEntry>>,
    label: Single<(&bevy::text::TextLayoutInfo, &mut Node), With<SpeedText>>,
    clip: Single<&mut Node, (With<SpeedClip>, Without<SpeedText>)>,
) {
    let entry = entry.into_inner();
    let (layout, mut label) = label.into_inner();
    let mut clip = clip.into_inner();
    let inverse = entry.inverse_scale_factor();
    let measured = (layout.size / inverse).as_ivec2();
    let width = entry.size().as_ivec2().x - 10;
    label.left = px((2 - super::text_entry::text_offset(measured.x, width))
        .to_f32()
        .expect("native text offset")
        * inverse);
    clip.left = px(5. * inverse);
    clip.right = px(5. * inverse);
    clip.top = px(5. * inverse);
    clip.height = px(measured.y.to_f32().expect("native text height") * inverse);
}

fn source_key(key: &bevy::input::keyboard::KeyboardInput) -> String {
    if let Key::Character(value) = &key.logical_key {
        return format!("KEY_{}", value.to_ascii_uppercase());
    }
    format!("KEY_{:?}", key.key_code)
}

pub fn input(
    mut events: MessageReader<WindowEvent>,
    mut controls: ResMut<Controls>,
    mut battle: ResMut<Match>,
    data: Res<UiData>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<(Entity, &Window), With<PrimaryWindow>>,
    mut messages: Option<ResMut<crate::hud::notifications::Notifications>>,
) {
    let data = data.into_inner();
    let keys = keys.into_inner();
    controls.synchronize(&battle);
    let Ok((entity, window)) = windows.single() else {
        events.clear();
        return;
    };
    for event in events.read() {
        let WindowEvent::KeyboardInput(event) = event else {
            continue;
        };
        if event.window != entity
            || !window.focused
            || !event.state.is_pressed()
            || event.repeat
            || keys.any_pressed([
                KeyCode::ControlLeft,
                KeyCode::ControlRight,
                KeyCode::AltLeft,
                KeyCode::AltRight,
                KeyCode::SuperLeft,
                KeyCode::SuperRight,
            ])
        {
            continue;
        }
        let key = source_key(event);
        let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
        // MetaEvent::init fills these missing mappings: P/O for an observer,
        // Shift+P/Shift+O everywhere. Neither changes music/input pause state.
        let observer = battle.commands.journal.replaying() || !battle.local_player_active();
        if (shift || observer) && key == "KEY_P" {
            controls.logic_paused = !controls.logic_paused;
            controls.step_frame = None;
        } else if (shift || observer) && key == "KEY_O" {
            controls.logic_paused = false;
            controls.step_frame = Some(battle.simulation.tick + 1);
        } else if !shift && !battle.paused && key == data.replay_controls.bar_key {
            controls.bar_visible = !controls.bar_visible;
            if !controls.bar_visible {
                battle.promotions_open = false;
            }
        } else if !shift
            && !battle.paused
            && key == data.replay_controls.fast_key
            && battle.commands.journal.replaying()
        {
            controls.fast_forward = !controls.fast_forward;
            if let Some(messages) = messages.as_deref_mut() {
                let (label, fallback) = if controls.fast_forward {
                    ("gui:ff_on", "Fast Forward is on")
                } else {
                    ("gui:ff_off", "Fast Forward is off")
                };
                messages.add(
                    data.labels
                        .get(label)
                        .map_or(fallback, String::as_str)
                        .to_owned(),
                    battle.simulation.tick,
                );
            }
        }
    }
}

pub fn present(
    mut commands: Commands,
    view: (Res<Match>, Res<super::ResultsScreen>),
    controls: Res<Controls>,
    data: Res<UiData>,
    mut panel: Single<&mut Visibility, With<Panel>>,
    mut pieces: Query<(Entity, &Piece, &Interaction, Option<&mut ImageNode>)>,
    mut labels: Query<(&ReplayLabel, &ComputedNode, &mut TextColor, &mut TextShadow)>,
) {
    let (battle, screen) = view;
    let battle = battle.into_inner();
    let screen = screen.into_inner();
    let controls = controls.into_inner();
    let data = data.into_inner();
    panel.set_if_neq(
        if battle.in_game()
            && battle.commands.journal.replaying()
            && !screen.scores()
            && controls.bar_visible
        {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        },
    );
    // ReplayControlSystem consumes GBM_SELECTED without changing playback. Keep
    // the authored enabled buttons and their native hover/pressed artwork.
    for (entity, piece, interaction, image) in &mut pieces {
        let index = match interaction {
            Interaction::None => 0,
            Interaction::Hovered => 1,
            Interaction::Pressed => 2,
        };
        // GameWindowManagerScript::parseDrawData keeps findImageByName's null
        // result. Stock ReplayControl declares unmapped PushButton* names.
        let next = data.replay_controls.windows[piece.0].images[index]
            .as_deref()
            .and_then(|name| data.optional_image(name));
        match (image, next) {
            (Some(mut image), Some(next)) => *image = next,
            (None, Some(next)) => {
                commands.entity(entity).insert(next);
            }
            (Some(_), None) => {
                commands.entity(entity).remove::<ImageNode>();
            }
            (None, None) => {}
        }
    }
    for (label, node, mut color, mut shadow) in &mut labels {
        let highlighted = pieces.iter().any(|(_, piece, interaction, _)| {
            piece.0 == label.0 && *interaction != Interaction::None
        });
        let colors = data.replay_controls.windows[label.0].colors[usize::from(highlighted)];
        color.set_if_neq(TextColor(colors[0]));
        shadow.color = colors[1];
        shadow.offset = Vec2::splat(node.inverse_scale_factor());
    }
}

// GameLogic::setGamePausedInFrame(getFrame()+1, TRUE) admits exactly one
// complete logic frame, including recorder injection and fixed presentation.
pub fn fixed_first(mut controls: ResMut<Controls>, battle: Option<Res<Match>>) {
    if let Some(battle) = battle.map(Res::into_inner) {
        controls.synchronize(battle);
    }
}

pub fn fixed_admitted(controls: Option<Res<Controls>>, battle: Option<Res<Match>>) -> bool {
    let Some(controls) = controls.map(Res::into_inner) else {
        return true;
    };
    let Some(battle) = battle.map(Res::into_inner) else {
        return true;
    };
    !battle.in_game()
        || (!battle.paused
            && (!controls.logic_paused
                || controls
                    .step_frame
                    .is_some_and(|frame| battle.simulation.tick < frame)))
}

pub fn fixed_last(mut controls: ResMut<Controls>, battle: Option<Res<Match>>) {
    if let Some(battle) = battle.map(Res::into_inner)
        && controls
            .step_frame
            .is_some_and(|frame| battle.simulation.tick >= frame)
    {
        controls.logic_paused = true;
        controls.step_frame = None;
    }
}

pub fn drag(
    mut events: MessageReader<WindowEvent>,
    mut controls: ResMut<Controls>,
    context: (Res<Match>, ResMut<crate::source_audio::SourceAudio>),
    data: Res<UiData>,
    window: Single<(Entity, &Window), With<PrimaryWindow>>,
    mut cursor: Local<Option<Vec2>>,
    mut pieces: Query<(&Piece, &mut WindowRect, &mut Node)>,
) {
    let (entity, window) = window.into_inner();
    let data = data.into_inner();
    let (battle, mut audio) = context;
    let battle = battle.into_inner();
    if !battle.commands.journal.replaying()
        || battle.paused
        || !controls.bar_visible
        || !window.focused
    {
        controls.drag = None;
        events.clear();
        return;
    }
    let render = window.physical_size().as_vec2();
    if render.min_element() <= 0. {
        events.clear();
        return;
    }
    let ratio = render / Vec2::new(super::UI_DESIGN_WIDTH, super::UI_DESIGN_HEIGHT);
    for event in events.read() {
        match event {
            WindowEvent::CursorMoved(event) if event.window == entity => {
                let point = (event.position * window.scale_factor())
                    .as_ivec2()
                    .as_vec2();
                *cursor = Some(point);
                if let Some(anchor) = controls.drag {
                    let source = data.replay_controls.windows[0].window.area;
                    let base = super::window_geometry::render_rect(source, render);
                    let point =
                        (point - anchor).clamp(Vec2::ZERO, (render - base.size()).max(Vec2::ZERO));
                    controls.offset = (point - base.min) / ratio;
                }
            }
            WindowEvent::MouseButtonInput(event)
                if event.window == entity && event.button == MouseButton::Left =>
            {
                if event.state.is_pressed() {
                    let Some(point) = *cursor else { continue };
                    let area = super::window_geometry::render_rect(
                        translated(data.replay_controls.windows[0].window.area, controls.offset),
                        render,
                    );
                    let child = data
                        .replay_controls
                        .windows
                        .iter()
                        .filter(|item| item.button)
                        .any(|item| {
                            super::window_geometry::render_rect(
                                translated(item.window.area, controls.offset),
                                render,
                            )
                            .contains(point)
                        });
                    if child {
                        audio.ui("GUIClick");
                    }
                    controls.drag = (area.contains(point) && !child).then_some(point - area.min);
                } else {
                    controls.drag = None;
                }
            }
            WindowEvent::WindowFocused(event) if event.window == entity && !event.focused => {
                controls.drag = None;
            }
            _ => {}
        }
    }
    for (piece, mut area, mut node) in &mut pieces {
        area.0 = translated(
            data.replay_controls.windows[piece.0].window.area,
            controls.offset,
        );
        let position = at(area.0);
        node.left = position.left;
        node.top = position.top;
        node.border = if data.replay_controls.windows[piece.0].border {
            UiRect::all(px(1. / window.scale_factor()))
        } else {
            UiRect::ZERO
        };
    }
}

fn translated(area: Rect, offset: Vec2) -> Rect {
    Rect::from_corners(area.min + offset, area.max + offset)
}

pub fn end_playback(mut battle: ResMut<Match>, mut screen: ResMut<super::ResultsScreen>) {
    if battle.in_game()
        && matches!(
            battle.commands.journal,
            crate::input::commands::replay::Journal::Finished
        )
        && battle.commands.replay_error.is_none()
        && !screen.scores()
    {
        screen.enter(&mut battle, 120);
    }
}
