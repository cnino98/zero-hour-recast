//! Rendered Hacker beam inspection shared by the capture schedule contract.
use super::Lasers;
use crate::render::source_material::SourceMaterial;
use bevy::prelude::*;
use std::error::Error;

#[derive(bevy::ecs::system::SystemParam)]
pub struct HackerBeamInspection<'w, 's> {
    camera: Single<
        'w,
        's,
        (&'static Camera, &'static GlobalTransform),
        With<crate::playtest_view::WorldCamera>,
    >,
    lasers: Res<'w, Lasers>,
    meshes: Res<'w, Assets<Mesh>>,
    materials: Res<'w, Assets<SourceMaterial>>,
    visuals: Query<
        'w,
        's,
        (
            &'static super::streams::StreamVisual,
            &'static Mesh3d,
            &'static MeshMaterial3d<SourceMaterial>,
            &'static ViewVisibility,
        ),
    >,
}

impl HackerBeamInspection<'_, '_> {
    pub fn visible(&self, actor: usize) -> Result<bool, Box<dyn Error>> {
        let (camera, transform) = *self.camera;
        let Some(viewport) = camera.logical_viewport_rect() else {
            return Ok(false);
        };
        for (&object, state) in &self.lasers.native.active {
            if state.parent != Some(actor) || !state.drawable_present {
                continue;
            }
            if state.points.into_iter().any(|point| {
                let point = Vec3::new(point[0], point[2], -point[1]) * 0.1;
                !camera
                    .world_to_viewport(transform, point)
                    .is_ok_and(|position| viewport.contains(position))
            }) {
                continue;
            }
            for (visual, mesh, material, visible) in &self.visuals {
                if !visible.get() {
                    continue;
                }
                let (Some(mesh), Some(material)) =
                    (self.meshes.get(&mesh.0), self.materials.get(&material.0))
                else {
                    continue;
                };
                for stream in &self.lasers.streams {
                    if stream.inspect(object, visual, mesh, material)? {
                        return Ok(true);
                    }
                }
            }
        }
        Ok(false)
    }
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/laser_beam/verification.rs"
));
