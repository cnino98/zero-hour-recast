//! WND screen endpoints are scaled and truncated before layout or hit testing.
use super::{UI_DESIGN_HEIGHT, UI_DESIGN_WIDTH};
use bevy::{prelude::*, window::PrimaryWindow};

mod native_size;
pub use native_size::{reconcile_requested_size, request_resolution, request_size};

#[derive(Component, Clone, Copy)]
pub struct WindowRect(pub Rect);

/// One render pixel in the native default window draw callback.
#[derive(Component)]
pub struct WindowBorder;

/// `GameWindowManagerScript::parseScreenRect`, for admitted 800×600 WND files.
pub fn render_rect(authored: Rect, render: Vec2) -> Rect {
    let scale = render / Vec2::new(UI_DESIGN_WIDTH, UI_DESIGN_HEIGHT);
    Rect::from_corners(
        (authored.min * scale).trunc(),
        (authored.max * scale).trunc(),
    )
}

pub fn update(
    window: Single<&Window, With<PrimaryWindow>>,
    mut windows: Query<(&WindowRect, &mut Node, Has<WindowBorder>)>,
) {
    let window = window.into_inner();
    let render = window.physical_size().as_vec2();
    let output_scale = window.scale_factor().recip();
    for (source, mut node, border) in &mut windows {
        let bounds = render_rect(source.0, render);
        let mut next = node.clone();
        next.left = px(bounds.min.x * output_scale);
        next.top = px(bounds.min.y * output_scale);
        next.width = px(bounds.width() * output_scale);
        next.height = px(bounds.height() * output_scale);
        if border {
            next.border = UiRect::all(px(output_scale));
        }
        node.set_if_neq(next);
    }
}

#[cfg(test)]
pub mod tests;

#[cfg(test)]
mod input_tests;
