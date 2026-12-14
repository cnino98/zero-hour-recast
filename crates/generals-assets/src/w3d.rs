//! Bounded W3D geometry, materials, hierarchy and raw/timecoded-animation loading.
//!
//! Mesh positions and normals are returned in the model's original Z-up frame.
//! Single-bone skin vertices initially use the hierarchy's base pose.
//! `Model::pose` evaluates raw translation/quaternion and visibility channels.
//! The first HLOD array supplies the mesh bindings.
//!
//! Skinning follows `MeshGeometryClass::read_vertex_influences` and
//! `get_deformed_vertices` in `SuperHackers` 2bfaea60, GeneralsMD/Code/Libraries/
//! Source/WWVegas/WW3D2/meshgeometry.cpp. Source copyright Electronic Arts
//! Inc. 2025, GPL-3.0-or-later. Raw, timecoded, adaptive and morph clips are supported.

use std::fmt;

mod adaptive;
pub mod animation;
mod animation_load;
mod chunk_ids;
mod compressed;
pub mod emitter;
mod load;
pub mod material;
mod morph;
mod pose;
mod public_bones;
mod scene_bounds;
pub use load::read_asset;
pub use pose::{BoneControl, Deformation, Hierarchy, MeshPose, RigidGeometry, SharedRigidGeometry};

const MAX_FILE_BYTES: usize = 64 * 1024 * 1024;
const MAX_MESHES: usize = 2048;
const MAX_VERTICES: usize = 1_000_000;
const MAX_TRIANGLES: usize = 2_000_000;
const MAX_PIVOTS: usize = 4096;
const MAX_PARENT_DEPTH: usize = 128;
const CHUNK_HEADER_BYTES: usize = 8;
const CONTAINER_FLAG: u32 = 0x8000_0000;
// W3D_MESH_FLAG_SKIN (obsolete flag) and W3D_MESH_FLAG_HIDDEN.
const OBSOLETE_MESH_FLAG_SKIN: u32 = 2;
pub const MESH_FLAG_HIDDEN: u32 = 0x1000;
pub const GEOMETRY_TYPE_MASK: u32 = 0x00ff_0000;
pub const GEOMETRY_TYPE_SKIN: u32 = 0x0002_0000;

// Packed W3dMeshHeader3Struct, W3dTriangleStruct and W3dPivotStruct sizes.
const MESH_HEADER3_BYTES: usize = 116;
const TRIANGLE_RECORD_BYTES: usize = 32;
const PIVOT_RECORD_BYTES: usize = 60;
const HIERARCHY_HEADER_BYTES: usize = 36;
const HLOD_HEADER_BYTES: usize = 40;
const HLOD_SUB_OBJECT_BYTES: usize = 36;
const BOX_RECORD_BYTES: usize = 68;
const NULL_OBJECT_RECORD_BYTES: usize = 48;
// Serialized W3dMeshHeader3Struct field byte offsets.
const MESH_TRIANGLE_COUNT_OFFSET: usize = 40;
const MESH_VERTEX_COUNT_OFFSET: usize = 44;
const MESH_SORT_LEVEL_OFFSET: usize = 56;
const MESH_AABB_MIN_OFFSET: usize = 76;
const MESH_AABB_MAX_OFFSET: usize = 88;
const MESH_SPHERE_CENTER_OFFSET: usize = 100;
const MESH_SPHERE_RADIUS_OFFSET: usize = 112;

/// A model's axis-aligned bounds in its original coordinate frame.
#[derive(Clone)]
pub struct Bounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

/// A static mesh after applying its base-pose pivot chain.
pub struct Mesh {
    /// Qualified W3D name, such as `AVCRUSADER.CHASSIS`.
    pub name: String,
    /// Named hierarchy pivot to which this HLOD subobject is attached.
    pub bone_name: Option<String>,
    /// Original W3D attributes, including hidden and two-sided flags.
    pub attributes: u32,
    pub sort_level: i32,
    pub subobject_order: usize,
    /// Authored object-space volumes, before the HLOD attachment transform.
    pub bounds: Bounds,
    pub sphere_center: [f32; 3],
    pub sphere_radius: f32,
    /// HLOD attachment axes and translation in the original Z-up frame.
    pub bound_transform: [[f32; 3]; 4],
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub normals: Option<Vec<[f32; 3]>>,
    pub materials: Option<material::Materials>,
    /// Original model-space geometry and its rigid/skin bone bindings.
    pub deformation: Option<Deformation>,
}

/// Native object-space sphere before the placed model's authored scale.
pub struct Sphere {
    pub center: [f32; 3],
    pub radius: f32,
}

/// Static geometry from a W3D file.
pub struct Model {
    /// Actual HLOD prototype (`W3D_CHUNK_HLOD`), not merely an `HTree`.
    pub hlod: bool,
    /// A real standalone WW3D emitter prototype, distinct from empty/NULL geometry.
    pub emitter: Option<emitter::Definition>,
    /// Exact prototype sphere when every scene subobject's metadata is present.
    /// External/nested object metadata is required by the actual PROP consumer.
    pub scene_sphere: Option<Sphere>,
    /// Original HLOD base-pose header/box union used for scene visibility.
    pub scene_bounds: Bounds,
    pub meshes: Vec<Mesh>,
    /// Separate last HLOD array only when multiple levels were authored.
    pub shadow_lod: Option<Vec<Mesh>>,
    /// Source hierarchy order; index zero is the root, not a weapon attachment.
    pub bone_names: Vec<String>,
    pub bounds: Bounds,
    pub hierarchy: Option<Hierarchy>,
}

/// A malformed or unsupported W3D input.
#[derive(Debug)]
pub enum Error {
    Truncated,
    InvalidChunk(&'static str),
    LimitExceeded(&'static str),
    Unsupported(&'static str),
    NonFinite,
    IndexOutOfBounds { index: u32, vertices: usize },
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => formatter.write_str("truncated W3D data"),
            Self::InvalidChunk(reason) => write!(formatter, "invalid W3D chunk: {reason}"),
            Self::LimitExceeded(kind) => write!(formatter, "W3D {kind} exceeds the parser limit"),
            Self::Unsupported(kind) => write!(formatter, "unsupported W3D {kind}"),
            Self::NonFinite => formatter.write_str("non-finite W3D geometry"),
            Self::IndexOutOfBounds { index, vertices } => {
                write!(
                    formatter,
                    "W3D triangle vertex {index} exceeds {vertices} vertices"
                )
            }
        }
    }
}

impl std::error::Error for Error {}

mod binary;
use binary::{
    Chunks, read_count, read_float, read_name, read_u16, read_u32, read_vector, set_once,
};
mod model;
use model::top_level_chunk;
mod mesh;
use mesh::{apply_bindings, bounds, parse_mesh};
mod hierarchy;
use hierarchy::{
    Pivot, base_bound_transform, hierarchy_header, parse_bindings, parse_hierarchy,
    quaternion_axes, shadow_bindings, transform_vector,
};

#[cfg(test)]
mod tests;
