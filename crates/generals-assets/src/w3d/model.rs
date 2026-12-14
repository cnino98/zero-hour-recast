//! W3D model prototype assembly and HLOD selection.
use super::{
    Bounds, Chunks, Error, HLOD_HEADER_BYTES, Hierarchy, MAX_FILE_BYTES, MAX_MESHES, Mesh, Model,
    Pivot, Sphere, apply_bindings, bounds, chunk_ids, emitter, hierarchy_header, parse_bindings,
    parse_hierarchy, parse_mesh, read_name, scene_bounds, set_once, shadow_bindings,
};

impl Model {
    /// Native built-in `NULL` prototype: no draw geometry, with its own bounds.
    /// `Null3DObjClass` keeps a radius0.1 sphere and box half extents0.1.
    #[must_use]
    pub const fn null() -> Self {
        Self {
            hlod: false,
            emitter: None,
            scene_sphere: Some(Sphere {
                center: [0.0; 3],
                radius: 0.1,
            }),
            scene_bounds: Bounds {
                min: [-0.1; 3],
                max: [0.1; 3],
            },
            meshes: Vec::new(),
            shadow_lod: None,
            bone_names: Vec::new(),
            bounds: Bounds {
                min: [-0.1; 3],
                max: [0.1; 3],
            },
            hierarchy: None,
        }
    }

    /// Native volume-shadow topology: last HLOD array, or standalone meshes.
    #[must_use]
    pub fn shadow_meshes(&self) -> &[Mesh] {
        self.shadow_lod.as_deref().unwrap_or(&self.meshes)
    }

    /// Reads static meshes and the first HLOD's base-pose hierarchy bindings.
    ///
    /// # Errors
    /// Rejects truncated chunks, invalid geometry counts or indices, non-finite
    /// values, malformed or missing hierarchies, and excessive allocations.
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        Self::parse_with_hierarchy(bytes, None)
    }

    /// Returns the HLOD hierarchy name when it is not embedded in this file.
    ///
    /// # Errors
    /// Rejects oversized input and malformed or duplicate hierarchy/HLOD chunks.
    pub fn hierarchy_name(bytes: &[u8]) -> Result<Option<String>, Error> {
        let embedded = top_level_chunk(bytes, chunk_ids::HIERARCHY)?;
        let lod = top_level_chunk(bytes, chunk_ids::HLOD)?;
        let name = lod.map(hlod_hierarchy_name).transpose()?;
        Ok(name.filter(|name| embedded.is_none() && !name.is_empty()))
    }

    fn parse_emitter(data: &[u8]) -> Result<Self, Error> {
        // ParticleEmitterClass::Update_Cached_Bounding_Volumes uses a point;
        // its separate live ParticleBuffer owns the dynamic particle bounds.
        Ok(Self {
            hlod: false,
            emitter: Some(emitter::parse(data)?),
            scene_sphere: Some(Sphere {
                center: [0.0; 3],
                radius: 0.0,
            }),
            scene_bounds: Bounds {
                min: [0.0; 3],
                max: [0.0; 3],
            },
            meshes: Vec::new(),
            shadow_lod: None,
            bone_names: Vec::new(),
            bounds: Bounds {
                min: [0.0; 3],
                max: [0.0; 3],
            },
            hierarchy: None,
        })
    }

    /// Reads geometry in its base pose, using an external W3D hierarchy if needed.
    ///
    /// # Errors
    /// Rejects malformed geometry or hierarchies, mismatched hierarchy names,
    /// missing or invalid skin bone indices, and excessive allocations.
    pub fn parse_with_hierarchy(
        bytes: &[u8],
        external_hierarchy: Option<&[u8]>,
    ) -> Result<Self, Error> {
        Self::parse_with_absent(bytes, external_hierarchy, &[])
    }

    pub(super) fn parse_with_absent(
        bytes: &[u8],
        external_hierarchy: Option<&[u8]>,
        absent: &[String],
    ) -> Result<Self, Error> {
        if bytes.len() > MAX_FILE_BYTES {
            return Err(Error::LimitExceeded("file size"));
        }
        let mut emitter_data = None;
        let mut emitter_companion = false;
        let mut mesh_data = Vec::new();
        let mut boxes = Vec::new();
        let mut hierarchy = None;
        let mut lod = None;
        for chunk in Chunks::new(bytes) {
            let chunk = chunk?;
            match chunk.id {
                chunk_ids::MESH => {
                    chunk.require_container()?;
                    if mesh_data.len() == MAX_MESHES {
                        return Err(Error::LimitExceeded("mesh count"));
                    }
                    mesh_data.push(chunk.body);
                }
                chunk_ids::EMITTER => {
                    chunk.require_container()?;
                    set_once(&mut emitter_data, chunk.body)?;
                }
                chunk_ids::BOX => boxes.push(chunk.body),
                chunk_ids::HIERARCHY => {
                    chunk.require_container()?;
                    set_once(&mut hierarchy, chunk.body)?;
                }
                chunk_ids::HLOD => {
                    chunk.require_container()?;
                    set_once(&mut lod, chunk.body)?;
                }
                _ => emitter_companion = true,
            }
        }
        if let Some(data) = emitter_data {
            if !mesh_data.is_empty()
                || !boxes.is_empty()
                || hierarchy.is_some()
                || lod.is_some()
                || external_hierarchy.is_some()
                || emitter_companion
            {
                return Err(Error::Unsupported("emitter combined with scene subobjects"));
            }
            return Self::parse_emitter(data);
        }
        if hierarchy.is_none() {
            hierarchy = external_hierarchy
                .map(|data| top_level_chunk(data, chunk_ids::HIERARCHY))
                .transpose()?
                .flatten();
        }
        validate_hlod_hierarchy(lod, hierarchy)?;
        let (hierarchy_name, pivots) = named_hierarchy(hierarchy)?;
        let mut meshes = parse_mesh_prototypes(&mesh_data, &pivots)?;
        let mut bindings = lod.map(parse_bindings).transpose()?;
        if let Some(bindings) = &mut bindings {
            bindings.retain(|(name, _)| {
                !absent
                    .iter()
                    .any(|missing| missing.eq_ignore_ascii_case(name))
            });
        }
        let shadow_lod = parse_shadow_lod(lod, &mesh_data, &pivots, absent)?;
        let native_bounds =
            lod.and_then(|lod| scene_bounds::hlod_bounds(&meshes, &boxes, lod, &pivots, absent));
        let scene_sphere = native_bounds
            .as_ref()
            .map(scene_bounds::sphere_for_box)
            .or_else(|| scene_bounds::sphere(&meshes, &boxes, lod, &pivots, absent));
        if let Some(bindings) = &bindings {
            meshes.retain(|mesh| {
                bindings
                    .iter()
                    .any(|(name, _)| name.eq_ignore_ascii_case(&mesh.name))
            });
            apply_bindings(&mut meshes, bindings, &pivots)?;
        }
        let scene_bounds = match native_bounds {
            Some(bounds) => bounds,
            None => scene_bounds::load(&meshes, &boxes, bindings.as_deref(), &pivots)?,
        };
        // A valid HLOD can consist entirely of a hierarchy and non-rendering
        // subobjects, as in original mine groups. Its scene volumes still exist.
        let bounds = if meshes.is_empty() && lod.is_some() {
            scene_bounds.clone()
        } else {
            bounds(&meshes)?
        };
        Ok(Self {
            hlod: lod.is_some(),
            emitter: None,
            scene_sphere,
            scene_bounds,
            meshes,
            shadow_lod,
            bone_names: pivots.iter().map(|pivot| pivot.name.clone()).collect(),
            bounds,
            hierarchy: hierarchy_name.map(|name| Hierarchy::new(name, pivots)),
        })
    }
}

fn named_hierarchy(data: Option<&[u8]>) -> Result<(Option<String>, Vec<Pivot>), Error> {
    let name = data
        .map(hierarchy_header)
        .transpose()?
        .map(|header| read_name(&header[4..20]))
        .transpose()?;
    let pivots = data.map(parse_hierarchy).transpose()?.unwrap_or_default();
    Ok((name, pivots))
}

fn parse_mesh_prototypes(data: &[&[u8]], pivots: &[Pivot]) -> Result<Vec<Mesh>, Error> {
    let mut meshes = data
        .iter()
        .map(|data| parse_mesh(data, pivots))
        .collect::<Result<Vec<_>, _>>()?;
    for (index, mesh) in meshes.iter_mut().enumerate() {
        mesh.subobject_order = index;
    }
    Ok(meshes)
}

fn validate_hlod_hierarchy(lod: Option<&[u8]>, hierarchy: Option<&[u8]>) -> Result<(), Error> {
    if let Some(lod) = lod {
        let expected = hlod_hierarchy_name(lod)?;
        if !expected.is_empty() {
            let data = hierarchy.ok_or(Error::InvalidChunk("missing model hierarchy"))?;
            let header = hierarchy_header(data)?;
            if !read_name(&header[4..20])?.eq_ignore_ascii_case(&expected) {
                return Err(Error::InvalidChunk("hierarchy name does not match HLOD"));
            }
        }
    }
    Ok(())
}

// Prototype construction preserves file LOD order (hlod.cpp:1101).
// Native shadows select the last topology with the live first-LOD transforms.
fn parse_shadow_lod(
    lod: Option<&[u8]>,
    mesh_data: &[&[u8]],
    pivots: &[Pivot],
    absent: &[String],
) -> Result<Option<Vec<Mesh>>, Error> {
    lod.map(shadow_bindings)
        .transpose()?
        .flatten()
        .map(|mut bindings| {
            bindings.retain(|(name, _)| {
                !absent
                    .iter()
                    .any(|missing| missing.eq_ignore_ascii_case(name))
            });
            let mut selected = mesh_data
                .iter()
                .map(|data| parse_mesh(data, pivots))
                .collect::<Result<Vec<_>, _>>()?;
            selected.retain(|mesh| {
                bindings
                    .iter()
                    .any(|(name, _)| name.eq_ignore_ascii_case(&mesh.name))
            });
            apply_bindings(&mut selected, &bindings, pivots)?;
            Ok(selected)
        })
        .transpose()
}

pub(super) fn top_level_chunk(bytes: &[u8], id: u32) -> Result<Option<&[u8]>, Error> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Error::LimitExceeded("file size"));
    }
    let mut found = None;
    for chunk in Chunks::new(bytes) {
        let chunk = chunk?;
        if chunk.id == id {
            chunk.require_container()?;
            set_once(&mut found, chunk.body)?;
        }
    }
    Ok(found)
}

pub(super) fn hlod_hierarchy_name(bytes: &[u8]) -> Result<String, Error> {
    let mut header = None;
    for chunk in Chunks::new(bytes) {
        let chunk = chunk?;
        if chunk.id == chunk_ids::HLOD_HEADER {
            set_once(&mut header, chunk.body)?;
        }
    }
    let header = header.ok_or(Error::InvalidChunk("missing HLOD header"))?;
    if header.len() != HLOD_HEADER_BYTES {
        return Err(Error::Unsupported("HLOD header size"));
    }
    read_name(&header[24..40])
}
