//! Native camera footprint at the map's average terrain height.
use crate::content::world_data::{RENDER_TO_SOURCE, SOURCE_TO_RENDER};

use super::{Display, Radar, full_area, projection};
use crate::{control_bar::UiData, playtest_ui::Layer, playtest_view::WorldCamera};
use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    window::PrimaryWindow,
};

#[derive(Component)]
pub struct Backdrop;

#[derive(Component)]
pub struct Edge(usize);

type BackdropNode = (&'static mut Node, &'static mut Visibility);
type BackdropFilter = (With<Backdrop>, Without<Display>, Without<Edge>);
type EdgeNode = (
    &'static Edge,
    &'static mut Node,
    &'static mut UiTransform,
    &'static mut Visibility,
);

pub(super) fn setup(commands: &mut Commands, images: &mut Assets<Image>) {
    let top = [225, 225, 0, 255];
    let bottom = [158, 158, 0, 255];
    commands.spawn((
        Backdrop,
        Layer::Game,
        Node::default(),
        BackgroundColor(Color::BLACK),
        ZIndex(1),
    ));
    for (index, colors) in [[top, top], [top, bottom], [bottom, bottom], [bottom, top]]
        .into_iter()
        .enumerate()
    {
        let mut image = Image::new(
            Extent3d {
                width: 2,
                height: 1,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            colors.concat(),
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::default(),
        );
        image.sampler = ImageSampler::linear();
        commands.spawn((
            Edge(index),
            Layer::Game,
            ImageNode {
                image_mode: bevy::ui::widget::NodeImageMode::Stretch,
                ..ImageNode::new(images.add(image))
            },
            Node::default(),
            UiTransform::default(),
            ZIndex(3),
        ));
    }
}

pub fn update(
    radar: Res<Radar>,
    data: Res<UiData>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<WorldCamera>>,
    display: Single<&Visibility, With<Display>>,
    mut backdrop: Single<BackdropNode, BackdropFilter>,
    mut edges: Query<EdgeNode, (Without<Backdrop>, Without<Display>)>,
) {
    let radar = radar.into_inner();
    let data = data.into_inner();
    let window = window.into_inner();
    let camera = camera.into_inner();
    let display = display.into_inner();
    let factor = window.scale_factor();
    let bounds = full_area(data, window);
    *backdrop.0 = rect_node(Rect::from_corners(bounds.min / factor, bounds.max / factor));
    *backdrop.1 = *display;
    let fitted = projection::fit(
        Rect::from_corners(bounds.min + Vec2::ONE, bounds.max - Vec2::ONE),
        radar.world,
    );
    let corners = camera_points(camera, radar.average_z)
        .map(|points| points.map(|point| projection::world_pixel(point, fitted, radar.world)));
    for (edge, mut node, mut transform, mut visibility) in &mut edges {
        *visibility = Visibility::Hidden;
        if !matches!(*display, Visibility::Visible) {
            continue;
        }
        let Some(points) = corners else { continue };
        let Some([start, end]) =
            projection::clip([points[edge.0], points[(edge.0 + 1) % 4]], bounds)
        else {
            continue;
        };
        let start = start / factor;
        let end = end / factor;
        let displacement = end - start;
        let length = displacement.length();
        if length == 0.0 {
            continue;
        }
        let center = (start + end) * 0.5;
        *node = rect_node(Rect::from_center_size(
            center,
            Vec2::new(length, 1.0 / factor),
        ));
        transform.rotation = Rot2::radians(displacement.y.atan2(displacement.x));
        *visibility = Visibility::Visible;
    }
}

fn rect_node(rect: Rect) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(rect.min.x),
        top: px(rect.min.y),
        width: px(rect.width()),
        height: px(rect.height()),
        ..default()
    }
}

fn camera_points(
    (camera, transform): (&Camera, &GlobalTransform),
    average_z: f32,
) -> Option<[Vec2; 4]> {
    let bounds = camera.logical_viewport_rect()?;
    let pixels = [
        bounds.min,
        Vec2::new(bounds.max.x, bounds.min.y),
        bounds.max,
        Vec2::new(bounds.min.x, bounds.max.y),
    ];
    let mut points = [Vec2::ZERO; 4];
    for (point, pixel) in points.iter_mut().zip(pixels) {
        let ray = camera.viewport_to_world(transform, pixel).ok()?;
        let distance = ray.intersect_plane(
            Vec3::Y * (average_z * SOURCE_TO_RENDER),
            InfinitePlane3d::new(Vec3::Y),
        )?;
        let world = ray.get_point(distance);
        *point = Vec2::new(world.x, -world.z) * RENDER_TO_SOURCE;
    }
    Some(points)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::{CameraProjection, ComputedCameraValues, RenderTargetInfo};

    #[test]
    fn source_camera_footprint_keeps_world_scale_across_dpi_and_average_height() {
        // A 50-degree horizontal source camera, 310 world units above the
        // average terrain plane, on a 5120-unit map. This camera-only fixture
        // points straight down so each footprint edge has an independent formula.
        let map = Vec2::splat(5120.0);
        let radar = Rect::new(0.0, 0.0, 512.0, 512.0);
        for (physical, scale) in [
            (UVec2::new(1600, 1200), 1.0),
            (UVec2::new(3200, 2400), 2.0),
            (UVec2::new(3600, 2260), 2.0),
            (UVec2::new(1111, 777), 1.25),
        ] {
            let viewport = UVec2::new(physical.x, physical.y * 4 / 5);
            let size = viewport.as_vec2();
            let aspect = size.x / size.y;
            let horizontal_half_span = 310.0 * 25.0_f32.to_radians().tan();
            let vertical_half_span = horizontal_half_span / aspect;
            let projection = PerspectiveProjection {
                fov: 2.0 * (25.0_f32.to_radians().tan() / aspect).atan(),
                aspect_ratio: aspect,
                near: 1.0,
                far: 1000.0,
                ..default()
            };
            let camera = Camera {
                viewport: Some(bevy::camera::Viewport {
                    physical_size: viewport,
                    ..default()
                }),
                computed: ComputedCameraValues {
                    clip_from_view: projection.get_clip_from_view(),
                    target_info: Some(RenderTargetInfo {
                        physical_size: physical,
                        scale_factor: scale,
                    }),
                    ..default()
                },
                ..default()
            };
            for average_height in [0.0, 50.0] {
                let transform = GlobalTransform::from(
                    Transform::from_xyz(256.0, (average_height + 310.0) * SOURCE_TO_RENDER, -256.0)
                        .looking_at(
                            Vec3::new(256.0, average_height * SOURCE_TO_RENDER, -256.0),
                            Vec3::NEG_Z,
                        ),
                );
                let points = camera_points((&camera, &transform), average_height).unwrap();
                let offsets = [
                    Vec2::new(-horizontal_half_span, vertical_half_span),
                    Vec2::new(horizontal_half_span, vertical_half_span),
                    Vec2::new(horizontal_half_span, -vertical_half_span),
                    Vec2::new(-horizontal_half_span, -vertical_half_span),
                ];
                for (point, offset) in points.into_iter().zip(offsets) {
                    let expected = Vec2::splat(2560.0) + offset;
                    assert!(
                        point.abs_diff_eq(expected, 0.01),
                        "point={point:?} expected={expected:?}"
                    );
                    assert_eq!(
                        projection::world_pixel(point, radar, map),
                        projection::world_pixel(expected, radar, map),
                    );
                }
                let pixels = points.map(|point| projection::world_pixel(point, radar, map));
                // Native 128-cell integer quantization makes this footprint 28px
                // wide in a 512px radar: the outline must not be enlarged to an icon.
                assert_eq!((pixels[1].x - pixels[0].x).to_bits(), 28.0_f32.to_bits());
            }
        }
    }
}

#[cfg(test)]
#[path = "view_box_extraction_tests.rs"]
mod extraction_tests;
