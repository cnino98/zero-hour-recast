//! `InGameUI::postWindowDraw`, after ordinary windows and beneath the cursor.
pub(super) mod observer;
use super::{
    PresentedFrames, Style,
    pacing::Limit,
    style::{ANCHOR, DisplayString, GAP},
};
use crate::{control_bar::UiData, playtest::Match, settings::options_preferences::Preferences};
use bevy::{prelude::*, text::LineHeight, ui::FocusPolicy, window::PrimaryWindow};
use chrono::{Local as WallClock, Timelike};
use generals_sim::skirmish::LOGIC_FRAMES_PER_SECOND;
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

const OVERLAY_ORDER: i32 = i32::MAX - 2;
#[derive(Component)]
pub(super) struct Root;
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) enum Group {
    Fps,
    System,
    Game,
    Players,
}

impl Group {
    const fn style(self, style: &Style) -> &DisplayString {
        match self {
            Self::Fps => &style.fps,
            Self::System => &style.system,
            Self::Game => &style.game,
            Self::Players => &style.players,
        }
    }
    fn points(self, prefs: Option<&Preferences>) -> f32 {
        let key = match self {
            Self::Fps => "RenderFpsFontSize",
            Self::System => "SystemTimeFontSize",
            Self::Game => "GameTimeFontSize",
            Self::Players => "PlayerInfoListFontSize",
        };
        prefs.map_or(8.0, |p| p.hud_points(key))
    }
}
#[derive(Component, Clone, Copy)]
enum Part {
    Fps,
    Limit,
    System,
    Game,
    Frame,
}
#[derive(Component)]
pub(super) struct Face {
    font: Handle<Font>,
    metrics: std::sync::Arc<crate::render::fonts::Metrics>,
}
impl Face {
    fn height(&self, physical_px: f32) -> f32 {
        self.metrics.cell_height(physical_px)
    }
}
#[derive(Component)]
struct TextGroup(Group);

pub(super) fn setup(
    mut commands: Commands,
    data: Res<UiData>,
    mut fonts: ResMut<Assets<Font>>,
) -> Result<(), bevy::ecs::error::BevyError> {
    let data = data.into_inner();
    let root = commands
        .spawn((
            Root,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..default()
            },
            GlobalZIndex(OVERLAY_ORDER),
            FocusPolicy::Pass,
        ))
        .id();
    let inline = commands
        .spawn((
            Inline,
            Node {
                position_type: PositionType::Absolute,
                ..default()
            },
            ChildOf(root),
            FocusPolicy::Pass,
        ))
        .id();
    let mut faces = BTreeMap::new();
    for group in [Group::Fps, Group::System, Group::Game, Group::Players] {
        let style = group.style(&data.hud);
        let key = (&style.family, style.bold);
        if let std::collections::btree_map::Entry::Vacant(entry) = faces.entry(key) {
            let font = crate::render::fonts::load(&style.family, style.bold)?;
            let metrics = std::sync::Arc::new(crate::render::fonts::Metrics::read(&font)?);
            entry.insert((fonts.add(font), metrics));
        }
        let (handle, metrics) = &faces[&key];
        let anchored = matches!(group, Group::Fps | Group::System) && style.position == ANCHOR;
        let parent = commands
            .spawn((
                group,
                Face {
                    font: handle.clone(),
                    metrics: metrics.clone(),
                },
                Node {
                    position_type: if anchored {
                        PositionType::Relative
                    } else {
                        PositionType::Absolute
                    },
                    ..default()
                },
                ChildOf(if anchored { inline } else { root }),
                FocusPolicy::Pass,
            ))
            .id();
        let parts: &[(Part, Color)] = match group {
            Group::Fps => &[
                (Part::Fps, style.color),
                (Part::Limit, data.hud.limit_color),
            ],
            Group::System => &[(Part::System, style.color)],
            Group::Game => &[
                (Part::Game, style.color),
                (Part::Frame, Color::srgb_u8(180, 180, 180)),
            ],
            Group::Players => &[],
        };
        for &(part, color) in parts {
            commands.spawn((
                part,
                text(group, handle, color, style.shadow),
                ChildOf(parent),
            ));
        }
    }
    Ok(())
}
fn text(group: Group, handle: &Handle<Font>, color: Color, shadow: Color) -> impl Bundle {
    (
        TextGroup(group),
        Text::new(""),
        crate::render::fonts::NativeFont,
        TextFont {
            font: handle.clone().into(),
            font_features: crate::render::fonts::native_features(),
            ..default()
        },
        LineHeight::default(),
        TextColor(color),
        TextShadow {
            offset: Vec2::ONE,
            color: shadow,
        },
        TextLayout::no_wrap(),
        FocusPolicy::Pass,
    )
}
#[derive(Component)]
struct Inline;
#[derive(Default)]
pub(super) struct Reading {
    last: Option<Instant>,
    rate: String,
}
impl Reading {
    fn refresh(&mut self, interval: Duration, frames: &PresentedFrames) {
        let now = Instant::now();
        if self
            .last
            .is_none_or(|at| now.duration_since(at) >= interval)
        {
            self.rate = format!("{:.0}", (frames.average() + 0.5).floor());
            self.last = Some(now);
        }
    }
}

type Labels<'w, 's> = Query<
    'w,
    's,
    (
        &'static TextGroup,
        Option<&'static Part>,
        &'static mut Text,
        &'static mut TextFont,
        &'static mut LineHeight,
        &'static mut TextShadow,
    ),
>;
type Groups<'w, 's> =
    Query<'w, 's, (&'static Group, &'static Face, &'static mut Node), Without<Inline>>;
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Layout<'w, 's> {
    results: Option<Res<'w, crate::playtest_ui::results::ResultsScreen>>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    labels: Labels<'w, 's>,
    groups: Groups<'w, 's>,
    inline: Query<'w, 's, &'static mut Node, With<Inline>>,
}

pub(super) fn update(
    data: Res<UiData>,
    prefs: Option<Res<Preferences>>,
    battle: Option<Res<Match>>,
    frames: Res<PresentedFrames>,
    limit: Res<Limit>,
    mut reading: Local<Reading>,
    mut layout: Layout,
) {
    let Ok(window) = layout.windows.single() else {
        return;
    };
    let data = data.into_inner();
    let prefs = prefs.map(Res::into_inner);
    let frames = frames.into_inner();
    let limit = limit.into_inner();
    let scale = 1.0 / window.scale_factor();
    let render = window.physical_size().as_vec2();
    let policy = &data.window_fonts.policy;
    let pixels = |group: Group| policy.pixels(group.points(prefs), true, render, 1.0);
    // clearGameData enters GAME_NONE when it opens ScoreScreen. The port
    // retains the match to populate scores and allow replay restart.
    let scores = layout
        .results
        .as_deref()
        .is_some_and(crate::playtest_ui::results::ResultsScreen::scores);
    let playing = battle
        .map(Res::into_inner)
        .filter(|b| b.in_game() && !scores);
    layout.position_inline(scale);
    let mut heights = [0.0; 4];
    for (&group, face, mut node) in &mut layout.groups {
        let height = face.height(pixels(group));
        heights[group as usize] = height * scale;
        let pos = group.style(&data.hud).position;
        let visible = pixels(group) > 0.0
            && match group {
                Group::Game => playing.is_some(),
                Group::Players => playing.is_some_and(|b| !b.local_player_active()),
                _ => true,
            };
        let mut next = Node {
            display: if !visible {
                Display::None
            } else if group == Group::Players {
                Display::Grid
            } else {
                Display::Flex
            },
            ..default()
        };
        if group == Group::Players {
            next.left = px((pos.x * render.x).trunc() * scale);
            let rows = playing.map_or(0, |battle| {
                battle
                    .simulation
                    .slots
                    .iter()
                    .filter(|slot| slot.occupied)
                    .count()
            });
            next.top = px(observer::top((pos.y * render.y).trunc(), rows, height) * scale);
            next.position_type = PositionType::Absolute;
        } else if group == Group::Game {
            next.right = px(pos.x.trunc() * scale);
            next.top = px(pos.y.trunc() * scale);
            next.position_type = PositionType::Absolute;
        } else if pos != ANCHOR {
            next.left = px(pos.x.trunc() * scale);
            next.top = px(pos.y.trunc() * scale);
            next.position_type = PositionType::Absolute;
        }
        node.set_if_neq(next);
    }
    reading.refresh(data.hud.refresh, frames);
    let wall = WallClock::now();
    let tick = playing.map_or(0, |b| b.simulation.tick);
    let hz = u64::from(LOGIC_FRAMES_PER_SECOND);
    let seconds = tick / hz;
    for (group, part, mut text, mut font, mut line, mut shadow) in &mut layout.labels {
        font.reborrow()
            .map_unchanged(|f| &mut f.font_size)
            .set_if_neq(FontSize::Px(pixels(group.0) * scale));
        line.set_if_neq(LineHeight::Px(heights[group.0 as usize]));
        shadow
            .reborrow()
            .map_unchanged(|s| &mut s.offset)
            .set_if_neq(Vec2::splat(scale));
        if let Some(part) = part {
            let value = match part {
                Part::Fps => reading.rate.clone(),
                Part::Limit => format!("[{}]", limit.displayed()),
                Part::System => format!(
                    "{:02}:{:02}:{:02}",
                    wall.hour(),
                    wall.minute(),
                    wall.second()
                ),
                Part::Game => format!(
                    "{:02}:{:02}:{:02}",
                    seconds / 3600,
                    seconds / 60 % 60,
                    seconds % 60
                ),
                Part::Frame => format!(".{:02}", tick % hz),
            };
            text.reborrow()
                .map_unchanged(|t| &mut t.0)
                .set_if_neq(value);
        }
    }
}

impl Layout<'_, '_> {
    fn position_inline(&mut self, scale: f32) {
        if let Ok(mut inline) = self.inline.single_mut() {
            inline.set_if_neq(Node {
                position_type: PositionType::Absolute,
                left: px(ANCHOR.x * scale),
                top: px(ANCHOR.y * scale),
                column_gap: px(GAP * scale),
                ..default()
            });
        }
    }
}

// InGameUI draws its clocks and scrolling messages in independent physical-pixel
// coordinates. Move the message column below any clock it would paint over.
pub(super) fn place_notifications(
    columns: Query<(&crate::hud::notifications::MessageColumn, &ComputedNode)>,
    groups: Query<
        (&Group, &ComputedNode, &UiGlobalTransform),
        Without<crate::hud::notifications::Row>,
    >,
    mut rows: Query<&mut UiGlobalTransform, With<crate::hud::notifications::Row>>,
) {
    let Ok((origin, column)) = columns.single() else {
        return;
    };
    if column.is_empty() {
        return;
    }
    let mut bounds = Rect::from_corners(origin.0, origin.0 + column.size());
    let mut clocks = [Rect::EMPTY; 3];
    for (&group, node, transform) in &groups {
        if group != Group::Players && !node.is_empty() {
            // The clock also draws a one-physical-pixel shadow to the lower right.
            let mut clock = Rect::from_center_size(transform.translation, node.size());
            clock.max += Vec2::ONE;
            clocks[group as usize] = clock;
        }
    }
    clocks.sort_unstable_by(|left, right| left.min.y.total_cmp(&right.min.y));
    for clock in clocks {
        if !bounds.intersect(clock).is_empty() {
            let shift = clock.max.y - bounds.min.y;
            bounds.min.y += shift;
            bounds.max.y += shift;
        }
    }
    // ui_layout_system has freshly positioned every row relative to (0, 0).
    for mut row in &mut rows {
        let mut affine = **row;
        affine.translation += bounds.min;
        row.set_if_neq(affine.into());
    }
}

#[cfg(all(test, local_validation))]
mod installed {
    use super::*;
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/frame_stats/hud_tests.rs"
    ));
}
