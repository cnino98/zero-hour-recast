//! The regular and logo message boxes each draw three WND user windows.
use super::{Action, UiData, at};
use crate::playtest_ui::window_geometry::{WindowBorder, WindowRect};
use bevy::{prelude::*, ui::FocusPolicy};

pub(in crate::playtest_ui) fn frame(
    commands: &mut Commands,
    data: &UiData,
    file: &str,
    z: i32,
) -> Vec<Entity> {
    let mut layers = Vec::new();
    for item in &data.library.0[file.trim_end_matches(".wnd")] {
        // The unnamed root and header frame have the same WND name. Preserve
        // file order and their individual rectangles, colors and outline.
        let mut entity = commands.spawn((
            WindowRect(item.window.area),
            WindowBorder,
            at(item.window.area),
            BackgroundColor(item.window.background),
            BorderColor::all(item.window.border),
            FocusPolicy::Pass,
            ZIndex(z + i32::from(!layers.is_empty())),
        ));
        if layers.is_empty() {
            entity.insert((Button, Action::Modal, FocusPolicy::Block));
        }
        layers.push(entity.id());
    }
    layers
}
