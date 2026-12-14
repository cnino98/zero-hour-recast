//! `GadgetListBox` native physical cells and fixed-pixel scrollbar geometry.
use super::{MapSelection, UiData};
use bevy::prelude::*;

#[derive(Clone, Copy)]
pub(super) struct Geometry {
    pub list: Rect,
    pub row_height: f32,
    pub rows: usize,
    pub dpi: f32,
}

impl MapSelection {
    pub(super) fn configure_view(&mut self, data: &UiData, window: &Window) {
        let render = window.physical_size().as_vec2();
        let list = crate::playtest_ui::window_geometry::render_rect(
            data.windows["SkirmishMapSelectMenu.wnd:ListboxMap"],
            render,
        );
        let font = data
            .window_fonts
            .window("SkirmishMapSelectMenu.wnd:ListboxMap");
        let cell = data.window_fonts.line_height(&font, render, 1.0);
        let column = ((list.width() - 21.0).max(0.0) * 0.05).trunc();
        let image = data.image_size("Star-Gold").x.min(column);
        let row_height = cell.max(image + 1.0) + 1.0;
        let rows = num_traits::ToPrimitive::to_usize(
            &((list.height() - 1.0).max(0.0) / row_height).floor(),
        )
        .unwrap_or(0)
        .max(1);
        let first = self.geometry.is_none();
        let changed = self.geometry.is_none_or(|previous| {
            previous.list != list
                || previous.row_height.to_bits() != row_height.to_bits()
                || previous.dpi.to_bits() != window.scale_factor().to_bits()
        });
        self.geometry = Some(Geometry {
            list,
            row_height,
            rows,
            dpi: window.scale_factor(),
        });
        if first {
            self.display_pos = self.row_position(self.top);
        }
        if changed {
            self.slider_display = None;
        }
        self.top = num_traits::ToPrimitive::to_usize(&(self.display_pos / row_height).floor())
            .expect("bounded native list position");
    }

    pub(super) fn visible_rows(&self) -> usize {
        self.geometry
            .map_or(super::ui::ROWS, |geometry| geometry.rows)
    }

    pub(super) fn row_height(&self) -> f32 {
        self.geometry
            .map_or(super::ui::ROW_HEIGHT, |geometry| geometry.row_height)
    }

    pub(super) fn row_position(&self, top: usize) -> f32 {
        if top == 0 {
            0.0
        } else {
            let offset = f32::from(u16::try_from(top).expect("native map list capacity"))
                * self.row_height();
            offset + 1.0
        }
    }

    pub(super) fn thumb_display(&self) -> f32 {
        self.slider_display.unwrap_or(self.display_pos)
    }

    pub(super) fn maximum(&self) -> f32 {
        let fallback_rows = super::ui::ROW_HEIGHT * 9.0;
        let height = self
            .geometry
            .map_or(fallback_rows + 3.0, |geometry| geometry.list.height());
        let total = f32::from(u16::try_from(self.count()).expect("native map list capacity"))
            * self.row_height();
        let outlined = height - 2.0;
        let maximum = total - outlined;
        (maximum + 1.0).max(0.0)
    }
}

pub(super) fn node(area: Rect, dpi: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(area.min.x / dpi),
        top: px(area.min.y / dpi),
        width: px(area.width() / dpi),
        height: px(area.height() / dpi),
        ..default()
    }
}
