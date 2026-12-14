use super::{Draft, UiData};
use bevy::prelude::*;

#[derive(Clone, Copy)]
pub(super) enum Slider {
    Music,
    Sfx,
    Voice,
    Scroll,
    Gamma,
}
impl Slider {
    pub const ALL: [Self; 5] = [
        Self::Music,
        Self::Sfx,
        Self::Voice,
        Self::Scroll,
        Self::Gamma,
    ];
    pub fn area(self, data: &UiData) -> Rect {
        data.options.area(match self {
            Self::Music => "SliderMusicVolume",
            Self::Sfx => "SliderSFXVolume",
            Self::Voice => "SliderVoiceVolume",
            Self::Scroll => "SliderScrollSpeed",
            Self::Gamma => "SliderGamma",
        })
    }
    pub const fn bounds(self) -> [i32; 2] {
        match self {
            Self::Scroll => [10, 145],
            _ => [0, 100],
        }
    }
    pub const fn value(self, draft: &Draft) -> i32 {
        match self {
            Self::Music => draft.music,
            Self::Sfx => draft.sfx,
            Self::Voice => draft.voice,
            Self::Scroll => draft.scroll,
            Self::Gamma => draft.gamma,
        }
    }
    pub const fn set(self, draft: &mut Draft, value: i32) {
        match self {
            Self::Music => draft.music = value,
            Self::Sfx => draft.sfx = value,
            Self::Voice => draft.voice = value,
            Self::Scroll => draft.scroll = value,
            Self::Gamma => draft.gamma = value,
        }
    }
}
fn integer(value: f32) -> i32 {
    num_traits::ToPrimitive::to_i32(&value.trunc()).expect("native slider coordinate")
}
fn real(value: i32) -> f32 {
    num_traits::ToPrimitive::to_f32(&value).expect("native slider coordinate")
}
// Gadget.h specifies the thumb size in physical pixels.
const THUMB_SIZE: Vec2 = Vec2::new(13.0, 16.0);

fn ticks(area: Rect, [min, max]: [i32; 2]) -> f32 {
    (area.width() - THUMB_SIZE.x) / real(max - min)
}
pub fn drawable(area: Rect) -> bool {
    area.min.is_finite()
        && area.max.is_finite()
        && area.width() > THUMB_SIZE.x
        && area.height() > 0.0
}
pub fn thumb(area: Rect, position: i32, bounds: [i32; 2]) -> Option<Rect> {
    if !drawable(area) {
        return None;
    }
    let offset = real(integer(real(position - bounds[0]) * ticks(area, bounds)))
        .clamp(0.0, area.width() - THUMB_SIZE.x);
    let top = area.min + Vec2::new(offset, 10.0);
    Some(Rect::from_corners(top, top + THUMB_SIZE))
}
pub fn drag(area: Rect, left: f32, mouse: f32, bounds: [i32; 2]) -> Option<i32> {
    if !drawable(area) {
        return None;
    }
    if mouse > area.max.x - 6.0 {
        return Some(bounds[1]);
    }
    if mouse < area.min.x + 6.0 {
        return Some(bounds[0]);
    }
    let centre = left.trunc() + 6.0;
    Some(if centre < area.min.x + 6.0 {
        bounds[0]
    } else if centre >= area.max.x - 6.0 {
        bounds[1]
    } else {
        (integer((centre - area.min.x - 6.0) / ticks(area, bounds)) + bounds[0])
            .clamp(bounds[0], bounds[1])
    })
}
pub fn page(area: Rect, position: i32, mouse: f32, bounds: [i32; 2]) -> Option<i32> {
    let centre = thumb(area, position, bounds)?.min.x - area.min.x + 6.0;
    let clicked = mouse.trunc() - area.min.x;
    let page = (area.width() / 5.0).trunc();
    let mut moved = if clicked >= centre {
        (centre + page).min(clicked)
    } else {
        (centre - page).max(clicked)
    };
    // Preserve GadgetHorizontalSliderInput's mixed local/screen clamp.
    if moved > area.min.x + area.width() - 6.0 {
        moved = area.min.x + area.height() - 6.0;
    }
    moved = moved.max(6.0);
    drag(area, area.min.x + moved - 6.0, mouse, bounds)
}

pub struct Boxes {
    area: Rect,
    width: f32,
    pub count: usize,
    pub selected: usize,
}
pub fn boxes(
    area: Rect,
    scale: f32,
    image_width: f32,
    position: i32,
    [min, max]: [i32; 2],
) -> Boxes {
    if !drawable(area) {
        return Boxes {
            area,
            width: 0.0,
            count: 0,
            selected: 0,
        };
    }
    let width = (image_width * scale).trunc();
    let percent = real(position - min) / real(max - min);
    let selected_x = area.min.x + real(integer(percent * area.width()));
    let mut start = area.min.x;
    let mut end = start + width;
    let mut count = 0;
    let mut selected = 0;
    loop {
        if end >= area.max.x {
            break;
        }
        if start <= selected_x && position != min {
            selected += 1;
        }
        start = end + 2.0;
        end = start + width;
        count += 1;
    }
    let covered = end - area.min.x - width;
    let blank = area.width() - covered;
    let mut area = area;
    area.min.x += (blank / 2.0).trunc();
    Boxes {
        area,
        width,
        count,
        selected,
    }
}
impl Boxes {
    /// The visible bar excludes the padding left over after fitting whole cells.
    pub fn rail(&self) -> Option<Rect> {
        let last = self.box_rect(self.count.checked_sub(1)?)?;
        let rail = Rect::from_corners(self.area.min, last.max);
        drawable(rail).then_some(rail)
    }

    pub fn aligned_thumb(&self, position: i32, bounds: [i32; 2]) -> Option<Rect> {
        let rail = self.rail()?;
        let x = thumb(rail, position, bounds)?.min.x;
        // At the authored size the arrow tip overlaps the last row of pixels.
        let tip = Vec2::new(x, rail.max.y - 1.0);
        Some(Rect::from_corners(tip, tip + THUMB_SIZE))
    }

    /// A one-fifth page rounds to zero on the three-stop texture control.
    /// Use the nearest thumb centre for both track presses and dragging.
    pub fn nearest_stop(&self, x: f32, bounds: [i32; 2]) -> Option<i32> {
        const HALF_WIDTH: f32 = THUMB_SIZE.x * 0.5;
        let rail = self.rail()?;
        let travel = (x - rail.min.x - HALF_WIDTH).clamp(0.0, rail.width() - THUMB_SIZE.x);
        Some(bounds[0] + integer((travel / ticks(rail, bounds)).round()))
    }

    pub fn box_rect(&self, index: usize) -> Option<Rect> {
        if index >= self.count {
            return None;
        }
        let offset = real(i32::try_from(index).expect("slider box count")) * (self.width + 2.0);
        let x = self.area.min.x + offset;
        Some(Rect::from_corners(
            Vec2::new(x, self.area.min.y),
            Vec2::new(x + self.width, self.area.min.y + self.width),
        ))
    }
    pub fn highlight(&self, index: usize) -> Option<Rect> {
        // Requested hover alignment: the rail and value cells share bounds.
        // Native W3D shifts and enlarges this image and draws an extra cell.
        self.box_rect(index)
    }
}

pub(super) fn scale(area: Rect, factor: Vec2) -> Rect {
    Rect::from_corners(area.min * factor, area.max * factor)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn texture_stops_follow_the_visible_cells_and_point_at_the_bottom_edge() {
        for (area, scale, expected_rail) in [
            (
                Rect::new(240.0, 355.0, 526.0, 379.0),
                1.0,
                Rect::new(240.0, 355.0, 524.0, 366.0),
            ),
            (
                Rect::new(1080.0, 1299.0, 2367.0, 1387.0),
                4.5,
                Rect::new(1086.0, 1299.0, 2359.0, 1348.0),
            ),
        ] {
            let bounds = [0, 2];
            let cells = boxes(area, scale, 11.0, 0, bounds);
            assert_eq!(cells.rail(), Some(expected_rail));
            for (fraction, value) in [(-0.5, 0), (0.1, 0), (0.4, 1), (0.6, 1), (0.9, 2), (1.5, 2)] {
                assert_eq!(
                    cells.nearest_stop(area.width().mul_add(fraction, area.min.x), bounds),
                    Some(value)
                );
                let arrow = cells.aligned_thumb(value, bounds).unwrap();
                assert_eq!(arrow.min.y.to_bits(), (expected_rail.max.y - 1.0).to_bits());
                assert!(arrow.min.x >= expected_rail.min.x && arrow.max.x <= expected_rail.max.x);
                assert_eq!(cells.nearest_stop(arrow.center().x, bounds), Some(value));
            }
        }
    }

    #[test]
    fn source_horizontal_slider_keeps_thumb_truncation_page_size_and_drag_endpoints() {
        let area = Rect::new(100.0, 50.0, 308.0, 76.0);
        assert_eq!(
            thumb(area, 50, [0, 100]),
            Some(Rect::new(197.0, 60.0, 210.0, 76.0))
        );
        assert_eq!(thumb(area, 250, [0, 100]), thumb(area, 100, [0, 100]));
        assert_eq!(drag(area, 197.0, 203.0, [0, 100]), Some(49));
        assert_eq!(drag(area, 197.0, 309.0, [0, 100]), Some(100));
        assert_eq!(drag(area, 197.0, 99.0, [0, 100]), Some(0));
        assert_eq!(page(area, 0, 180.0, [0, 100]), Some(21));
        let scroll = thumb(area, 0, [10, 145]).unwrap();
        assert_eq!(scroll.min.x.to_bits(), area.min.x.to_bits());
    }
    #[test]
    fn source_image_boxes_keep_two_physical_pixel_gaps_at_double_scale() {
        let layout = boxes(
            Rect::new(200.0, 100.0, 616.0, 152.0),
            2.0,
            20.0,
            50,
            [0, 100],
        );
        assert_eq!(layout.count, 9);
        assert_eq!(layout.selected, 5);
        assert_eq!(
            layout.box_rect(0),
            Some(Rect::new(219.0, 100.0, 259.0, 140.0))
        );
        assert_eq!(
            layout.box_rect(1).unwrap().min.x.to_bits(),
            261.0_f32.to_bits()
        );
        assert_eq!(
            layout.highlight(0),
            Some(Rect::new(219.0, 100.0, 259.0, 140.0))
        );
        assert!(layout.box_rect(9).is_none());
        assert!(layout.highlight(9).is_none());
        assert!(layout.highlight(10).is_none());
        assert_eq!(
            boxes(Rect::new(0.0, 0.0, 208.0, 26.0), 1.0, 20.0, 0, [0, 100]).selected,
            0
        );
    }
    #[test]
    fn horizontal_slider_hover_rail_matches_cells_at_all_values_and_display_scales() {
        let authored = Rect::new(404.0, 128.0, 612.0, 154.0);
        for (render, count, first, right) in [
            (
                Vec2::new(800.0, 600.0),
                16,
                Rect::new(404.0, 128.0, 415.0, 139.0),
                610.0_f32,
            ),
            (
                Vec2::new(1111.0, 777.0),
                17,
                // Native blankness is -1: integer division by two truncates
                // toward zero, so the first cell stays at scaled WND x=561.
                Rect::new(561.0, 165.0, 576.0, 180.0),
                848.0,
            ),
            (
                Vec2::new(1600.0, 1200.0),
                17,
                Rect::new(812.0, 256.0, 834.0, 278.0),
                1218.0,
            ),
            (
                Vec2::new(3600.0, 2260.0),
                18,
                Rect::new(1827.0, 482.0, 1876.0, 531.0),
                2743.0,
            ),
        ] {
            let area = crate::playtest_ui::window_geometry::render_rect(authored, render);
            for bounds in [[0, 100], [10, 145], [15, 61]] {
                for position in [bounds[0], i32::midpoint(bounds[0], bounds[1]), bounds[1]] {
                    let layout = boxes(area, render.x / 800.0, 11.0, position, bounds);
                    assert_eq!(layout.count, count);
                    assert_eq!(layout.highlight(0), Some(first));
                    assert_eq!(
                        layout.highlight(count - 1).unwrap().max.x.to_bits(),
                        right.to_bits()
                    );
                    assert!(layout.highlight(count).is_none());
                    for index in 0..count {
                        assert_eq!(layout.highlight(index), layout.box_rect(index));
                    }
                    if position == bounds[0] {
                        assert_eq!(layout.selected, 0);
                    } else if position == bounds[1] {
                        assert_eq!(layout.selected, count);
                    }
                }
            }
        }
    }

    #[test]
    fn horizontal_slider_cells_extract_matching_physical_bounds_across_dpi() {
        use bevy::camera::{ComputedCameraValues, RenderTargetInfo};
        use bevy::window::WindowResolution;
        let (mut app, window, camera) = crate::playtest_ui::window_geometry::tests::scene();
        let cells = [0, 1].map(|_| {
            app.world_mut()
                .spawn((Node::default(), UiTargetCamera(camera)))
                .id()
        });
        for (width, height, dpi, expected) in [
            (800, 600, 1.0, Rect::new(404.0, 128.0, 415.0, 139.0)),
            (1111, 777, 1.25, Rect::new(561.0, 165.0, 576.0, 180.0)),
            (3600, 2260, 2.0, Rect::new(1827.0, 482.0, 1876.0, 531.0)),
            (1600, 1200, 1.5, Rect::new(812.0, 256.0, 834.0, 278.0)),
        ] {
            let render = UVec2::new(width, height);
            let scale = render.as_vec2() / Vec2::new(800.0, 600.0);
            let area = crate::playtest_ui::window_geometry::render_rect(
                Rect::new(404.0, 128.0, 612.0, 154.0),
                render.as_vec2(),
            );
            let layout = boxes(area, scale.x, 11.0, 50, [0, 100]);
            for (entity, rect) in cells
                .into_iter()
                .zip([layout.box_rect(0), layout.highlight(0)])
            {
                // The Options presenter converts render bounds back to authored
                // percentages; Taffy then extracts physical geometry at the DPI.
                *app.world_mut().get_mut::<Node>(entity).unwrap() =
                    crate::playtest_ui::at(super::scale(rect.unwrap(), Vec2::ONE / scale));
            }
            let mut resolution = WindowResolution::new(width, height);
            resolution.set_scale_factor(dpi);
            resolution.set_physical_resolution(width, height);
            app.world_mut()
                .get_mut::<Window>(window)
                .unwrap()
                .resolution = resolution;
            app.world_mut().get_mut::<Camera>(camera).unwrap().computed = ComputedCameraValues {
                target_info: Some(RenderTargetInfo {
                    physical_size: render,
                    scale_factor: dpi,
                }),
                ..default()
            };
            app.update();
            app.update();
            for entity in cells {
                let node = app.world().get::<ComputedNode>(entity).unwrap();
                let transform = app.world().get::<UiGlobalTransform>(entity).unwrap();
                assert_eq!(
                    Rect::from_center_size(transform.translation, node.size()),
                    expected
                );
            }
        }
    }
    #[test]
    fn zero_or_narrow_travel_has_no_draw_or_input_result() {
        for width in [0.0, 12.0, 13.0] {
            let area = Rect::new(0.0, 0.0, width, 26.0);
            assert!(thumb(area, 30, [15, 61]).is_none());
            assert!(drag(area, 3.0, 9.0, [15, 61]).is_none());
            assert!(page(area, 30, 9.0, [15, 61]).is_none());
            let layout = boxes(area, 1.0, 11.0, 30, [15, 61]);
            assert_eq!(layout.count, 0);
            assert!(layout.box_rect(0).is_none());
            assert!(layout.highlight(0).is_none());
        }
        assert!(thumb(Rect::new(0.0, 0.0, 14.0, 26.0), 30, [15, 61]).is_some());
    }
}
