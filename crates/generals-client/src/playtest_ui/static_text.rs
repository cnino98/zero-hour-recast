//! WND static labels use their own clip, wrapping and integer text placement.
use super::window_geometry::WindowRect;
use crate::control_bar::font_data::WindowFont;
use bevy::{prelude::*, text::TextLayoutInfo, window::PrimaryWindow};

// parseStaticTextData and W3DStaticText::drawStaticTextText, in render pixels.
const LEFT_MARGIN: f32 = 7.0;
const WRAP_MARGIN: f32 = 10.0;

#[derive(Component)]
pub struct StaticTextWindow {
    text: Entity,
}

#[derive(Component)]
pub struct StaticDrawPart {
    fill: bool,
    text: Entity,
}

#[derive(Component)]
pub struct StaticTextEnabled(pub bool);

#[derive(Component)]
pub struct StaticText {
    parent: Entity,
    centered: bool,
}

type NewLabels<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static WindowFont,
        &'static mut Node,
        &'static mut TextLayout,
        Option<&'static ChildOf>,
        Option<&'static ZIndex>,
        Option<&'static GlobalZIndex>,
        Option<&'static WindowRect>,
    ),
    (
        Added<WindowFont>,
        Without<StaticTextWindow>,
        Without<StaticText>,
        Without<StaticDrawPart>,
    ),
>;

type DrawSources<'w, 's> = Query<
    'w,
    's,
    (
        &'static WindowFont,
        Option<&'static StaticTextEnabled>,
        Option<&'static mut TextShadow>,
    ),
>;
type DrawParts<'w, 's> = Query<
    'w,
    's,
    (
        &'static StaticDrawPart,
        &'static mut Node,
        &'static mut BackgroundColor,
        &'static mut BorderColor,
    ),
    Without<StaticTextWindow>,
>;

pub fn prepare(
    mut commands: Commands,
    window: Single<&Window, With<PrimaryWindow>>,
    mut parents: Query<(&StaticTextWindow, &mut Node, &mut Visibility)>,
    visibility: Query<&Visibility, Without<StaticTextWindow>>,
    mut artwork: DrawParts,
    mut sources: DrawSources,
    mut labels: NewLabels,
) {
    let window = window.into_inner();
    let margin = px(WRAP_MARGIN / window.scale_factor());
    for (parent, mut node, mut shown) in &mut parents {
        if let Ok(value) = visibility.get(parent.text) {
            shown.set_if_neq(*value);
        }
        if node.padding.right != margin {
            node.padding.right = margin;
        }
    }
    update_draw_parts(window, &mut artwork, &mut sources);
    for (entity, source, mut node, mut layout, parent, z_index, global_z_index, bounds_source) in
        &mut labels
    {
        let Some(centered) = source.static_centered else {
            continue;
        };
        let mut bounds = std::mem::take(&mut *node);
        bounds.overflow = Overflow::clip();
        bounds.padding.right = margin;
        let wrapper = commands
            .spawn((
                StaticTextWindow { text: entity },
                bounds,
                visibility
                    .get(entity)
                    .copied()
                    .unwrap_or(Visibility::Inherited),
            ))
            .id();
        if let Some(mut draw) = source.static_draw
            && bounds_source.is_some()
        {
            if let Ok((_, Some(enabled), _)) = sources.get_mut(entity) {
                draw.initially_enabled = enabled.0;
            }
            draw_background(
                &mut commands,
                wrapper,
                entity,
                draw,
                window.scale_factor().recip(),
            );
        }
        if let Some(bounds_source) = bounds_source {
            commands.entity(wrapper).insert(*bounds_source);
            commands.entity(entity).remove::<WindowRect>();
        }
        if let Some(z_index) = z_index {
            commands.entity(wrapper).insert(*z_index);
            commands.entity(entity).remove::<ZIndex>();
        }
        if let Some(global_z_index) = global_z_index {
            commands.entity(wrapper).insert(*global_z_index);
            commands.entity(entity).remove::<GlobalZIndex>();
        }
        if let Some(parent) = parent {
            commands.entity(parent.parent()).add_child(wrapper);
        }
        *node = Node {
            width: percent(100),
            align_self: AlignSelf::Start,
            flex_shrink: 0.0,
            ..default()
        };
        layout.justify = if source.static_wrap_centered {
            Justify::Center
        } else {
            Justify::Left
        };
        commands.entity(wrapper).add_child(entity);
        commands.entity(entity).insert(StaticText {
            parent: wrapper,
            centered,
        });
    }
}

fn update_draw_parts(window: &Window, artwork: &mut DrawParts, sources: &mut DrawSources) {
    for (_, enabled, shadow) in &mut *sources {
        if enabled.is_some()
            && let Some(mut shadow) = shadow
        {
            shadow
                .reborrow()
                .map_unchanged(|shadow| &mut shadow.offset)
                .set_if_neq(Vec2::splat(window.scale_factor().recip()));
        }
    }
    for (part, mut node, mut background, mut border) in &mut *artwork {
        let next = draw_bounds(&node, part.fill, window.scale_factor().recip());
        node.set_if_neq(next);
        if let Ok((font, enabled, _)) = sources.get_mut(part.text)
            && let Some(draw) = font.static_draw
        {
            let colors = draw.colors(enabled.map(|state| state.0));
            background.set_if_neq(BackgroundColor(if part.fill {
                colors.background
            } else {
                Color::NONE
            }));
            border.set_if_neq(BorderColor::all(if part.fill {
                Color::NONE
            } else {
                colors.border
            }));
        }
    }
}

fn draw_bounds(node: &Node, fill: bool, pixel: f32) -> Node {
    let mut next = node.clone();
    let inset = if fill { pixel } else { 0.0 };
    next.left = px(inset);
    next.right = px(inset);
    next.top = px(inset);
    next.bottom = px(inset);
    next.border = UiRect::all(px(if fill { 0.0 } else { pixel }));
    next
}

fn draw_background(
    commands: &mut Commands,
    parent: Entity,
    text: Entity,
    draw: crate::control_bar::font_data::StaticDrawStates,
    pixel: f32,
) {
    // W3DStaticText draws a one-render-pixel outline, then an inset fill.
    let current = draw.colors(None);
    for (fill, color, alternate) in [
        (
            false,
            current.border,
            if draw.initially_enabled {
                draw.disabled.border
            } else {
                draw.enabled.border
            },
        ),
        (
            true,
            current.background,
            if draw.initially_enabled {
                draw.disabled.background
            } else {
                draw.enabled.background
            },
        ),
    ] {
        if color.alpha() == 0.0 && alternate.alpha() == 0.0 {
            continue;
        }
        let node = draw_bounds(
            &Node {
                position_type: PositionType::Absolute,
                ..default()
            },
            fill,
            pixel,
        );
        commands.spawn((
            StaticDrawPart { fill, text },
            node,
            BackgroundColor(if fill { color } else { Color::NONE }),
            BorderColor::all(if fill { Color::NONE } else { color }),
            bevy::ui::FocusPolicy::Pass,
            ChildOf(parent),
            ZIndex(-1),
        ));
    }
}

type LabelGeometry<'w, 's> = Query<
    'w,
    's,
    (
        &'static StaticText,
        &'static ComputedNode,
        &'static TextLayoutInfo,
        &'static mut UiGlobalTransform,
    ),
    Without<StaticTextWindow>,
>;

pub fn align(
    parents: Query<(&ComputedNode, &UiGlobalTransform), With<StaticTextWindow>>,
    mut labels: LabelGeometry,
) {
    for (label, node, text, mut transform) in &mut labels {
        let Ok((parent, parent_transform)) = parents.get(label.parent) else {
            continue;
        };
        let bounds = Rect::from_center_size(parent_transform.translation, parent.size());
        let text_size = text.size / node.inverse_scale_factor();
        let origin = origin(bounds, text_size, label.centered);
        let mut affine = **parent_transform;
        affine.translation = origin + node.size() * 0.5;
        transform.set_if_neq(affine.into());
    }
}

fn origin(bounds: Rect, text: Vec2, centered: bool) -> Vec2 {
    Vec2::new(
        bounds.min.x
            + if centered {
                (bounds.width() / 2.0).floor() - (text.x / 2.0).floor()
            } else {
                LEFT_MARGIN
            },
        bounds.min.y + (bounds.height() / 2.0).floor() - (text.y / 2.0).floor(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_static_text_uses_integer_centers_or_seven_render_pixel_margin() {
        for (bounds, glyphs, left, centered) in [
            (
                Rect::new(882.0, 331.0, 1251.0, 421.0),
                Vec2::new(107.0, 39.0),
                Vec2::new(889.0, 357.0),
                Vec2::new(1013.0, 357.0),
            ),
            (
                Rect::new(10.0, 20.0, 110.0, 61.0),
                Vec2::new(21.0, 10.0),
                Vec2::new(17.0, 35.0),
                Vec2::new(50.0, 35.0),
            ),
            (
                Rect::new(-4.0, 3.0, 9.0, 18.0),
                Vec2::new(20.0, 19.0),
                Vec2::new(3.0, 1.0),
                Vec2::new(-8.0, 1.0),
            ),
        ] {
            assert_eq!(origin(bounds, glyphs, false), left);
            assert_eq!(origin(bounds, glyphs, true), centered);
        }
    }
}
