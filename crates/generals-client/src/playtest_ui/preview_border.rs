//! `W3DControlBar::W3DDrawMapPreview` always draws the original skinny frame.
use super::{Layer, UiData, window_geometry::render_rect};
use bevy::{prelude::*, window::PrimaryWindow};

#[derive(Component)]
pub struct Border {
    source: Rect,
    rendered: Option<(UVec2, u32)>,
}

pub fn spawn(commands: &mut Commands, layer: Layer, source: Rect, order: i32) {
    commands.spawn((
        layer,
        bevy::ui::FocusPolicy::Pass,
        Border {
            source,
            rendered: None,
        },
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        ZIndex(order),
    ));
}

pub fn update(
    mut commands: Commands,
    window: Single<&Window, With<PrimaryWindow>>,
    data: Res<UiData>,
    mut borders: Query<(Entity, &mut Border, Option<&Children>)>,
) {
    let window = window.into_inner();
    let data = data.into_inner();
    let rendered = (window.physical_size(), window.scale_factor().to_bits());
    let inverse_scale = window.scale_factor().recip();
    for (entity, mut border, children) in &mut borders {
        if border.rendered == Some(rendered) {
            continue;
        }
        border.rendered = Some(rendered);
        if let Some(children) = children {
            for child in children {
                commands.entity(*child).despawn();
            }
        }
        let bounds = render_rect(border.source, rendered.0.as_vec2());
        for (name, area) in pieces(bounds) {
            let child = commands
                .spawn((
                    data.image(name),
                    bevy::ui::FocusPolicy::Pass,
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(area.min.x * inverse_scale),
                        top: px(area.min.y * inverse_scale),
                        width: px(area.width() * inverse_scale),
                        height: px(area.height() * inverse_scale),
                        ..default()
                    },
                ))
                .id();
            commands.entity(entity).add_child(child);
        }
    }
}

// Source drawSkinnyBorder uses five-pixel pieces, two-pixel half pieces,
// and corner-last overlap. Input is the actual integer render rectangle.
pub(super) fn pieces(bounds: Rect) -> Vec<(&'static str, Rect)> {
    const PIECE_SIZE: i32 = 5;
    const UPPER_OFFSET: i32 = 2;
    const LOWER_OFFSET: i32 = 5;
    const INNER_START: i32 = 3;
    let half_piece = PIECE_SIZE / 2;
    let low = bounds.min.as_ivec2() - IVec2::ONE;
    let high = bounds.max.as_ivec2() + IVec2::ONE;
    let mut output = Vec::new();
    let draw = |output: &mut Vec<_>, name, start: IVec2, end: IVec2| {
        output.push((name, Rect::from_corners(start.as_vec2(), end.as_vec2())));
    };
    for horizontal in [true, false] {
        let (begin, end, first, second, names) = if horizontal {
            (
                low.x,
                high.x,
                low.y - UPPER_OFFSET,
                high.y - LOWER_OFFSET,
                ["FrameT", "FrameB"],
            )
        } else {
            (
                low.y,
                high.y,
                low.x - UPPER_OFFSET,
                high.x - LOWER_OFFSET,
                ["FrameL", "FrameR"],
            )
        };
        let piece = |output: &mut Vec<_>, position: i32, length: i32| {
            for (cross, name) in [(first, names[0]), (second, names[1])] {
                let (start, extent) = if horizontal {
                    (IVec2::new(position, cross), IVec2::new(length, PIECE_SIZE))
                } else {
                    (IVec2::new(cross, position), IVec2::new(PIECE_SIZE, length))
                };
                draw(output, name, start, start + extent);
            }
        };
        let mut position = begin + INNER_START;
        while position <= end - (LOWER_OFFSET + PIECE_SIZE) {
            piece(&mut output, position, PIECE_SIZE);
            position += PIECE_SIZE;
        }
        if end - LOWER_OFFSET - position >= half_piece {
            piece(&mut output, position, half_piece);
            position += half_piece;
        }
        if position < end - LOWER_OFFSET {
            position -= half_piece - ((end - LOWER_OFFSET - position + 1) & !1);
            piece(&mut output, position, half_piece);
        }
    }
    for (name, start) in [
        ("FrameCornerUL", low - IVec2::splat(UPPER_OFFSET)),
        (
            "FrameCornerUR",
            IVec2::new(high.x - LOWER_OFFSET, low.y - UPPER_OFFSET),
        ),
        (
            "FrameCornerLL",
            IVec2::new(low.x - UPPER_OFFSET, high.y - LOWER_OFFSET),
        ),
        ("FrameCornerLR", high - IVec2::splat(LOWER_OFFSET)),
    ] {
        draw(&mut output, name, start, start + IVec2::splat(PIECE_SIZE));
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_skinny_border_uses_full_half_tiles_and_corner_last_overlap() {
        let parts = pieces(Rect::new(100.0, 200.0, 113.0, 211.0));
        assert_eq!(
            parts,
            vec![
                ("FrameT", Rect::new(102.0, 197.0, 107.0, 202.0)),
                ("FrameB", Rect::new(102.0, 207.0, 107.0, 212.0)),
                ("FrameT", Rect::new(107.0, 197.0, 109.0, 202.0)),
                ("FrameB", Rect::new(107.0, 207.0, 109.0, 212.0)),
                ("FrameL", Rect::new(97.0, 202.0, 102.0, 207.0)),
                ("FrameR", Rect::new(109.0, 202.0, 114.0, 207.0)),
                ("FrameCornerUL", Rect::new(97.0, 197.0, 102.0, 202.0)),
                ("FrameCornerUR", Rect::new(109.0, 197.0, 114.0, 202.0)),
                ("FrameCornerLL", Rect::new(97.0, 207.0, 102.0, 212.0)),
                ("FrameCornerLR", Rect::new(109.0, 207.0, 114.0, 212.0)),
            ]
        );
        let adjusted = pieces(Rect::new(100.0, 200.0, 114.0, 211.0));
        assert_eq!(
            adjusted[4],
            ("FrameT", Rect::new(109.0, 197.0, 111.0, 202.0))
        );
        assert_eq!(
            adjusted[5],
            ("FrameB", Rect::new(109.0, 207.0, 111.0, 212.0))
        );
        assert_eq!(
            adjusted[adjusted.len() - 3],
            ("FrameCornerUR", Rect::new(110.0, 197.0, 115.0, 202.0))
        );
    }

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/preview_border/tests/installed_items.rs"
    ));
}
