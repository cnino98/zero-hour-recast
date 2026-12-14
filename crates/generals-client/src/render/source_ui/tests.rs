use super::*;
use bevy::ecs::system::RunSystemOnce;

#[test]
fn hud_preserves_active_world_and_initializes_standalone_shell() {
    let mut world = World::new();
    let hud = world.spawn(camera(ClearColorConfig::None)).id();
    world.run_system_once(clear_color).unwrap();
    assert!(
        matches!(world.get::<Camera>(hud).unwrap().clear_color, ClearColorConfig::Custom(color) if color == Color::BLACK)
    );
    let scene = world
        .spawn((Camera::default(), crate::playtest_view::WorldCamera))
        .id();
    world.run_system_once(clear_color).unwrap();
    assert!(matches!(
        world.get::<Camera>(hud).unwrap().clear_color,
        ClearColorConfig::None
    ));
    world.get_mut::<Camera>(scene).unwrap().is_active = false;
    world.run_system_once(clear_color).unwrap();
    assert!(
        matches!(world.get::<Camera>(hud).unwrap().clear_color, ClearColorConfig::Custom(color) if color == Color::BLACK)
    );
    world.get_mut::<Camera>(scene).unwrap().is_active = true;
    world.run_system_once(clear_color).unwrap();
    assert!(matches!(
        world.get::<Camera>(hud).unwrap().clear_color,
        ClearColorConfig::None
    ));
    assert_eq!(
        world.get::<CompositingSpace>(hud),
        Some(&CompositingSpace::Srgb)
    );
    assert!(matches!(
        world.get::<Camera>(hud).unwrap().output_mode,
        CameraOutputMode::Write {
            blend_state: Some(BlendState::REPLACE),
            clear_color: ClearColorConfig::Custom(color)
        } if color == Color::BLACK
    ));
}

#[cfg(local_validation)]
mod gpu {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/source_ui/tests/gpu.rs"
    ));
}

#[test]
fn ui_encoded_storage_preserves_bytes_and_leaves_original_image_unchanged() {
    use bevy::{
        asset::RenderAssetUsages,
        image::ImageSampler,
        render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    };
    let mut original = Image::new(
        Extent3d {
            width: 2,
            height: 1,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![16, 32, 64, 128, 255, 0, 128, 0],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    original.sampler = ImageSampler::linear();
    let ui = encoded_image(original.clone());
    assert_eq!(ui.texture_descriptor.format, TextureFormat::Rgba8Unorm);
    assert_eq!(
        original.texture_descriptor.format,
        TextureFormat::Rgba8UnormSrgb
    );
    assert_eq!(ui.data, original.data);
    assert_eq!(ui.size(), original.size());
    assert_eq!(
        ui.texture_descriptor.mip_level_count,
        original.texture_descriptor.mip_level_count
    );
    assert_eq!(ui.sampler, original.sampler);
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/source_ui/tests/installed_items.rs"
));
