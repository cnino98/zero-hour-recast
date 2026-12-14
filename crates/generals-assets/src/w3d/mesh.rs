//! W3D mesh decoding, skin binding and geometry bounds.
use super::{
    Bounds, Chunks, Deformation, Error, GEOMETRY_TYPE_MASK, GEOMETRY_TYPE_SKIN, MAX_TRIANGLES,
    MAX_VERTICES, MESH_AABB_MAX_OFFSET, MESH_AABB_MIN_OFFSET, MESH_HEADER3_BYTES,
    MESH_SORT_LEVEL_OFFSET, MESH_SPHERE_CENTER_OFFSET, MESH_SPHERE_RADIUS_OFFSET,
    MESH_TRIANGLE_COUNT_OFFSET, MESH_VERTEX_COUNT_OFFSET, Mesh, OBSOLETE_MESH_FLAG_SKIN, Pivot,
    TRIANGLE_RECORD_BYTES, base_bound_transform, chunk_ids, material, read_count, read_float,
    read_name, read_u32, read_vector, set_once, transform_vector,
};

fn vectors(bytes: &[u8], count: usize) -> Result<Vec<[f32; 3]>, Error> {
    if bytes.len() != count * 12 {
        return Err(Error::InvalidChunk("vertex count does not match data"));
    }
    bytes
        .chunks_exact(12)
        .map(|item| read_vector(item, 0))
        .collect()
}

pub(super) fn parse_mesh(bytes: &[u8], pivots: &[Pivot]) -> Result<Mesh, Error> {
    let (mut header, mut positions, mut normals, mut triangles) = (None, None, None, None);
    let mut influences = None;
    for chunk in Chunks::new(bytes) {
        let chunk = chunk?;
        match chunk.id {
            chunk_ids::MESH_HEADER3 => set_once(&mut header, chunk.body)?,
            chunk_ids::VERTICES => set_once(&mut positions, chunk.body)?,
            chunk_ids::VERTEX_NORMALS => set_once(&mut normals, chunk.body)?,
            chunk_ids::VERTEX_INFLUENCES => set_once(&mut influences, chunk.body)?,
            chunk_ids::TRIANGLES => set_once(&mut triangles, chunk.body)?,
            _ => {}
        }
    }
    let header = header.ok_or(Error::InvalidChunk("missing mesh header"))?;
    if header.len() != MESH_HEADER3_BYTES {
        return Err(Error::Unsupported("mesh header size"));
    }
    let attributes = read_u32(header, 4)?;
    let geometry_type = attributes & GEOMETRY_TYPE_MASK;
    if !matches!(geometry_type, 0 | GEOMETRY_TYPE_SKIN) || attributes & OBSOLETE_MESH_FLAG_SKIN != 0
    {
        return Err(Error::Unsupported("mesh geometry type"));
    }
    let short_name = read_name(&header[8..24])?;
    let container = read_name(&header[24..40])?;
    let name = if container.is_empty() {
        short_name
    } else {
        format!("{container}.{short_name}")
    };
    let triangle_count = read_count(
        header,
        MESH_TRIANGLE_COUNT_OFFSET,
        MAX_TRIANGLES,
        "triangle count",
    )?;
    let vertex_count = read_count(
        header,
        MESH_VERTEX_COUNT_OFFSET,
        MAX_VERTICES,
        "vertex count",
    )?;
    let positions = vectors(
        positions.ok_or(Error::InvalidChunk("missing vertices"))?,
        vertex_count,
    )?;
    let normals = normals
        .map(|data| vectors(data, vertex_count))
        .transpose()?;
    let triangles = triangles.ok_or(Error::InvalidChunk("missing triangles"))?;
    if triangles.len() != triangle_count * TRIANGLE_RECORD_BYTES {
        return Err(Error::InvalidChunk("triangle count does not match data"));
    }
    let mut indices = Vec::with_capacity(triangle_count * 3);
    for triangle in triangles.chunks_exact(TRIANGLE_RECORD_BYTES) {
        for offset in [0, 4, 8] {
            let index = read_u32(triangle, offset)?;
            if usize::try_from(index).map_or(true, |value| value >= vertex_count) {
                return Err(Error::IndexOutOfBounds {
                    index,
                    vertices: vertex_count,
                });
            }
            indices.push(index);
        }
    }
    let mut mesh = Mesh {
        name,
        bone_name: None,
        attributes,
        subobject_order: 0,
        sort_level: i32::from_le_bytes(read_u32(header, MESH_SORT_LEVEL_OFFSET)?.to_le_bytes()),
        bounds: Bounds {
            min: read_vector(header, MESH_AABB_MIN_OFFSET)?,
            max: read_vector(header, MESH_AABB_MAX_OFFSET)?,
        },
        sphere_center: read_vector(header, MESH_SPHERE_CENTER_OFFSET)?,
        sphere_radius: read_float(header, MESH_SPHERE_RADIUS_OFFSET)?,
        bound_transform: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0; 3]],
        positions,
        indices,
        normals,
        materials: material::parse(bytes, vertex_count, triangle_count)?,
        deformation: None,
    };
    if geometry_type == GEOMETRY_TYPE_SKIN {
        apply_skin(
            &mut mesh,
            influences.ok_or(Error::InvalidChunk("missing vertex influences"))?,
            pivots,
        )?;
    } else if influences.is_some() {
        return Err(Error::InvalidChunk(
            "vertex influences on non-skin geometry",
        ));
    }
    Ok(mesh)
}

fn apply_skin(mesh: &mut Mesh, influences: &[u8], pivots: &[Pivot]) -> Result<(), Error> {
    if influences.len() != mesh.positions.len() * 8 {
        return Err(Error::InvalidChunk(
            "vertex influence count does not match data",
        ));
    }
    mesh.deformation = Some(Deformation::skin(mesh, influences));
    for (index, influence) in influences.chunks_exact(8).enumerate() {
        let bone = usize::from(u16::from_le_bytes([influence[0], influence[1]]));
        let transform = base_bound_transform(bone, pivots)?;
        let axes = [transform[0], transform[1], transform[2]];
        let rotated = transform_vector(axes, mesh.positions[index]);
        mesh.positions[index] = std::array::from_fn(|axis| rotated[axis] + transform[3][axis]);
        if let Some(normals) = &mut mesh.normals {
            normals[index] = transform_vector(axes, normals[index]);
            if normals[index].iter().any(|value| !value.is_finite()) {
                return Err(Error::NonFinite);
            }
        }
    }
    Ok(())
}

pub(super) fn apply_bindings(
    meshes: &mut [Mesh],
    bindings: &[(String, usize)],
    pivots: &[Pivot],
) -> Result<(), Error> {
    for mesh in meshes {
        let mut matching = bindings
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case(&mesh.name));
        let Some((_, index)) = matching.next() else {
            return Err(Error::InvalidChunk("mesh has no HLOD binding"));
        };
        if matching.next().is_some() {
            return Err(Error::InvalidChunk("duplicate mesh binding"));
        }
        mesh.subobject_order = bindings
            .iter()
            .position(|(name, _)| name.eq_ignore_ascii_case(&mesh.name))
            .expect("validated HLOD binding");
        mesh.bone_name = Some(
            pivots
                .get(*index)
                .ok_or(Error::InvalidChunk("missing bound pivot"))?
                .name
                .clone(),
        );
        mesh.bound_transform = base_bound_transform(*index, pivots)?;
        if mesh.attributes & GEOMETRY_TYPE_MASK == GEOMETRY_TYPE_SKIN {
            if *index >= pivots.len() {
                return Err(Error::InvalidChunk("missing bound pivot"));
            }
            continue;
        }
        mesh.deformation = Some(Deformation::rigid(mesh, *index));
        let transform = mesh.bound_transform;
        let axes = [transform[0], transform[1], transform[2]];
        for vertex in &mut mesh.positions {
            let rotated = transform_vector(axes, *vertex);
            *vertex = std::array::from_fn(|axis| rotated[axis] + transform[3][axis]);
        }
        if let Some(normals) = &mut mesh.normals {
            for normal in normals {
                *normal = transform_vector(axes, *normal);
                if normal.iter().any(|value| !value.is_finite()) {
                    return Err(Error::NonFinite);
                }
            }
        }
    }
    Ok(())
}

pub(super) fn bounds(meshes: &[Mesh]) -> Result<Bounds, Error> {
    let mut vertices = meshes.iter().flat_map(|mesh| &mesh.positions);
    let first = *vertices
        .next()
        .ok_or(Error::InvalidChunk("model has no vertices"))?;
    let mut bounds = Bounds {
        min: first,
        max: first,
    };
    for vertex in std::iter::once(&first).chain(vertices) {
        for (index, value) in vertex.iter().copied().enumerate() {
            if !value.is_finite() {
                return Err(Error::NonFinite);
            }
            bounds.min[index] = bounds.min[index].min(value);
            bounds.max[index] = bounds.max[index].max(value);
        }
    }
    Ok(bounds)
}
