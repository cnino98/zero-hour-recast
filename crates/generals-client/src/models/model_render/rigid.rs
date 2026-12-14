//! Native rigid FVF vertices retain their original coordinates. HLOD assigns
//! each leaf its complete bone affine, without decomposing it into S/R/T.
use bevy::{
    camera::visibility::{NoAutoAabb, NoFrustumCulling},
    math::Affine3A,
    mesh::MeshTag,
    prelude::*,
};

#[cfg(test)]
mod tests;
#[cfg(all(test, local_validation))]
mod gpu {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/model_render/rigid_gpu.rs"
    ));
}

pub const CLEAR_DRAWABLE: u32 = 1;
const RIGID_NORMAL: u32 = 2;

#[derive(Component, Clone, Copy, PartialEq)]
#[require(MeshTag, NoAutoAabb, NoFrustumCulling)]
pub struct RigidMesh {
    pub local: Affine3A,
    pub model_offset: Vec3,
}

impl RigidMesh {
    pub fn new(matrix: [[f32; 3]; 4], model_offset: [f32; 3]) -> Self {
        Self {
            local: crate::render::sorted_view::submission::bound_transform(matrix),
            model_offset: Vec3::new(model_offset[0], model_offset[2], -model_offset[1])
                * crate::content::world_data::SOURCE_TO_RENDER,
        }
    }
}

type RigidLeaf = (
    Ref<'static, ChildOf>,
    Ref<'static, Transform>,
    &'static mut GlobalTransform,
    Ref<'static, RigidMesh>,
    &'static mut MeshTag,
    Option<&'static mut crate::render::sorted_view::submission::ModelSubmission>,
);

/// Run after Bevy's parent propagation, before source culling and extraction.
/// Only drawable leaves use this path; the parent's affine remains authoritative.
pub fn update_rigid_meshes(
    parents: Query<Ref<GlobalTransform>, Without<RigidMesh>>,
    mut parts: Query<RigidLeaf>,
) {
    for (parent, height, mut world, rigid, mut tag, submission) in &mut parts {
        let Ok(root) = parents.get(parent.parent()) else {
            continue;
        };
        // These are HLOD child meshes. Set_ObjectScale changes the native root,
        // not its children, whose ObjectScale remains 1 (rendobj.cpp constructor).
        // DX8TextureCategoryClass therefore leaves NORMALIZENORMALS disabled.
        let desired = (tag.0 & CLEAR_DRAWABLE) | RIGID_NORMAL;
        if tag.0 != desired {
            tag.0 = desired;
        }
        // Propagation can overwrite a leaf's complete bone affine even when
        // its local rigid input is unchanged. New links/submissions and direct
        // external world writes must therefore participate in this guard too.
        if !parent.is_changed()
            && !height.is_changed()
            && !root.is_changed()
            && !rigid.is_changed()
            && !world.is_changed()
            && !submission.as_ref().is_some_and(DetectChanges::is_changed)
        {
            continue;
        }
        let drawable_world = root.affine() * height.compute_affine();
        world.set_if_neq(GlobalTransform::from(Mat4::from(
            drawable_world * rigid.local,
        )));
        // W3DModelDraw::adjustTransformMtx applies cached AttachToBone offset
        // to the drawable root before HLOD culling. The local geometry affine
        // already contains this offset; do not apply it there a second time.
        let model_world = drawable_world * Affine3A::from_translation(rigid.model_offset);
        if let Some(mut submission) = submission
            && submission.rigid_model_world != Some(model_world)
        {
            submission.rigid_model_world = Some(model_world);
        }
    }
}
