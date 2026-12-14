//! `DX8Wrapper` selects one supported sample count for every 3D color/depth pass.
use crate::playtest_view::{ScenePassCamera, WorldCamera};
use bevy::{
    prelude::*,
    render::{
        render_resource::{RenderPipelineDescriptor, TextureFormat},
        renderer::RenderAdapter,
    },
};

pub fn depth_pipeline(descriptor: &mut RenderPipelineDescriptor, samples: u32) {
    descriptor.multisample.count = samples;
    if samples > 1
        && let Some(fragment) = &mut descriptor.fragment
    {
        fragment.shader_defs.push("NATIVE_MSAA".into());
    }
}

type Cameras<'w, 's> =
    Query<'w, 's, &'static mut Msaa, Or<(With<WorldCamera>, With<ScenePassCamera>)>>;
pub fn configure(
    prefs: Res<crate::settings::options_preferences::Preferences>,
    adapter: Option<Res<RenderAdapter>>,
    mut device_mode: Local<Option<Msaa>>,
    mut cameras: Cameras,
) {
    let prefs = prefs.into_inner();
    let Some(adapter) = adapter else {
        return;
    };
    let mode = device_mode.get_or_insert_with(|| {
        // W3DDisplay initializes MSAA at device creation. OptionsMenu saves a
        // preference for the next device. Unsupported modes disable MSAA.
        let requested = prefs
            .field("AntiAliasing")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or_default();
        if matches!(requested, 2 | 4 | 8)
            && [
                TextureFormat::Rgba8UnormSrgb,
                TextureFormat::Depth32Float,
                TextureFormat::Depth24PlusStencil8,
            ]
            .iter()
            .all(|format| {
                adapter
                    .get_texture_format_features(*format)
                    .flags
                    .sample_count_supported(requested)
            })
        {
            Msaa::from_samples(requested)
        } else {
            Msaa::Off
        }
    });
    for mut camera in &mut cameras {
        camera.set_if_neq(*mode);
    }
}
