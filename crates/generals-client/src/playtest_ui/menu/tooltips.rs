//! Native Mouse tooltip delay, word wrapping, placement and fill/highlight sweep.
use super::{Action, Dropdown, Menu, Page, UiData};
use bevy::{
    ecs::system::SystemParam,
    prelude::*,
    text::{FontHinting, LineHeight, TextLayoutInfo},
    ui::FocusPolicy,
    window::PrimaryWindow,
};
use std::time::Duration;
mod target;

#[derive(Component)]
pub struct Honor(pub usize);
#[derive(Component)]
pub struct Panel;
#[derive(Component)]
pub struct Clip(bool);
#[derive(Component)]
pub struct TipText(bool);
#[derive(Resource, Default)]
pub struct State {
    cursor: Option<IVec2>,
    still: Duration,
    shown: Option<Duration>,
}

pub(super) fn setup(commands: &mut Commands, data: &UiData) {
    commands.init_resource::<State>();
    let panel = commands
        .spawn((
            Panel,
            Node {
                position_type: PositionType::Absolute,
                ..default()
            },
            FocusPolicy::Pass,
            Visibility::Hidden,
            BackgroundColor(data.tooltips.background),
            BorderColor::all(data.tooltips.border),
            ZIndex(100),
        ))
        .id();
    for highlight in [false, true] {
        let clip = commands
            .spawn((
                Clip(highlight),
                Node {
                    position_type: PositionType::Absolute,
                    overflow: Overflow::clip(),
                    ..default()
                },
                FocusPolicy::Pass,
            ))
            .id();
        let label = commands
            .spawn((
                TipText(highlight),
                Text::new(""),
                TextFont {
                    font: data.tooltips.handle.clone().into(),
                    font_features: crate::render::fonts::native_features(),
                    ..default()
                },
                LineHeight::default(),
                FontHinting::Enabled,
                crate::render::fonts::NativeFont,
                TextColor(if highlight {
                    data.tooltips.highlight
                } else {
                    data.tooltips.text
                }),
                TextShadow {
                    offset: Vec2::ONE,
                    color: data.tooltips.shadow,
                },
                Node {
                    position_type: PositionType::Absolute,
                    ..default()
                },
                FocusPolicy::Pass,
            ))
            .id();
        commands.entity(clip).add_child(label);
        commands.entity(panel).add_child(clip);
    }
}

#[derive(SystemParam)]
pub struct Context<'w, 's> {
    data: Res<'w, UiData>,
    menu: Res<'w, Menu>,
    battle: Option<Res<'w, crate::playtest::Match>>,
    maps: Option<Res<'w, crate::content::map_selection::MapSelection>>,
    time: Res<'w, Time<Real>>,
    window: Single<'w, 's, &'static Window, With<PrimaryWindow>>,
    actions: Query<
        'w,
        's,
        (
            &'static Action,
            &'static Interaction,
            &'static ComputedNode,
            &'static UiGlobalTransform,
            &'static InheritedVisibility,
        ),
    >,
    bounds: Query<
        'w,
        's,
        (
            &'static crate::playtest_ui::window_geometry::WindowRect,
            &'static InheritedVisibility,
        ),
    >,
    honors: Query<
        'w,
        's,
        (
            &'static Honor,
            &'static ComputedNode,
            &'static UiGlobalTransform,
            &'static InheritedVisibility,
        ),
    >,
}

type TextView<'w, 's> = Query<
    'w,
    's,
    (
        &'static TipText,
        &'static mut Text,
        &'static mut TextFont,
        &'static mut LineHeight,
        &'static mut Node,
        &'static TextLayoutInfo,
    ),
>;
type Clips<'w, 's> =
    Query<'w, 's, (&'static Clip, &'static mut Node), (Without<TipText>, Without<Panel>)>;
type Panels<'w, 's> = Single<
    'w,
    's,
    (&'static mut Node, &'static mut Visibility),
    (With<Panel>, Without<TipText>, Without<Clip>),
>;

struct TooltipFrame<'a> {
    data: &'a UiData,
    window: &'a Window,
    now: Duration,
    cursor: Option<IVec2>,
    eligible: bool,
    target: Option<target::Target>,
}
impl<'w> Context<'w, '_> {
    fn sample(self) -> TooltipFrame<'w> {
        let cursor = self
            .window
            .physical_cursor_position()
            .map(|point| point.floor().as_ivec2());
        let eligible = self.window.focused
            && self
                .battle
                .as_ref()
                .is_none_or(|battle| !battle.in_game() || self.menu.options_open)
            && self.menu.confirmation.is_none();
        let target = if eligible {
            cursor.and_then(|cursor| target::find(&self, cursor.as_vec2()))
        } else {
            None
        };
        TooltipFrame {
            data: self.data.into_inner(),
            window: self.window.into_inner(),
            now: self.time.into_inner().elapsed(),
            cursor,
            eligible,
            target,
        }
    }
}

pub fn update(
    context: Context,
    mut state: ResMut<State>,
    mut labels: TextView,
    mut clips: Clips,
    panel: Panels,
) {
    let TooltipFrame {
        data,
        window,
        now,
        cursor,
        eligible,
        target,
    } = context.sample();
    let (mut panel, mut visible) = panel.into_inner();
    *visible = Visibility::Hidden;
    if state.cursor != cursor {
        state.cursor = cursor;
        state.still = now;
        state.shown = None;
    }
    if !eligible {
        return;
    }
    let Some(cursor) = cursor else {
        return;
    };
    let Some(target) = target else {
        state.shown = None;
        return;
    };
    if now.saturating_sub(state.still) < target.delay.unwrap_or(data.tooltips.delay) {
        state.shown = None;
        return;
    }
    if target.text.is_empty() {
        state.shown = None;
        return;
    }
    let since = *state.shown.get_or_insert(now);
    let scale = 1.0 / window.scale_factor();
    let render = window.physical_size().as_vec2();
    if render.cmple(Vec2::ZERO).any() {
        return;
    }
    let mut wrap = (render.x * data.tooltips.width * target.width).trunc();
    if wrap < 10.0 {
        wrap = 120.0;
    } else if wrap > render.x {
        wrap = render.x;
    }
    let pixels = data
        .window_fonts
        .policy
        .pixels(data.tooltips.points, true, render, scale);
    let mut measured = Vec2::ZERO;
    for (part, mut text, mut font, mut height, mut node, layout) in &mut labels {
        if text.0 != target.text {
            text.0.clone_from(&target.text);
        }
        font.reborrow()
            .map_unchanged(|font| &mut font.font_size)
            .set_if_neq(FontSize::Px(pixels));
        height.set_if_neq(LineHeight::Px(
            data.tooltips.metrics.cell_height(pixels / scale) * scale,
        ));
        node.width = px(wrap * scale);
        if !part.0 {
            measured = layout.size / scale;
        }
    }
    let elapsed = now.saturating_sub(since).as_secs_f32();
    let fill = data.tooltips.fill.as_secs_f32();
    let filled = if fill > 0.0 {
        (measured.x * elapsed / fill).trunc()
    } else {
        measured.x + 15.0
    };
    layout(
        &Placement {
            cursor: cursor.as_vec2(),
            render,
            measured,
            scale,
            filled,
        },
        &mut panel,
        &mut clips,
        &mut labels,
    );
    *visible = Visibility::Visible;
}

struct Placement {
    cursor: Vec2,
    render: Vec2,
    measured: Vec2,
    scale: f32,
    filled: f32,
}

fn layout(placement: &Placement, panel: &mut Node, clips: &mut Clips, labels: &mut TextView) {
    let Placement {
        cursor,
        render,
        measured,
        scale,
        filled,
    } = *placement;
    let mut point = cursor + Vec2::new(20.0, 0.0);
    if point.x + measured.x + 4.0 > render.x - 1.0 {
        point.x -= 20.0 + measured.x;
    }
    if point.y + measured.y + 4.0 > render.y - 1.0 {
        point.y -= measured.y;
    }
    panel.left = px(point.x * scale);
    panel.top = px(point.y * scale);
    panel.width = px((measured.x + 2.0) * scale);
    panel.height = px((measured.y + 2.0) * scale);
    panel.border = UiRect::all(px(scale));
    for (part, mut node) in clips {
        let start = if part.0 {
            (filled - 15.0).max(0.0)
        } else {
            0.0
        };
        node.left = px((1.0 + start) * scale);
        node.top = px(0.0);
        node.width = px((filled.min(measured.x) - start).max(0.0) * scale);
        node.height = px(measured.y * scale);
    }
    for (part, _, _, _, mut node, _) in labels {
        node.left = px(if part.0 {
            -(filled - 15.0).max(0.0) * scale
        } else {
            0.0
        });
    }
}
