//! File list input follows the native vertical slider's physical pixel range.
use super::{Action, Browser, Menu, Page};
use crate::content::map_selection::{list_drag_position, list_thumb, list_track};
use bevy::{
    prelude::*,
    window::{PrimaryWindow, WindowEvent},
};

pub(super) struct Scroll {
    area: Rect,
    // Cumulative native listHeight values include one pixel between rows.
    ends: Vec<f32>,
    maximum: f32,
    position: f32,
    cursor: Option<Vec2>,
    drag: Option<f32>,
    track_down: bool,
}
impl Scroll {
    pub(super) const fn new() -> Self {
        Self {
            area: Rect::EMPTY,
            ends: Vec::new(),
            maximum: 0.,
            position: 0.,
            cursor: None,
            drag: None,
            track_down: false,
        }
    }
    pub(super) fn configure(&mut self, area: Rect, heights: Vec<f32>) {
        self.area = area;
        let mut content = 0.;
        self.ends = heights
            .into_iter()
            .map(|height| {
                content += height;
                content
            })
            .collect();
        self.maximum = (content - area.height() + 3.).max(0.);
        self.position = self.position.min(self.maximum);
    }
    pub(super) fn set_row(&mut self, row: usize) {
        let start = self.top(row);
        self.position = if row == 0 {
            0.
        } else {
            (start + 1.).min(self.maximum)
        };
    }
    pub(super) fn display(&self) -> f32 {
        self.position.min((self.maximum - 2.).max(0.))
    }
    pub(super) fn first(&self) -> usize {
        self.ends
            .partition_point(|&bottom| bottom <= self.display())
    }
    pub(super) fn top(&self, row: usize) -> f32 {
        row.checked_sub(1)
            .and_then(|i| self.ends.get(i))
            .copied()
            .unwrap_or(0.)
    }
    pub(super) fn reveal(&mut self, row: usize) {
        let Some(&bottom) = self.ends.get(row) else {
            return;
        };
        if self.top(row) < self.display() {
            self.set_row(row);
        } else if bottom > self.display() + self.area.height() - 1. {
            self.position = (bottom - self.area.height() + 3.).clamp(0., self.maximum);
        }
    }
    pub(super) fn thumb(&self) -> Rect {
        list_thumb(list_track(self.area), self.position, self.maximum)
    }
    fn position_thumb(&mut self, top: f32) -> bool {
        let next = list_drag_position(list_track(self.area), top, self.maximum);
        let changed = next.to_bits() != self.position.to_bits();
        self.position = next;
        changed
    }
    fn button(&mut self, pressed: bool) -> bool {
        let Some(point) = self.cursor else {
            self.drag = None;
            self.track_down = false;
            return false;
        };
        let thumb = self.thumb();
        let track = list_track(self.area);
        if pressed {
            self.drag = thumb.contains(point).then_some(point.y - thumb.min.y);
            self.track_down = self.drag.is_none() && track.contains(point);
            return false;
        }
        self.drag = None;
        if std::mem::take(&mut self.track_down) && track.contains(point) {
            let center = thumb.center().y;
            let step = (track.height() / 5.).trunc();
            let offset = (point.y - center).clamp(-step, step);
            return self.position_thumb(center + offset - thumb.height() / 2.);
        }
        false
    }
}

pub(super) fn input(
    mut events: MessageReader<WindowEvent>,
    windows: Query<(Entity, &Window), With<PrimaryWindow>>,
    mut menu: ResMut<Menu>,
) {
    let Page::Library(browser) = &mut menu.page else {
        events.clear();
        return;
    };
    if browser.dialog.is_some() || browser.scroll.area == Rect::EMPTY {
        events.clear();
        return;
    }
    let Ok((entity, window)) = windows.single() else {
        return;
    };
    let Browser {
        scroll,
        dirty,
        pending,
        ..
    } = browser.as_mut();
    for event in events.read() {
        match event {
            WindowEvent::CursorMoved(e) if e.window == entity => {
                let point = e.position * window.scale_factor();
                scroll.cursor = Some(point);
                if let Some(offset) = scroll.drag {
                    *dirty |= scroll.position_thumb(point.y - offset);
                }
            }
            WindowEvent::MouseWheel(e)
                if e.window == entity
                    && window.focused
                    && e.y != 0.
                    && scroll
                        .cursor
                        .or_else(|| window.physical_cursor_position())
                        .is_some_and(|pos| scroll.area.contains(pos)) =>
            {
                pending.push_back(Action::Scroll(if e.y > 0. { -1 } else { 1 }));
            }
            WindowEvent::MouseButtonInput(e)
                if e.window == entity && window.focused && e.button == MouseButton::Left =>
            {
                if scroll.cursor.is_none() {
                    scroll.cursor = window.physical_cursor_position();
                }
                *dirty |= scroll.button(e.state.is_pressed());
            }
            WindowEvent::WindowFocused(e) if e.window == entity && !e.focused => {
                scroll.drag = None;
                scroll.track_down = false;
            }
            WindowEvent::CursorLeft(e) if e.window == entity => scroll.cursor = None,
            _ => {}
        }
    }
}
