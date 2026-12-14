//! Skip empty W3D scene lists while retaining the initial clear and final output.
use super::{ScenePassCamera, WorldCamera};
use bevy::{
    camera::{
        Camera3dDepthLoadOp, CameraOutputMode,
        visibility::{NoCpuCulling, RenderLayers, VisibleEntities},
    },
    prelude::*,
};

type MeshLayers<'w, 's> = Query<
    'w,
    's,
    (
        Option<&'static RenderLayers>,
        Option<&'static InheritedVisibility>,
    ),
    With<Mesh3d>,
>;
type SceneCameras<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Camera,
        &'static Camera3d,
        &'static RenderLayers,
    ),
    (
        With<ScenePassCamera>,
        Without<WorldCamera>,
        Without<crate::models::model_shadow_volume::ShadowVolumePass>,
        Without<crate::render::occlusion::OcclusionPreparePass>,
        Without<crate::render::occlusion::OcclusionResolvePass>,
    ),
>;

type VisibleSceneCameras<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Camera,
        &'static Camera3d,
        &'static RenderLayers,
        &'static VisibleEntities,
    ),
    (
        With<ScenePassCamera>,
        Without<WorldCamera>,
        Without<crate::models::model_shadow_volume::ShadowVolumePass>,
        Without<crate::render::occlusion::OcclusionPreparePass>,
        Without<crate::render::occlusion::OcclusionResolvePass>,
    ),
>;
type UnculledMeshes<'w, 's> = Query<
    'w,
    's,
    (
        Option<&'static RenderLayers>,
        Option<&'static InheritedVisibility>,
    ),
    (With<Mesh3d>, With<NoCpuCulling>),
>;

/// Profile counts for eligible intermediate passes, before and after visibility.
#[cfg(local_validation)]
#[derive(Resource, Default)]
pub struct PassCounts {
    pub globally_active: usize,
    pub visible_empty: usize,
    pub active: usize,
}

const fn can_skip(camera: &Camera, depth: &Camera3d) -> bool {
    matches!(camera.output_mode, CameraOutputMode::Skip)
        && matches!(camera.clear_color, ClearColorConfig::None)
        && matches!(depth.depth_load_op, Camera3dDepthLoadOp::Load)
}

pub fn update(meshes: MeshLayers, mut cameras: SceneCameras) {
    let mut occupied = RenderLayers::none();
    for (layers, visible) in &meshes {
        if visible.is_none_or(|visible| visible.get()) {
            for layer in layers.unwrap_or_default().iter() {
                occupied = occupied.with(layer);
            }
        }
    }
    for (mut camera, depth, layers) in &mut cameras {
        // These scene passes contain only Mesh3d draws (including water,
        // smudges, sorted batches and particles). UI has its own output camera.
        // Never remove a clear, final copy, or depth initialization operation.
        if !can_skip(&camera, depth) {
            continue;
        }
        let active = occupied.intersects(layers);
        if camera.is_active != active {
            camera.is_active = active;
        }
    }
}

/// Bevy has populated this frame's camera lists. An empty load-only pass has
/// no framebuffer effect, so omit its extraction and render schedule as well.
/// `update` reactivates occupied layers before the next visibility calculation.
pub fn skip_invisible(
    meshes: UnculledMeshes,
    mut cameras: VisibleSceneCameras,
    #[cfg(local_validation)] counts: Option<ResMut<PassCounts>>,
) {
    #[cfg(local_validation)]
    let mut observed = PassCounts::default();
    // NoCpuCulling meshes are absent from VisibleEntities. Retain any camera
    // they could use; the render-world GPU path owns their visibility decision.
    let mut unculled = RenderLayers::none();
    for (layers, visible) in &meshes {
        if visible.is_none_or(|visible| visible.get()) {
            for layer in layers.unwrap_or_default().iter() {
                unculled = unculled.with(layer);
            }
        }
    }
    for (mut camera, depth, layers, visible) in &mut cameras {
        if !camera.is_active || !can_skip(&camera, depth) {
            continue;
        }
        #[cfg(local_validation)]
        {
            observed.globally_active += 1;
        }
        if !unculled.intersects(layers) && visible.entities.values().all(Vec::is_empty) {
            camera.is_active = false;
            #[cfg(local_validation)]
            {
                observed.visible_empty += 1;
            }
        }
        #[cfg(local_validation)]
        {
            observed.active += usize::from(camera.is_active);
        }
    }
    #[cfg(local_validation)]
    if let Some(mut counts) = counts {
        *counts = observed;
    }
}

#[cfg(test)]
mod tests;

#[cfg(all(test, local_validation))]
mod gpu {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_view/pass_visibility/gpu.rs"
    ));
}
