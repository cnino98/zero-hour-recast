//! `HTreeClass::Anim_Update` and single-bone `MeshGeometryClass` deformation.
use super::{Error, Mesh, Model, Pivot, animation::Clip, quaternion_axes};
use std::sync::Arc;

pub struct Hierarchy {
    name: String,
    pivots: Vec<Pivot>,
}

pub struct Deformation {
    positions: Arc<[[f32; 3]]>,
    normals: Option<Arc<[[f32; 3]]>>,
    bones: Vec<usize>,
    rigid: Option<usize>,
}

/// Local captured-bone transform, post-multiplied after authored animation.
pub struct BoneControl {
    pub name: String,
    pub axes: [[f32; 3]; 3],
    pub translation: [f32; 3],
}

pub struct MeshPose {
    /// Original local rigid geometry is shared; this affine replaces CPU vertices.
    /// Legacy CPU pose calls leave this absent and retain positions/normals.
    pub rigid_transform: Option<[[f32; 3]; 4]>,
    /// Cached attach-to-module translation applied to the drawable HLOD root.
    pub model_offset: [f32; 3],
    pub bound_transform: [[f32; 3]; 4],
    pub positions: Vec<[f32; 3]>,
    pub normals: Option<Vec<[f32; 3]>>,
    pub visible: bool,
}

enum Motion<'a> {
    Single(Option<&'a Clip>, f32),
    Blend((&'a Clip, f32), (&'a Clip, f32), f32),
}
impl Motion<'_> {
    fn pivot_limit(&self, name: &str, count: usize) -> Result<usize, Error> {
        match self {
            Self::Single(clip, _) => clip
                .map(|clip| clip.pivot_limit(name, count))
                .transpose()
                .map(|limit| limit.unwrap_or(0)),
            Self::Blend((first, _), (second, _), _) => Ok(first
                .pivot_limit(name, count)?
                .min(second.pivot_limit(name, count)?)),
        }
    }
    fn sample(&self, pivot: usize) -> ([f32; 3], [f32; 4], bool) {
        match self {
            Self::Single(clip, frame) => clip
                .map_or(([0.0; 3], [0.0, 0.0, 0.0, 1.0], true), |clip| {
                    clip.sample(pivot, *frame)
                }),
            Self::Blend((first, frame0), (second, frame1), ratio) => {
                let (a, qa, va) = first.sample(pivot, *frame0);
                let (b, qb, vb) = second.sample(pivot, *frame1);
                let complement = 1.0 - *ratio;
                (
                    std::array::from_fn(|axis| {
                        let first = complement * a[axis];
                        let second = *ratio * b[axis];
                        first + second
                    }),
                    super::animation::slerp(qa, qb, *ratio),
                    va || vb,
                )
            }
        }
    }
}

struct Transform {
    axes: [[f32; 3]; 3],
    position: [f32; 3],
}

impl Transform {
    const fn identity() -> Self {
        Self {
            axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            position: [0.0; 3],
        }
    }
    fn vector(&self, vector: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|axis| {
            let x = self.axes[0][axis] * vector[0];
            let y = self.axes[1][axis] * vector[1];
            let z = self.axes[2][axis] * vector[2];
            x + y + z
        })
    }
    fn point(&self, point: [f32; 3]) -> [f32; 3] {
        let rotated = self.vector(point);
        std::array::from_fn(|axis| rotated[axis] + self.position[axis])
    }
}

impl Hierarchy {
    pub(super) const fn new(name: String, pivots: Vec<Pivot>) -> Self {
        Self { name, pivots }
    }

    fn descends_from(&self, name: Option<&str>, ancestor: usize) -> bool {
        let Some(mut index) = name.and_then(|name| {
            self.pivots
                .iter()
                .position(|pivot| pivot.name.eq_ignore_ascii_case(name))
        }) else {
            return false;
        };
        // Native traversal starts at the parent: another subobject on the same
        // bone is not a descendant of the selected subobject.
        while let Some(parent) = self.pivots[index].parent {
            if parent == ancestor {
                return true;
            }
            index = parent;
        }
        false
    }

    fn bone_transforms(&self, transforms: &[Transform]) -> Vec<BoneControl> {
        self.pivots
            .iter()
            .zip(transforms)
            .skip(1)
            .map(|(pivot, transform)| BoneControl {
                name: pivot.name.clone(),
                axes: transform.axes,
                translation: transform.position,
            })
            .collect()
    }

    fn pose(
        &self,
        clip: Option<&Clip>,
        frame: f32,
        controls: &[BoneControl],
    ) -> Result<(Vec<Transform>, Vec<bool>), Error> {
        self.evaluate(&Motion::Single(clip, frame), controls)
    }

    fn evaluate(
        &self,
        motion: &Motion<'_>,
        controls: &[BoneControl],
    ) -> Result<(Vec<Transform>, Vec<bool>), Error> {
        // HTreeClass applies by index, not hierarchy/bone name. Blends use the
        // minimum animated pivot count, while pristine extra pivots keep base pose.
        let animated_pivots = motion.pivot_limit(&self.name, self.pivots.len())?;
        let mut transforms = vec![Transform::identity()];
        let mut visible = vec![true];
        for (index, pivot) in self.pivots.iter().enumerate().skip(1) {
            let parent = pivot
                .parent
                .and_then(|parent| transforms.get(parent))
                .ok_or(Error::InvalidChunk("animation hierarchy parent order"))?;
            let (translation, rotation, mut visibility) = if index < animated_pivots {
                motion.sample(index)
            } else {
                ([0.0; 3], [0.0, 0.0, 0.0, 1.0], true)
            };
            // HTree builds parent * base first, translates in that basis,
            // then post-multiplies animation. Keep the native rounding order.
            let mut transform = Transform {
                axes: quaternion_axes(pivot.rotation).map(|axis| parent.vector(axis)),
                position: parent.point(pivot.translation),
            };
            if index < animated_pivots {
                transform.position = transform.point(translation);
                transform.axes = quaternion_axes(rotation).map(|axis| transform.vector(axis));
            }
            if let Some(control) = controls
                .iter()
                .rev()
                .find(|control| control.name.eq_ignore_ascii_case(&pivot.name))
            {
                let position = transform.point(control.translation);
                transform.axes = control.axes.map(|axis| transform.vector(axis));
                transform.position = position;
                visibility = true;
            }
            transforms.push(transform);
            visible.push(visibility);
        }
        Ok((transforms, visible))
    }
}

/// Source vertices before the HLOD pristine attachment is baked into `Mesh`.
pub struct RigidGeometry<'a> {
    pub positions: &'a [[f32; 3]],
    pub normals: Option<&'a [[f32; 3]]>,
}

/// Shared original FVF inputs, retained without allocating another vertex buffer.
#[derive(Clone)]
pub struct SharedRigidGeometry {
    pub positions: Arc<[[f32; 3]]>,
    pub normals: Option<Arc<[[f32; 3]]>>,
}

impl Mesh {
    /// Native shadow geometry always reads the original mesh vertex array,
    /// including standalone skins (only HLOD shadow admission excludes skin).
    #[must_use]
    pub fn shadow_positions(&self) -> &[[f32; 3]] {
        self.deformation
            .as_ref()
            .map_or(&self.positions, |source| &source.positions)
    }

    /// Retain the original local arrays for lazy first-binding mesh preparation.
    #[must_use]
    pub fn shared_rigid_geometry(&self) -> Option<SharedRigidGeometry> {
        let deformation = self.deformation.as_ref()?;
        deformation.rigid?;
        Some(SharedRigidGeometry {
            positions: deformation.positions.clone(),
            normals: deformation.normals.clone(),
        })
    }

    /// Native rigid FVF input; skins have a separate dynamic vertex upload.
    #[must_use]
    pub fn rigid_geometry(&self) -> Option<RigidGeometry<'_>> {
        let deformation = self.deformation.as_ref()?;
        deformation.rigid?;
        Some(RigidGeometry {
            positions: &deformation.positions,
            normals: deformation.normals.as_deref(),
        })
    }
}

impl Deformation {
    /// Original single-bone influence for a vertex, or the rigid mesh attachment.
    #[must_use]
    pub fn vertex_bone(&self, vertex: usize) -> Option<usize> {
        self.positions.get(vertex)?;
        self.rigid.or_else(|| self.bones.get(vertex).copied())
    }

    pub(super) fn skin(mesh: &Mesh, influences: &[u8]) -> Self {
        Self {
            positions: mesh.positions.clone().into(),
            normals: mesh.normals.clone().map(Arc::from),
            bones: influences
                .chunks_exact(8)
                .map(|data| usize::from(u16::from_le_bytes([data[0], data[1]])))
                .collect(),
            rigid: None,
        }
    }
    pub(super) fn rigid(mesh: &Mesh, bone: usize) -> Self {
        Self {
            positions: mesh.positions.clone().into(),
            normals: mesh.normals.clone().map(Arc::from),
            bones: Vec::new(),
            rigid: Some(bone),
        }
    }

    fn pose(&self, transforms: &[Transform], visible: &[bool]) -> Result<MeshPose, Error> {
        if let Some(bone) = self.rigid.filter(|_| !self.positions.is_empty()) {
            let transform = transforms
                .get(bone)
                .ok_or(Error::InvalidChunk("animation skin bone missing"))?;
            // A rigid attachment uses this one bone for every vertex. Retain
            // the same baked pose and arithmetic without allocating N references.
            let positions = self
                .positions
                .iter()
                .map(|&point| transform.point(point))
                .collect();
            let normals = self.normals.as_ref().map(|normals| {
                normals
                    .iter()
                    .take(self.positions.len())
                    .map(|&normal| transform.vector(normal))
                    .collect()
            });
            return self.finish_pose(positions, normals, visible);
        }
        // Each source vertex has one influence. Resolve it directly instead of
        // allocating a vertex-sized temporary array of transform references.
        let transform = |index: usize| {
            let bone = self.rigid.unwrap_or_else(|| self.bones[index]);
            transforms
                .get(bone)
                .ok_or(Error::InvalidChunk("animation skin bone missing"))
        };
        let positions = self
            .positions
            .iter()
            .enumerate()
            .map(|(index, &point)| transform(index).map(|transform| transform.point(point)))
            .collect::<Result<Vec<_>, _>>()?;
        let normals = self
            .normals
            .as_ref()
            .map(|normals| {
                normals
                    .iter()
                    .take(self.positions.len())
                    .enumerate()
                    .map(|(index, &normal)| {
                        transform(index).map(|transform| transform.vector(normal))
                    })
                    .collect::<Result<Vec<_>, _>>()
            })
            .transpose()?;
        self.finish_pose(positions, normals, visible)
    }

    fn finish_pose(
        &self,
        positions: Vec<[f32; 3]>,
        normals: Option<Vec<[f32; 3]>>,
        visible: &[bool],
    ) -> Result<MeshPose, Error> {
        if positions
            .iter()
            .flatten()
            .chain(normals.iter().flatten().flatten())
            .any(|value| !value.is_finite())
        {
            return Err(Error::NonFinite);
        }
        Ok(MeshPose {
            rigid_transform: None,
            model_offset: [0.0; 3],
            bound_transform: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0; 3]],
            positions,
            normals,
            visible: self.rigid.is_none_or(|bone| visible[bone]),
        })
    }
}

fn mesh_transform(mesh: &Mesh, hierarchy: &Hierarchy, transforms: &[Transform]) -> [[f32; 3]; 4] {
    mesh.bone_name
        .as_ref()
        .and_then(|name| {
            hierarchy
                .pivots
                .iter()
                .position(|pivot| &pivot.name == name)
        })
        .map_or(mesh.bound_transform, |index| {
            let transform = &transforms[index];
            [
                transform.axes[0],
                transform.axes[1],
                transform.axes[2],
                transform.position,
            ]
        })
}

impl Model {
    /// `W3DModelDraw::doHideShowSubObjs`: affect the named subobject and all
    /// subobjects attached to descendant bones, preserving unrelated attributes.
    pub fn set_subobject_hidden(&mut self, name: &str, hidden: bool) {
        let Some(selected) = self
            .meshes
            .iter()
            .position(|mesh| mesh.name.eq_ignore_ascii_case(name))
            .or_else(|| {
                self.meshes.iter().position(|mesh| {
                    mesh.name
                        .split_once('.')
                        .map_or(mesh.name.as_str(), |(_, suffix)| suffix)
                        .eq_ignore_ascii_case(name)
                })
            })
        else {
            return;
        };
        let ancestor = self.hierarchy.as_ref().and_then(|hierarchy| {
            let name = self.meshes[selected].bone_name.as_ref()?;
            hierarchy
                .pivots
                .iter()
                .position(|pivot| pivot.name.eq_ignore_ascii_case(name))
        });
        for (index, mesh) in self.meshes.iter_mut().enumerate() {
            let descendant = self.hierarchy.as_ref().is_some_and(|hierarchy| {
                ancestor.is_some_and(|ancestor| {
                    hierarchy.descends_from(mesh.bone_name.as_deref(), ancestor)
                })
            });
            if index == selected || descendant {
                if hidden {
                    mesh.attributes |= super::MESH_FLAG_HIDDEN;
                } else {
                    mesh.attributes &= !super::MESH_FLAG_HIDDEN;
                }
            }
        }
    }

    /// Current native hierarchy position, used by animated weapon FX bones.
    /// # Errors
    /// Rejects invalid animation frames, hierarchies and bone references.
    pub fn posed_bone_position(
        &self,
        name: &str,
        clip: Option<&Clip>,
        frame: f32,
    ) -> Result<Option<[f32; 3]>, Error> {
        Ok(self
            .posed_bone_matrix(name, clip, frame)?
            .map(|matrix| matrix.map(|row| row[3])))
    }

    /// Native row-major pristine or animated bone matrix in model coordinates.
    /// # Errors
    /// Rejects invalid animation frames, hierarchies and bone references.
    pub fn posed_bone_matrix(
        &self,
        name: &str,
        clip: Option<&Clip>,
        frame: f32,
    ) -> Result<Option<[[f32; 4]; 3]>, Error> {
        let transform = if let Some(clip) = clip {
            if !frame.is_finite() || frame < 0.0 || frame >= f32::from(clip.frame_count) {
                return Err(Error::InvalidChunk("animation sample frame"));
            }
            let Some(hierarchy) = &self.hierarchy else {
                return Ok(None);
            };
            let Some(index) = hierarchy
                .pivots
                .iter()
                .position(|pivot| pivot.name.eq_ignore_ascii_case(name))
            else {
                return Ok(None);
            };
            let (mut transforms, _) = hierarchy.pose(Some(clip), frame, &[])?;
            transforms.remove(index)
        } else {
            let Some(transform) = self.pristine_transform(name) else {
                return Ok(None);
            };
            transform
        };
        Ok(Some(std::array::from_fn(|row| {
            [
                transform.axes[0][row],
                transform.axes[1][row],
                transform.axes[2][row],
                transform.position[row],
            ]
        })))
    }

    /// Animated and captured bone position, including turret and barrel controls.
    /// # Errors
    /// Rejects malformed animation frames or hierarchy indices.
    pub fn controlled_bone_position(
        &self,
        name: &str,
        clip: Option<&Clip>,
        frame: f32,
        controls: &[BoneControl],
    ) -> Result<Option<[f32; 3]>, Error> {
        validate_frame(clip, frame)?;
        let Some(hierarchy) = &self.hierarchy else {
            return Ok(None);
        };
        let Some(index) = hierarchy
            .pivots
            .iter()
            .position(|pivot| pivot.name.eq_ignore_ascii_case(name))
        else {
            return Ok(None);
        };
        let (transforms, _) = hierarchy.pose(clip, frame, controls)?;
        Ok(Some(transforms[index].position))
    }

    /// Current model-space bones for native client effect placement.
    /// # Errors
    /// Rejects malformed animation frames or unresolved hierarchy indices.
    pub fn controlled_bones(
        &self,
        clip: Option<&Clip>,
        frame: f32,
        controls: &[BoneControl],
    ) -> Result<Vec<BoneControl>, Error> {
        validate_frame(clip, frame)?;
        let Some(hierarchy) = &self.hierarchy else {
            return Ok(Vec::new());
        };
        let (transforms, _) = hierarchy.pose(clip, frame, controls)?;
        Ok(hierarchy.bone_transforms(&transforms))
    }

    /// Evaluates `HTreeClass` base/animation transforms and `PivotClass::Capture_Update`.
    /// # Errors
    /// Rejects malformed animation frames or unresolved hierarchy indices.
    pub fn controlled_pose(
        &self,
        clip: Option<&Clip>,
        frame: f32,
        controls: &[BoneControl],
    ) -> Result<Vec<MeshPose>, Error> {
        validate_frame(clip, frame)?;
        let hierarchy = self.hierarchy.as_ref();
        let transformed = hierarchy
            .map(|hierarchy| hierarchy.pose(clip, frame, controls))
            .transpose()?;
        self.pose_meshes(transformed.as_ref())
    }

    /// Evaluates one hierarchy for both the drawn meshes and their client bone snapshot.
    /// # Errors
    /// Rejects malformed animation frames or unresolved hierarchy indices.
    pub fn controlled_pose_and_bones(
        &self,
        clip: Option<&Clip>,
        frame: f32,
        controls: &[BoneControl],
    ) -> Result<(Vec<MeshPose>, Vec<BoneControl>), Error> {
        validate_frame(clip, frame)?;
        let Some(hierarchy) = &self.hierarchy else {
            return Ok((self.pose_meshes(None)?, Vec::new()));
        };
        let transformed = hierarchy.pose(clip, frame, controls)?;
        let meshes = self.pose_meshes(Some(&transformed))?;
        let bones = hierarchy.bone_transforms(&transformed.0);
        Ok((meshes, bones))
    }

    /// Evaluate one hierarchy, retaining native matrices for selected rigid meshes.
    /// Unselected meshes use the unchanged CPU deformation path.
    /// # Errors
    /// Rejects invalid frames, selection masks, non-rigid selections and transforms.
    pub fn controlled_render_pose_and_bones(
        &self,
        clip: Option<&Clip>,
        frame: f32,
        controls: &[BoneControl],
        rigid: &[bool],
    ) -> Result<(Vec<MeshPose>, Vec<BoneControl>), Error> {
        validate_frame(clip, frame)?;
        if rigid.len() != self.meshes.len() {
            return Err(Error::InvalidChunk("rigid render mesh selection"));
        }
        let Some(hierarchy) = &self.hierarchy else {
            if rigid.iter().any(|selected| *selected) {
                return Err(Error::InvalidChunk("rigid render hierarchy missing"));
            }
            return Ok((self.pose_meshes(None)?, Vec::new()));
        };
        let (transforms, visibility) = hierarchy.pose(clip, frame, controls)?;
        let poses = self
            .meshes
            .iter()
            .zip(rigid)
            .map(|(mesh, selected)| {
                let mut pose = if *selected {
                    let bone = mesh
                        .deformation
                        .as_ref()
                        .and_then(|data| data.rigid)
                        .ok_or(Error::InvalidChunk("rigid render skin selection"))?;
                    let transform = transforms
                        .get(bone)
                        .ok_or(Error::InvalidChunk("animation rigid bone missing"))?;
                    let matrix = [
                        transform.axes[0],
                        transform.axes[1],
                        transform.axes[2],
                        transform.position,
                    ];
                    if matrix.iter().flatten().any(|value| !value.is_finite()) {
                        return Err(Error::NonFinite);
                    }
                    MeshPose {
                        rigid_transform: Some(matrix),
                        model_offset: [0.0; 3],
                        bound_transform: matrix,
                        positions: Vec::new(),
                        normals: None,
                        visible: visibility[bone],
                    }
                } else if let Some(deformation) = &mesh.deformation {
                    deformation.pose(&transforms, &visibility)?
                } else {
                    MeshPose {
                        rigid_transform: None,
                        model_offset: [0.0; 3],
                        bound_transform: mesh.bound_transform,
                        positions: mesh.positions.clone(),
                        normals: mesh.normals.clone(),
                        visible: true,
                    }
                };
                pose.bound_transform = mesh_transform(mesh, hierarchy, &transforms);
                Ok(pose)
            })
            .collect::<Result<Vec<_>, Error>>()?;
        Ok((poses, hierarchy.bone_transforms(&transforms)))
    }

    fn pose_meshes(
        &self,
        transformed: Option<&(Vec<Transform>, Vec<bool>)>,
    ) -> Result<Vec<MeshPose>, Error> {
        let hierarchy = self.hierarchy.as_ref();
        self.meshes
            .iter()
            .map(|mesh| {
                let mut pose = match (&mesh.deformation, transformed) {
                    (Some(deformation), Some((transforms, visibility))) => {
                        deformation.pose(transforms, visibility)?
                    }
                    _ => MeshPose {
                        rigid_transform: None,
                        model_offset: [0.0; 3],
                        bound_transform: mesh.bound_transform,
                        positions: mesh.positions.clone(),
                        normals: mesh.normals.clone(),
                        visible: true,
                    },
                };
                if let (Some(hierarchy), Some((transforms, _))) = (hierarchy, transformed) {
                    pose.bound_transform = mesh_transform(mesh, hierarchy, transforms);
                }
                Ok(pose)
            })
            .collect()
    }

    /// Native hide/show propagation visits ancestors, excluding the child's own pivot.
    #[must_use]
    pub fn bone_is_descendant(&self, child: &str, ancestor: &str) -> bool {
        let Some(hierarchy) = &self.hierarchy else {
            return false;
        };
        let Some(mut child) = hierarchy
            .pivots
            .iter()
            .position(|pivot| pivot.name.eq_ignore_ascii_case(child))
        else {
            return false;
        };
        let Some(ancestor) = hierarchy
            .pivots
            .iter()
            .position(|pivot| pivot.name.eq_ignore_ascii_case(ancestor))
        else {
            return false;
        };
        while child != 0 {
            let Some(parent) = hierarchy.pivots[child].parent else {
                break;
            };
            if parent == ancestor {
                return true;
            }
            child = parent;
        }
        false
    }

    /// Source pristine hierarchy position used by drawable docking bones.
    #[must_use]
    pub fn bone_position(&self, name: &str) -> Option<[f32; 3]> {
        self.pristine_transform(name)
            .map(|transform| transform.position)
    }

    /// Native pristine basis columns, before the object's world transform.
    #[must_use]
    pub fn bone_axes(&self, name: &str) -> Option<[[f32; 3]; 3]> {
        self.pristine_transform(name)
            .map(|transform| transform.axes)
    }

    fn pristine_transform(&self, name: &str) -> Option<Transform> {
        let hierarchy = self.hierarchy.as_ref()?;
        let index = hierarchy
            .pivots
            .iter()
            .position(|pivot| pivot.name.eq_ignore_ascii_case(name))?;
        let value = super::base_bound_transform(index, &hierarchy.pivots).ok()?;
        let transform = Transform {
            axes: [value[0], value[1], value[2]],
            position: value[3],
        };
        Some(transform)
    }

    /// Native manual `DOUBLE_ANIM` pose: explicit clip frames and blend percentage.
    /// No gameplay transition or clock progression is implied by this library API.
    /// # Errors
    /// Rejects nonfinite/out-of-range frames, unresolved clips and invalid bones.
    pub fn blend_pose(
        &self,
        first: (&Clip, f32),
        second: (&Clip, f32),
        percentage: f32,
    ) -> Result<Vec<MeshPose>, Error> {
        validate_frame(Some(first.0), first.1)?;
        validate_frame(Some(second.0), second.1)?;
        if !percentage.is_finite() {
            return Err(Error::NonFinite);
        }
        let Some(hierarchy) = &self.hierarchy else {
            return self.pose_meshes(None);
        };
        let pose = hierarchy.evaluate(&Motion::Blend(first, second, percentage), &[])?;
        self.pose_meshes(Some(&pose))
    }

    /// Evaluates original animation deltas after the base hierarchy transforms.
    /// Returned meshes retain the same order and vertex indices as this model.
    /// # Errors
    /// Rejects nonfinite/out-of-range frames, unresolved hierarchies and invalid
    /// bone references. Playback mode and frame advancement belong to the caller.
    pub fn pose(&self, clip: &Clip, frame: f32) -> Result<Vec<MeshPose>, Error> {
        // MeshClass inherits RenderObjClass::Set_Animation's no-op. HLOD models
        // evaluate the same hierarchy path used by controlled animation.
        self.controlled_pose(Some(clip), frame, &[])
    }
}

fn validate_frame(clip: Option<&Clip>, frame: f32) -> Result<(), Error> {
    if !frame.is_finite()
        || frame < 0.0
        || clip.is_some_and(|clip| frame >= f32::from(clip.frame_count))
    {
        return Err(Error::InvalidChunk("animation sample frame"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    mod native_matrices;
    use super::{Clip, Deformation, Error, Hierarchy, Mesh, MeshPose, Model, Pivot, Transform};
    use crate::w3d::Bounds;

    // Independent pre-specialization traversal: resolve the bone per vertex,
    // perform the original scalar operations, then validate the whole result.
    fn reference_vertex_pose(
        data: &Deformation,
        transforms: &[Transform],
        visible: &[bool],
    ) -> Result<MeshPose, Error> {
        let mut positions = Vec::new();
        let mut normals = data.normals.as_ref().map(|_| Vec::new());
        for (index, point) in data.positions.iter().enumerate() {
            let bone = data.rigid.unwrap_or_else(|| data.bones[index]);
            let transform = transforms
                .get(bone)
                .ok_or(Error::InvalidChunk("animation skin bone missing"))?;
            let vector = |value: [f32; 3]| {
                std::array::from_fn(|axis| {
                    let x = transform.axes[0][axis] * value[0];
                    let y = transform.axes[1][axis] * value[1];
                    let z = transform.axes[2][axis] * value[2];
                    x + y + z
                })
            };
            let rotated = vector(*point);
            positions.push(std::array::from_fn(|axis| {
                rotated[axis] + transform.position[axis]
            }));
            if let Some(normal) = data.normals.as_ref().and_then(|normals| normals.get(index)) {
                normals.as_mut().unwrap().push(vector(*normal));
            }
        }
        if positions
            .iter()
            .flatten()
            .chain(normals.iter().flatten().flatten())
            .any(|value| !value.is_finite())
        {
            return Err(Error::NonFinite);
        }
        Ok(MeshPose {
            rigid_transform: None,
            model_offset: [0.0; 3],
            bound_transform: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0; 3]],
            positions,
            normals,
            visible: data.rigid.is_none_or(|bone| visible[bone]),
        })
    }

    fn same_vertex_pose(data: &Deformation, transforms: &[Transform], visible: &[bool]) {
        match (
            reference_vertex_pose(data, transforms, visible),
            data.pose(transforms, visible),
        ) {
            (Ok(expected), Ok(actual)) => {
                assert!(
                    actual
                        .positions
                        .iter()
                        .map(|point| point.map(f32::to_bits))
                        .eq(expected
                            .positions
                            .iter()
                            .map(|point| point.map(f32::to_bits)))
                );
                assert_eq!(
                    actual.normals.as_ref().map(|normals| normals
                        .iter()
                        .map(|normal| normal.map(f32::to_bits))
                        .collect::<Vec<_>>()),
                    expected.normals.as_ref().map(|normals| normals
                        .iter()
                        .map(|normal| normal.map(f32::to_bits))
                        .collect::<Vec<_>>())
                );
                assert_eq!(
                    actual.bound_transform.map(|row| row.map(f32::to_bits)),
                    expected.bound_transform.map(|row| row.map(f32::to_bits))
                );
                assert_eq!(actual.visible, expected.visible);
            }
            (Err(Error::NonFinite), Err(Error::NonFinite)) => {}
            (Err(Error::InvalidChunk(expected)), Err(Error::InvalidChunk(actual))) => {
                assert_eq!(actual, expected);
            }
            _ => panic!("pose differs from original vertex traversal"),
        }
    }

    #[test]
    fn skin_direct_influences_preserve_scalar_bits_and_error_semantics() {
        let transforms = [
            Transform::identity(),
            Transform {
                axes: [[2.0, 0.5, -0.0], [-3.0, 1.0, 0.0], [0.0, -0.0, 0.25]],
                position: [10.0, -20.0, 30.0],
            },
        ];
        for normals in [
            None,
            Some(vec![[0.0, -0.0, 1.0]; 3]),
            Some(vec![[1.0, 2.0, -4.0]; 2]),
            Some(vec![[1.0, 2.0, -4.0], [0.0; 3], [1.0; 3], [f32::NAN; 3]]),
        ] {
            let mut data = Deformation {
                positions: vec![[0.0, -0.0, 0.0], [1.0, 2.0, -4.0], [-0.0, 0.25, -0.5]].into(),
                normals: normals.map(std::sync::Arc::from),
                bones: vec![1, 0, 1],
                rigid: None,
            };
            same_vertex_pose(&data, &transforms, &[false; 2]);
            data.bones[2] = 2;
            same_vertex_pose(&data, &transforms, &[true; 2]);
            data.bones[2] = 1;
            std::sync::Arc::make_mut(&mut data.positions)[1][0] = f32::INFINITY;
            same_vertex_pose(&data, &transforms, &[true; 2]);
        }
        let empty = Deformation {
            positions: Vec::new().into(),
            normals: Some(vec![[f32::NAN; 3]].into()),
            bones: Vec::new(),
            rigid: None,
        };
        same_vertex_pose(&empty, &[], &[]);
    }

    #[test]
    fn rigid_single_bone_matches_original_scalar_pose_bits_and_visibility() {
        let transforms = [
            Transform::identity(),
            Transform {
                axes: [[0.0, 2.0, -0.0], [-3.0, 0.0, 0.0], [0.0, -0.0, 0.5]],
                position: [10.0, -20.0, 30.0],
            },
        ];
        for bone in [0, 1] {
            for shown in [false, true] {
                for normals in [
                    None,
                    Some(vec![[0.0, -0.0, 1.0]; 3]),
                    Some(vec![[1.0, 2.0, -4.0]; 2]),
                ] {
                    let data = Deformation {
                        positions: vec![[0.0, -0.0, 0.0], [1.0, 2.0, -4.0], [-0.0, 0.25, -0.5]]
                            .into(),
                        normals: normals.map(std::sync::Arc::from),
                        bones: Vec::new(),
                        rigid: Some(bone),
                    };
                    same_vertex_pose(&data, &transforms, &[shown; 2]);
                }
            }
        }
    }

    #[test]
    fn rigid_specialization_retains_missing_bone_nonfinite_and_empty_behavior() {
        let mut data = Deformation {
            positions: vec![[1.0; 3]].into(),
            normals: None,
            bones: Vec::new(),
            rigid: Some(0),
        };
        same_vertex_pose(&data, &[], &[true]);
        assert!(matches!(
            data.pose(&[], &[true]),
            Err(Error::InvalidChunk("animation skin bone missing"))
        ));
        for point in [[f32::NAN, 0.0, 0.0], [f32::INFINITY, 1.0, 1.0]] {
            std::sync::Arc::make_mut(&mut data.positions)[0] = point;
            same_vertex_pose(&data, &[Transform::identity()], &[false]);
            assert!(matches!(
                data.pose(&[Transform::identity()], &[false]),
                Err(Error::NonFinite)
            ));
        }
        data.positions = vec![[1.0; 3]].into();
        data.normals = Some(vec![[f32::INFINITY; 3]].into());
        same_vertex_pose(&data, &[Transform::identity()], &[true]);
        data.normals = Some(vec![[1.0; 3], [f32::NAN; 3]].into());
        same_vertex_pose(&data, &[Transform::identity()], &[true]);
        data.positions = std::sync::Arc::from([]);
        same_vertex_pose(&data, &[], &[false]);
    }

    fn chunk(id: u32, body: &[u8]) -> Vec<u8> {
        let mut bytes = id.to_le_bytes().to_vec();
        let size = u32::try_from(body.len()).unwrap()
            | if matches!(id, 0x100 | 0x200) {
                0x8000_0000
            } else {
                0
            };
        bytes.extend(size.to_le_bytes());
        bytes.extend(body);
        bytes
    }

    fn animated_fixture() -> (Model, Clip) {
        let mut header = [0; 44];
        header[..4].copy_from_slice(&0x0004_0001_u32.to_le_bytes());
        header[4..8].copy_from_slice(b"MOVE");
        header[20..23].copy_from_slice(b"RIG");
        header[36..40].copy_from_slice(&2_u32.to_le_bytes());
        header[40..].copy_from_slice(&30_u32.to_le_bytes());
        let mut channel = Vec::new();
        for value in [0_u16, 1, 1, 0, 1, 0] {
            channel.extend(value.to_le_bytes());
        }
        for value in [0_f32, 2.0] {
            channel.extend(value.to_le_bytes());
        }
        let mut body = chunk(0x201, &header);
        body.extend(chunk(0x202, &channel));
        let clip = Clip::parse(&chunk(0x200, &body)).unwrap();
        let mut mesh = Mesh {
            name: "RIG.MESH".into(),
            bone_name: Some("BONE".into()),
            attributes: 0,
            sort_level: 0,
            subobject_order: 0,
            bounds: crate::w3d::Bounds {
                min: [0.0; 3],
                max: [0.0; 3],
            },
            sphere_center: [0.0; 3],
            sphere_radius: 1.0,
            bound_transform: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0; 3]],
            positions: vec![[1.0, 0.0, 0.0]],
            normals: Some(vec![[1.0, 0.0, 0.0]]),
            indices: Vec::new(),
            materials: None,
            deformation: None,
        };
        mesh.deformation = Some(Deformation::rigid(&mesh, 1));
        let model = Model {
            hlod: true,
            emitter: None,
            shadow_lod: None,
            scene_sphere: None,
            scene_bounds: crate::w3d::Bounds {
                min: [0.0; 3],
                max: [0.0; 3],
            },
            meshes: vec![mesh],
            bone_names: vec!["ROOT".into(), "BONE".into()],
            bounds: Bounds {
                min: [0.0; 3],
                max: [1.0; 3],
            },
            hierarchy: Some(Hierarchy::new(
                "RIG".into(),
                vec![
                    Pivot {
                        name: "ROOT".into(),
                        parent: None,
                        translation: [99.0; 3],
                        rotation: [0.0, 0.0, 0.0, 1.0],
                    },
                    Pivot {
                        name: "BONE".into(),
                        parent: Some(0),
                        translation: [1.0, 0.0, 0.0],
                        rotation: [
                            0.0,
                            0.0,
                            std::f32::consts::FRAC_1_SQRT_2,
                            std::f32::consts::FRAC_1_SQRT_2,
                        ],
                    },
                ],
            )),
        };
        (model, clip)
    }

    #[test]
    fn subobject_visibility_follows_strict_descendants_and_ordered_overrides() {
        let (mut model, _) = animated_fixture();
        for (name, parent) in [("TURRET", 1), ("BARREL", 2), ("SIBLING", 0)] {
            model.hierarchy.as_mut().unwrap().pivots.push(Pivot {
                name: name.into(),
                parent: Some(parent),
                translation: [0.0; 3],
                rotation: [0.0, 0.0, 0.0, 1.0],
            });
            model.bone_names.push(name.into());
        }
        for (name, bone) in [
            ("TURRET", "TURRET"),
            ("BARREL", "BARREL"),
            ("SIBLING", "SIBLING"),
            ("PEER", "BONE"),
            ("ROOT", "ROOT"),
        ] {
            model.meshes.push(Mesh {
                name: format!("RIG.{name}"),
                bone_name: Some(bone.into()),
                attributes: 0x2000,
                sort_level: 0,
                subobject_order: 0,
                bounds: crate::w3d::Bounds {
                    min: [0.0; 3],
                    max: [0.0; 3],
                },
                sphere_center: [0.0; 3],
                sphere_radius: 1.0,
                bound_transform: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0; 3]],
                positions: Vec::new(),
                normals: None,
                indices: Vec::new(),
                materials: None,
                deformation: None,
            });
        }
        let hidden = |model: &Model| {
            model
                .meshes
                .iter()
                .map(|mesh| mesh.attributes & 0x1000 != 0)
                .collect::<Vec<_>>()
        };
        model.set_subobject_hidden("mesh", true);
        assert_eq!(hidden(&model), [true, true, true, false, false, false]);
        model.set_subobject_hidden("rig.turret", false);
        assert_eq!(hidden(&model), [true, false, false, false, false, false]);
        model.set_subobject_hidden("MISSING", true);
        assert_eq!(hidden(&model), [true, false, false, false, false, false]);
        model.set_subobject_hidden("root", true);
        assert_eq!(hidden(&model), [true; 6]);
        model.set_subobject_hidden("ROOT", false);
        assert_eq!(hidden(&model), [false; 6]);
        assert!(
            model.meshes[1..]
                .iter()
                .all(|mesh| mesh.attributes == 0x2000)
        );
        model.hierarchy = None;
        model.set_subobject_hidden("mesh", true);
        assert_eq!(hidden(&model), [true, false, false, false, false, false]);
    }

    fn container(id: u32, body: &[u8]) -> Vec<u8> {
        let mut data = chunk(id, body);
        data[7] |= 0x80;
        data
    }

    #[test]
    fn adaptive_original_packet_decodes_through_rigid_hierarchy_pose() {
        let (model, raw) = animated_fixture();
        let mut header = [0_u8; 44];
        header[..4].copy_from_slice(&1_u32.to_le_bytes());
        header[4..8].copy_from_slice(b"MOVE");
        header[20..23].copy_from_slice(b"RIG");
        header[36..40].copy_from_slice(&2_u32.to_le_bytes());
        header[40..42].copy_from_slice(&30_u16.to_le_bytes());
        header[42..44].copy_from_slice(&1_u16.to_le_bytes());
        let mut channel = 2_u32.to_le_bytes().to_vec();
        channel.extend(1_u16.to_le_bytes());
        channel.extend([1, 0]);
        channel.extend(1.0_f32.to_le_bytes());
        channel.extend(0.0_f32.to_le_bytes());
        channel.extend([8, 2, 0, 0, 0, 0, 0, 0, 0]);
        let mut body = chunk(0x281, &header);
        body.extend(chunk(0x282, &channel));
        let adaptive = Clip::parse(&container(0x280, &body)).unwrap();
        for frame in [0.0, 0.25, 0.5, 1.0] {
            let actual = model.pose(&adaptive, frame).unwrap();
            let expected = model.pose(&raw, frame).unwrap();
            assert_eq!(actual[0].positions, expected[0].positions);
            assert_eq!(actual[0].normals, expected[0].normals);
            assert_eq!(actual[0].visible, expected[0].visible);
        }
        channel.pop();
        let mut malformed = chunk(0x281, &header);
        malformed.extend(chunk(0x282, &channel));
        assert!(Clip::parse(&container(0x280, &malformed)).is_err());
    }

    #[test]
    fn morph_serialized_routing_fractional_rate_and_pose_keys_reach_original_geometry() {
        let (model, raw) = animated_fixture();
        let mut alternate = raw.clone();
        alternate.name = "RIG.OTHER".into();
        let mut header = [0_u8; 48];
        // HMorphAnimClass ignores Version entirely (Save_W3D never initializes it).
        header[..4].copy_from_slice(&0xdead_beef_u32.to_le_bytes());
        header[4..9].copy_from_slice(b"MORPH");
        header[20..23].copy_from_slice(b"RIG");
        header[36..40].copy_from_slice(&7_u32.to_le_bytes());
        header[40..44].copy_from_slice(&29.5_f32.to_le_bytes());
        header[44..48].copy_from_slice(&2_u32.to_le_bytes());
        let mut body = chunk(0x2c1, &header);
        for (name, keys) in [("RIG.MOVE", [0_u32, 0, 6, 0]), ("RIG.OTHER", [0, 1, 6, 0])] {
            let mut channel = chunk(0x2c3, &[name.as_bytes(), &[0]].concat());
            channel.extend(chunk(
                0x2c4,
                &keys
                    .into_iter()
                    .flat_map(u32::to_le_bytes)
                    .collect::<Vec<_>>(),
            ));
            body.extend(container(0x2c2, &channel));
        }
        body.extend(chunk(
            0x2c5,
            &[0_u32, 1]
                .into_iter()
                .flat_map(u32::to_le_bytes)
                .collect::<Vec<_>>(),
        ));
        let mut morph = Clip::parse(&container(0x2c0, &body)).unwrap();
        assert_eq!(morph.frame_rate.to_bits(), 29.5_f32.to_bits());
        assert!(model.pose(&morph, 3.0).is_err());
        morph.bind_hierarchy(&animation_hierarchy(2)).unwrap();
        morph
            .bind_morph_poses(vec![raw.clone(), alternate])
            .unwrap();
        for (frame, pose) in [(0.0, 1.0), (1.5, 0.75), (3.0, 0.5), (6.0, 0.0)] {
            let actual = model.pose(&morph, frame).unwrap();
            let expected = model.pose(&raw, pose).unwrap();
            assert_eq!(actual[0].positions, expected[0].positions);
            assert_eq!(actual[0].normals, expected[0].normals);
            assert!(actual[0].visible);
        }
        // Routing is serialized channel identity, not recomputed from last motion.
        let end = body.len();
        body[end - 4..].copy_from_slice(&2_u32.to_le_bytes());
        assert!(Clip::parse(&container(0x2c0, &body)).is_err());
    }

    fn rotation_clip(rotation: [f32; 4], visible: bool) -> Clip {
        let mut header = [0_u8; 44];
        header[..4].copy_from_slice(&0x40001_u32.to_le_bytes());
        header[4..8].copy_from_slice(b"TURN");
        header[20..23].copy_from_slice(b"RIG");
        header[36..40].copy_from_slice(&1_u32.to_le_bytes());
        header[40..44].copy_from_slice(&30_u32.to_le_bytes());
        let mut channel = [0_u16, 0, 4, 6, 1, 0]
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        channel.extend(rotation.into_iter().flat_map(f32::to_le_bytes));
        let mut visibility = [0_u16, 0, 0, 1]
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        visibility.extend([0, u8::from(visible)]);
        let mut body = chunk(0x201, &header);
        body.extend(chunk(0x202, &channel));
        body.extend(chunk(0x203, &visibility));
        Clip::parse(&container(0x200, &body)).unwrap()
    }

    #[test]
    fn native_two_clip_rotation_blend_ors_authored_visibility_before_skinning() {
        let (model, _) = animated_fixture();
        let hidden = rotation_clip([0.0, 0.0, 0.0, 1.0], false);
        let shown = rotation_clip([0.0, 0.0, 1.0, 0.0], true);
        assert!(!model.pose(&hidden, 0.0).unwrap()[0].visible);
        let blend = model
            .blend_pose((&hidden, 0.0), (&shown, 0.0), 0.5)
            .unwrap();
        assert!(blend[0].visible);
        for value in blend[0].positions[0] {
            assert!(value.abs() < 0.000_01);
        }
        let both_hidden = model
            .blend_pose((&hidden, 0.0), (&hidden, 0.0), 0.5)
            .unwrap();
        assert!(!both_hidden[0].visible);
    }

    #[test]
    fn native_manual_two_clip_blend_uses_weighted_deltas_before_base_pivot() {
        let (model, clip) = animated_fixture();
        for ratio in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let blend = model.blend_pose((&clip, 0.0), (&clip, 1.0), ratio).unwrap();
            let expected = model.pose(&clip, ratio).unwrap();
            assert_eq!(blend[0].positions, expected[0].positions);
            assert_eq!(blend[0].normals, expected[0].normals);
        }
        assert!(model.blend_pose((&clip, 0.0), (&clip, 2.0), 0.5).is_err());
    }

    #[test]
    fn animated_translation_is_post_multiplied_after_base_rotation() {
        let (model, clip) = animated_fixture();
        let posed = model.pose(&clip, 0.5).unwrap();
        for (actual, expected) in posed[0].positions[0].into_iter().zip([1.0, 2.0, 0.0]) {
            assert!((actual - expected).abs() < 0.000_01);
        }
        let normal = posed[0].normals.as_ref().unwrap()[0];
        for (actual, expected) in normal.into_iter().zip([0.0, 1.0, 0.0]) {
            assert!((actual - expected).abs() < 0.000_01);
        }
        assert!(model.pose(&clip, 2.0).is_err());
    }

    #[test]
    fn rigid_render_pose_retains_local_vertices_and_exact_captured_affine() {
        let (model, clip) = animated_fixture();
        let control = super::BoneControl {
            name: "BONE".into(),
            axes: [[1.0, 0.0, 0.0], [0.5, 2.0, 0.0], [0.0, 0.0, 3.0]],
            translation: [-0.5, 0.0, 2.0],
        };
        let (poses, bones) = model
            .controlled_render_pose_and_bones(Some(&clip), 0.5, &[control], &[true])
            .unwrap();
        let matrix = poses[0].rigid_transform.unwrap();
        let expected = [
            [0.0, 1.0, 0.0],
            [-2.0, 0.5, 0.0],
            [0.0, 0.0, 3.0],
            [1.0, 0.5, 2.0],
        ];
        for (actual, expected) in matrix
            .into_iter()
            .flatten()
            .zip(expected.into_iter().flatten())
        {
            assert!((actual - expected).abs() < 0.000_001);
        }
        assert!(poses[0].positions.is_empty());
        assert!(poses[0].normals.is_none());
        let local = model.meshes[0].rigid_geometry().unwrap();
        assert_eq!(local.positions, [[1.0, 0.0, 0.0]]);
        assert_eq!(local.normals.unwrap(), [[1.0, 0.0, 0.0]]);
        assert_eq!(
            bones[0].translation.map(f32::to_bits),
            matrix[3].map(f32::to_bits)
        );
        let shared = model.meshes[0].shared_rigid_geometry().unwrap();
        let source = model.meshes[0].deformation.as_ref().unwrap();
        assert!(std::sync::Arc::ptr_eq(&shared.positions, &source.positions));
        assert!(std::sync::Arc::ptr_eq(
            shared.normals.as_ref().unwrap(),
            source.normals.as_ref().unwrap()
        ));
        let retained = shared.clone();
        assert!(std::sync::Arc::ptr_eq(
            &shared.positions,
            &retained.positions
        ));
        drop(model);
        assert_eq!(
            retained.positions[0].map(f32::to_bits),
            [1.0_f32, 0.0, 0.0].map(f32::to_bits)
        );
    }

    #[test]
    fn rigid_selection_keeps_cpu_fallback_and_rejects_skin_selection() {
        let (mut model, clip) = animated_fixture();
        let expected = model.controlled_pose(Some(&clip), 0.5, &[]).unwrap();
        let (poses, _) = model
            .controlled_render_pose_and_bones(Some(&clip), 0.5, &[], &[false])
            .unwrap();
        assert!(poses[0].rigid_transform.is_none());
        assert_eq!(poses[0].positions, expected[0].positions);
        assert_eq!(poses[0].normals, expected[0].normals);
        assert_eq!(poses[0].bound_transform, expected[0].bound_transform);
        let deformation = model.meshes[0].deformation.as_mut().unwrap();
        deformation.rigid = None;
        deformation.bones = vec![1];
        assert!(model.meshes[0].rigid_geometry().is_none());
        assert!(
            model
                .controlled_render_pose_and_bones(Some(&clip), 0.5, &[], &[true])
                .is_err()
        );
        let (skin, _) = model
            .controlled_render_pose_and_bones(Some(&clip), 0.5, &[], &[false])
            .unwrap();
        assert_eq!(skin[0].positions, expected[0].positions);
        assert!(
            model
                .controlled_render_pose_and_bones(Some(&clip), 0.5, &[], &[])
                .is_err()
        );
    }

    #[test]
    fn animated_weapon_bone_follows_pose_instead_of_pristine_attachment() {
        let (model, clip) = animated_fixture();
        let pristine = model
            .posed_bone_position("BONE", None, 0.0)
            .unwrap()
            .unwrap();
        let animated = model
            .posed_bone_position("bone", Some(&clip), 0.5)
            .unwrap()
            .unwrap();
        for (actual, expected) in pristine.into_iter().zip([1.0, 0.0, 0.0]) {
            assert!((actual - expected).abs() < 0.000_01);
        }
        for (actual, expected) in animated.into_iter().zip([1.0, 1.0, 0.0]) {
            assert!((actual - expected).abs() < 0.000_01);
        }
        assert!(
            model
                .posed_bone_position("missing", Some(&clip), 0.5)
                .unwrap()
                .is_none()
        );
        assert!(model.posed_bone_position("BONE", Some(&clip), 2.0).is_err());
    }

    #[test]
    fn logical_bone_matrix_keeps_animated_basis_and_translation() {
        let (model, clip) = animated_fixture();
        let matrix = model
            .posed_bone_matrix("BONE", Some(&clip), 0.5)
            .unwrap()
            .unwrap();
        // The authored quarter-turn sends local +X to +Y; animation translates
        // on that rotated axis. Returning just position or transposed axes fails.
        let expected = [
            [0.0, -1.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0, 0.0],
        ];
        for (actual, expected) in matrix
            .into_iter()
            .flatten()
            .zip(expected.into_iter().flatten())
        {
            assert!((actual - expected).abs() < 0.00001);
        }
        let mesh = &model.pose(&clip, 0.5).unwrap()[0];
        let origin = matrix.map(|row| row[3]);
        let point = std::array::from_fn::<_, 3, _>(|axis| origin[axis] + matrix[axis][0]);
        assert_eq!(point.map(f32::to_bits), mesh.positions[0].map(f32::to_bits));
    }

    #[test]
    fn current_effect_bones_preserve_animated_translation_and_captured_axes() {
        let (model, clip) = animated_fixture();
        let controls = [super::BoneControl {
            name: "BONE".into(),
            translation: [0.0, 0.0, 2.0],
            axes: [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        }];
        let bones = model.controlled_bones(Some(&clip), 0.5, &controls).unwrap();
        assert_eq!(bones.len(), 1);
        assert_eq!(bones[0].name, "BONE");
        for (actual, expected) in bones[0].translation.into_iter().zip([1.0, 1.0, 2.0]) {
            assert!((actual - expected).abs() < 0.000_01);
        }
        for (actual, expected) in bones[0].axes[0].into_iter().zip([-1.0, 0.0, 0.0]) {
            assert!((actual - expected).abs() < 0.000_01);
        }
    }

    #[test]
    fn captured_turret_rotation_follows_base_and_animation_then_recoil_translation() {
        let (mut model, clip) = animated_fixture();
        let child = Pivot {
            name: "BARREL".into(),
            parent: Some(1),
            translation: [2.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
        };
        model.hierarchy.as_mut().unwrap().pivots.push(child);
        model.bone_names.push("BARREL".into());
        let controls = [
            super::BoneControl {
                name: "BONE".into(),
                axes: [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
                translation: [0.0; 3],
            },
            super::BoneControl {
                name: "BARREL".into(),
                axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                translation: [-0.5, 0.0, 0.0],
            },
        ];
        // Base BONE is +90 degrees; captured +90 is post-multiplied.
        // Its animated translation remains [1,1,0]; the barrel moves along -X.
        let point = model
            .controlled_bone_position("BARREL", Some(&clip), 0.5, &controls)
            .unwrap()
            .unwrap();
        for (actual, expected) in point.into_iter().zip([-0.5, 1.0, 0.0]) {
            assert!((actual - expected).abs() < 0.000_001);
        }
        let (pose, bones) = model
            .controlled_pose_and_bones(Some(&clip), 0.5, &controls)
            .unwrap();
        let barrel = bones.iter().find(|bone| bone.name == "BARREL").unwrap();
        assert_eq!(
            barrel.translation.map(f32::to_bits),
            point.map(f32::to_bits)
        );
        for (actual, expected) in pose[0].positions[0].into_iter().zip([0.0, 1.0, 0.0]) {
            assert!((actual - expected).abs() < 0.000_001);
        }
        let normal = pose[0].normals.as_ref().unwrap()[0];
        assert!((normal[0] + 1.0).abs() < 0.000_001);
        assert!(normal[1].abs() < 0.000_001);
        let idle = model.controlled_pose(None, 0.0, &[]).unwrap();
        assert!((idle[0].positions[0][0] - 1.0).abs() < 0.000_001);
        assert!((idle[0].positions[0][1] - 1.0).abs() < 0.000_001);
    }

    #[test]
    fn later_weapon_slot_capture_replaces_shared_bone_instead_of_accumulating() {
        let (model, _) = animated_fixture();
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let controls = [
            super::BoneControl {
                name: "BONE".into(),
                axes,
                translation: [-2.0, 0.0, 0.0],
            },
            super::BoneControl {
                name: "bone".into(),
                axes,
                translation: [0.0; 3],
            },
        ];
        let fired = model
            .controlled_bone_position("BONE", None, 0.0, &controls[..1])
            .unwrap()
            .unwrap();
        let rest = model.bone_position("BONE").unwrap();
        assert!((fired[1] - rest[1]).abs() > 1.9);
        let final_capture = model
            .controlled_bone_position("BONE", None, 0.0, &controls)
            .unwrap()
            .unwrap();
        assert_eq!(final_capture.map(f32::to_bits), rest.map(f32::to_bits));
    }

    fn animation_hierarchy(count: u16) -> Vec<u8> {
        let mut header = [0; 36];
        header[4..7].copy_from_slice(b"RIG");
        header[20..24].copy_from_slice(&u32::from(count).to_le_bytes());
        let mut body = chunk(0x101, &header);
        let mut pivots = Vec::new();
        for index in 0..count {
            let mut pivot = [0; 60];
            let parent = if index == 0 { u32::MAX } else { 0 };
            pivot[16..20].copy_from_slice(&parent.to_le_bytes());
            pivot[56..60].copy_from_slice(&1.0_f32.to_le_bytes());
            pivots.extend(pivot);
        }
        body.extend(chunk(0x102, &pivots));
        chunk(0x100, &body)
    }

    #[test]
    fn different_named_model_uses_animation_pivot_indices_and_declared_count() {
        let (mut model, mut clip) = animated_fixture();
        model.hierarchy.as_mut().unwrap().name = "DAMAGED".into();
        assert!(model.pose(&clip, 0.5).is_err());
        clip.bind_hierarchy(&animation_hierarchy(2)).unwrap();
        let posed = model.pose(&clip, 0.5).unwrap();
        assert!((posed[0].positions[0][1] - 2.0).abs() < 0.000_01);
        // HRawAnim ignores channels outside the declared animation hierarchy;
        // HTree leaves additional drawable pivots at their base transforms.
        clip.bind_hierarchy(&animation_hierarchy(1)).unwrap();
        let posed = model.pose(&clip, 0.5).unwrap();
        assert!((posed[0].positions[0][1] - 1.0).abs() < 0.000_01);
    }
}
