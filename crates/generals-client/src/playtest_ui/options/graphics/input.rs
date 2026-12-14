//! Native list focus/slider input plus the requested mouse-open arrow navigation.
use super::{Action, Combo, Edit, Slider, SliderPress, UiData, controls, label};
use crate::playtest_ui::options::slider;
use crate::playtest_ui::window_geometry::render_rect;
use bevy::input::{
    ButtonState,
    keyboard::{Key, KeyboardInput},
    mouse::MouseButtonInput,
};
use bevy::prelude::{KeyCode, MouseButton, Rect, Vec2, Window};

impl Edit {
    pub(in crate::playtest_ui::options) const fn cancel_drag(&mut self) {
        self.slider_press = None;
        self.list.drag = None;
    }

    pub(in crate::playtest_ui::options) fn mouse(
        &mut self,
        event: &MouseButtonInput,
        point: Option<Vec2>,
        data: &UiData,
        window: &Window,
    ) -> bool {
        if let Some(combo) = self.list.open {
            self.list_mouse(event, point, data, window, combo);
            return true;
        }
        if !self.advanced {
            return false;
        }
        if event.button != MouseButton::Left {
            return true;
        }
        if event.state == ButtonState::Pressed {
            self.focused = None;
            self.slider_press = None;
            let Some(point) = point else { return true };
            for kind in Slider::ALL {
                let (area, cells) = kind.layout(data, window, self);
                let Some(thumb) = cells.aligned_thumb(kind.value(self), kind.bounds(data)) else {
                    continue;
                };
                if !area.contains(point) && !thumb.contains(point) {
                    continue;
                }
                self.focused = Some(kind);
                self.slider_press = Some(match kind {
                    Slider::Texture => SliderPress::Texture,
                    Slider::Particles if thumb.contains(point) => {
                        SliderPress::ParticleThumb(point.x - thumb.min.x)
                    }
                    Slider::Particles => SliderPress::ParticleTrack,
                });
                if matches!(kind, Slider::Texture) {
                    self.move_slider(point.x, data, window, false);
                }
                break;
            }
        } else {
            if let Some(point) = point {
                self.move_slider(point.x, data, window, true);
            }
            self.slider_press = None;
        }
        true
    }

    fn move_slider(&mut self, x: f32, data: &UiData, window: &Window, released: bool) {
        let (Some(press), Some(kind)) = (&self.slider_press, self.focused) else {
            return;
        };
        let (_, cells) = kind.layout(data, window, self);
        let bounds = kind.bounds(data);
        let value = match press {
            SliderPress::Texture => cells.nearest_stop(x, bounds),
            SliderPress::ParticleThumb(offset) if !released => cells
                .rail()
                .and_then(|rail| slider::drag(rail, x - offset, x, bounds)),
            SliderPress::ParticleTrack if released => cells
                .rail()
                .and_then(|rail| slider::page(rail, self.particles, x, bounds)),
            SliderPress::ParticleTrack | SliderPress::ParticleThumb(_) => None,
        };
        if let Some(value) = value {
            kind.set(self, value);
        }
    }

    fn list_mouse(
        &mut self,
        event: &MouseButtonInput,
        point: Option<Vec2>,
        data: &UiData,
        window: &Window,
        combo: Combo,
    ) {
        let (area, _) = controls::popup(data, window, self, combo);
        if event.button == MouseButton::Left
            && event.state == ButtonState::Pressed
            && let Some(point) = point
        {
            let top = area.min.y + 25.0;
            let travel = (area.height() - 66.0).max(0.0);
            let maximum = self.list.maximum();
            let position = self.list.thumb_position.unwrap_or_else(|| {
                self.list
                    .position(self.list.geometry.expect("configured list").1)
            });
            let offset = if maximum > 0.0 {
                (travel * position / maximum).clamp(0.0, travel).trunc()
            } else {
                0.0
            };
            let thumb = Rect::new(
                area.max.x - 23.0,
                top + offset,
                area.max.x - 2.0,
                top + offset + 16.0,
            );
            if thumb.contains(point) {
                self.list.drag = Some(point.y - thumb.min.y);
            } else if Rect::new(thumb.min.x, top, thumb.max.x, top + travel + 16.0).contains(point)
                && travel > 0.0
            {
                let shift = (area.height() - 50.0) / 5.0;
                let center = if point.y >= thumb.center().y {
                    (thumb.center().y + shift).min(point.y)
                } else {
                    (thumb.center().y - shift).max(point.y)
                };
                self.list
                    .scroll_to(((center - 8.0 - top) * maximum / travel).trunc());
                self.render.dirty = true;
            }
        }
        if event.button == MouseButton::Left && event.state == ButtonState::Released {
            self.list.drag = None;
        }
        if event.button == MouseButton::Right
            && event.state == ButtonState::Released
            && point.is_some_and(|p| area.contains(p))
        {
            self.list.native_focus = true;
        }
        if event.button == MouseButton::Left
            && event.state == ButtonState::Released
            && !point.is_some_and(|p| {
                area.contains(p)
                    || render_rect(
                        data.options.area(combo.name()),
                        window.physical_size().as_vec2(),
                    )
                    .contains(p)
            })
        {
            self.list.open = None;
            self.render.dirty = true;
        }
    }

    pub(in crate::playtest_ui::options) fn drag(
        &mut self,
        point: Option<Vec2>,
        held: bool,
        data: &UiData,
        window: &Window,
    ) {
        if let Some(combo) = self.list.open {
            if !held {
                self.list.drag = None;
                return;
            }
            if let Some(offset) = self.list.drag
                && let Some(point) = point
            {
                let (area, _) = controls::popup(data, window, self, combo);
                let travel = (area.height() - 66.0).max(0.0);
                if travel > 0.0 {
                    self.list.scroll_to(
                        ((point.y - offset - area.min.y - 25.0) * self.list.maximum() / travel)
                            .trunc(),
                    );
                    self.render.dirty = true;
                }
            }
            return;
        }
        if !self.advanced || !held {
            self.slider_press = None;
        } else if let Some(point) = point {
            self.move_slider(point.x, data, window, false);
        }
    }
    pub(in crate::playtest_ui::options) fn wheel_at(
        &mut self,
        forward: bool,
        point: Option<Vec2>,
        data: &UiData,
        window: &Window,
    ) -> bool {
        if self.list.open.is_none() {
            return self.advanced;
        }
        if point.is_some_and(|point| {
            controls::popup(data, window, self, self.list.open.expect("open list"))
                .0
                .contains(point)
        }) {
            self.activate(Action::Scroll(if forward { 1 } else { -1 }));
        }
        true
    }
    pub(in crate::playtest_ui::options) fn key(
        &mut self,
        event: &KeyboardInput,
        data: &UiData,
    ) -> bool {
        if let Some(combo) = self.list.open {
            if event.key_code == KeyCode::Escape && !event.state.is_pressed() {
                self.list.open = None;
                self.render.dirty = true;
                return true;
            }
            let arrow = match event.key_code {
                KeyCode::ArrowUp if event.state.is_pressed() => {
                    Some(self.list.cursor.saturating_sub(1))
                }
                KeyCode::ArrowDown if event.state.is_pressed() => {
                    Some((self.list.cursor + 1).min(self.count(combo) - 1))
                }
                _ => None,
            };
            if let Some(cursor) = arrow {
                self.list.cursor = cursor;
                self.reveal(combo);
                self.render.dirty = true;
                if self.list.native_focus {
                    self.activate(Action::Choose(combo, cursor));
                }
            } else if matches!(event.key_code, KeyCode::Enter | KeyCode::Space)
                && !event.state.is_pressed()
                && !self.list.native_focus
            {
                self.activate(Action::Choose(combo, self.list.cursor));
            } else if event.state.is_pressed()
                && let Key::Character(value) = &event.logical_key
                && let Some(first) = value.chars().next().filter(char::is_ascii_graphic)
                && let Some(row) = (1..=self.count(combo))
                    .map(|offset| (self.list.cursor + offset) % self.count(combo))
                    .find(|&row| {
                        label(data, self, combo, row)
                            .chars()
                            .next()
                            .is_some_and(|character| character.eq_ignore_ascii_case(&first))
                    })
            {
                self.list.cursor = row;
                self.list.first = row;
                self.list.position = None;
                self.list.thumb_position = None;
                self.render.dirty = true;
            }
            return true;
        }
        if !self.advanced {
            return false;
        }
        if event.key_code == KeyCode::Escape {
            return false;
        }
        if event.state.is_pressed()
            && let Some(kind) = self.focused
        {
            let value = kind.value(self);
            let [min, max] = kind.bounds(data);
            // The native two-unit increment skips the middle texture setting.
            if matches!(kind, Slider::Texture) {
                match event.key_code {
                    KeyCode::ArrowRight if value < max => kind.set(self, value + 1),
                    KeyCode::ArrowLeft if value > min => kind.set(self, value - 1),
                    _ => {}
                }
            } else if event.key_code == KeyCode::ArrowRight && value > min + 1 {
                kind.set(self, value - 2);
            } else if event.key_code == KeyCode::ArrowLeft && value < max - 1 {
                kind.set(self, value + 2);
            }
        }
        true
    }
    fn reveal(&mut self, combo: Combo) {
        self.list.position = None;
        self.list.thumb_position = None;
        if self.list.cursor < self.list.first {
            self.list.first = self.list.cursor;
        } else if self.list.cursor >= self.list.first + self.visible(combo) {
            self.list.first = self.list.cursor + 1 - self.visible(combo);
        }
    }
}
