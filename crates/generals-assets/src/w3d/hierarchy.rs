//! W3D pivot trees, HLOD attachments and native base-pose transforms.
use super::{
    Chunks, Error, HIERARCHY_HEADER_BYTES, HLOD_SUB_OBJECT_BYTES, MAX_MESHES, MAX_PARENT_DEPTH,
    MAX_PIVOTS, PIVOT_RECORD_BYTES, chunk_ids, read_count, read_float, read_name, read_u32,
    read_vector, set_once,
};
use num_traits::ToPrimitive;

pub(super) struct Pivot {
    pub(super) name: String,
    pub(super) parent: Option<usize>,
    pub(super) translation: [f32; 3],
    pub(super) rotation: [f32; 4],
}

pub(super) fn hierarchy_header(bytes: &[u8]) -> Result<&[u8], Error> {
    let mut header = None;
    for chunk in Chunks::new(bytes) {
        let chunk = chunk?;
        if chunk.id == chunk_ids::HIERARCHY_HEADER {
            set_once(&mut header, chunk.body)?;
        }
    }
    let header = header.ok_or(Error::InvalidChunk("missing hierarchy header"))?;
    if header.len() != HIERARCHY_HEADER_BYTES {
        return Err(Error::Unsupported("hierarchy header size"));
    }
    Ok(header)
}

pub(super) fn parse_hierarchy(bytes: &[u8]) -> Result<Vec<Pivot>, Error> {
    let header = hierarchy_header(bytes)?;
    let mut pivots = None;
    for chunk in Chunks::new(bytes) {
        let chunk = chunk?;
        if chunk.id == chunk_ids::PIVOTS {
            set_once(&mut pivots, chunk.body)?;
        }
    }
    let count = read_count(header, 20, MAX_PIVOTS, "pivot count")?;
    let data = pivots.ok_or(Error::InvalidChunk("missing pivots"))?;
    if data.len() != count * PIVOT_RECORD_BYTES {
        return Err(Error::InvalidChunk("pivot count does not match data"));
    }
    let mut result = Vec::with_capacity(count);
    for (pivot_index, entry) in data.chunks_exact(PIVOT_RECORD_BYTES).enumerate() {
        let parent = read_u32(entry, 16)?;
        let parent = if parent == u32::MAX {
            None
        } else {
            let index =
                usize::try_from(parent).map_err(|_| Error::InvalidChunk("invalid parent pivot"))?;
            if index >= count {
                return Err(Error::InvalidChunk("invalid parent pivot"));
            }
            Some(index)
        };
        if (pivot_index == 0) != parent.is_none() {
            return Err(Error::InvalidChunk("invalid hierarchy root"));
        }
        let translation = read_vector(entry, 20)?;
        // HTreeClass::read_pivots builds the matrix from stored components;
        // it neither normalizes the quaternion nor rejects a zero norm.
        let rotation = [
            read_float(entry, 44)?,
            read_float(entry, 48)?,
            read_float(entry, 52)?,
            read_float(entry, 56)?,
        ];
        result.push(Pivot {
            name: read_name(&entry[..16])?,
            parent,
            translation,
            rotation,
        });
    }
    for index in 0..result.len() {
        pivot_chain(index, &result)?;
    }
    Ok(result)
}

pub(super) fn parse_bindings(bytes: &[u8]) -> Result<Vec<(String, usize)>, Error> {
    let mut first_lod = None;
    for chunk in Chunks::new(bytes) {
        let chunk = chunk?;
        if chunk.id == chunk_ids::HLOD_LOD_ARRAY && first_lod.is_none() {
            chunk.require_container()?;
            first_lod = Some(chunk.body);
        }
    }
    let data = first_lod.ok_or(Error::InvalidChunk("missing HLOD array"))?;
    parse_binding_array(data)
}

pub(super) fn shadow_bindings(bytes: &[u8]) -> Result<Option<Vec<(String, usize)>>, Error> {
    let mut arrays = Vec::new();
    for chunk in Chunks::new(bytes) {
        let chunk = chunk?;
        if chunk.id == chunk_ids::HLOD_LOD_ARRAY {
            chunk.require_container()?;
            arrays.push(chunk.body);
        }
    }
    if arrays.len() <= 1 {
        return Ok(None);
    }
    parse_binding_array(arrays[arrays.len() - 1]).map(Some)
}

fn parse_binding_array(data: &[u8]) -> Result<Vec<(String, usize)>, Error> {
    let mut bindings = Vec::new();
    let mut expected = None;
    for chunk in Chunks::new(data) {
        let chunk = chunk?;
        match chunk.id {
            chunk_ids::HLOD_SUB_OBJECT_ARRAY_HEADER => {
                if expected.is_some() {
                    return Err(Error::InvalidChunk("duplicate HLOD count"));
                }
                expected = Some(read_count(chunk.body, 0, MAX_MESHES, "HLOD count")?);
            }
            chunk_ids::HLOD_SUB_OBJECT => {
                if chunk.body.len() != HLOD_SUB_OBJECT_BYTES {
                    return Err(Error::InvalidChunk("invalid HLOD binding"));
                }
                if bindings.len() == MAX_MESHES {
                    return Err(Error::LimitExceeded("HLOD count"));
                }
                let pivot = usize::try_from(read_u32(chunk.body, 0)?)
                    .map_err(|_| Error::InvalidChunk("invalid HLOD pivot"))?;
                bindings.push((read_name(&chunk.body[4..])?, pivot));
            }
            _ => {}
        }
    }
    if expected != Some(bindings.len()) {
        return Err(Error::InvalidChunk("HLOD count does not match data"));
    }
    Ok(bindings)
}

pub(super) fn pivot_chain(index: usize, pivots: &[Pivot]) -> Result<Vec<&Pivot>, Error> {
    let mut chain = Vec::new();
    let mut cursor = Some(index);
    while let Some(index) = cursor {
        if chain.len() == MAX_PARENT_DEPTH {
            return Err(Error::InvalidChunk("cyclic or excessively deep hierarchy"));
        }
        let pivot = pivots
            .get(index)
            .ok_or(Error::InvalidChunk("missing bound pivot"))?;
        // HTreeClass::Base_Update replaces pivot zero with the model transform.
        // Vertices returned here remain in model space, so that transform is identity.
        if index == 0 {
            break;
        }
        chain.push(pivot);
        cursor = pivot.parent;
    }
    Ok(chain)
}

// Core WWMath/quat.h::Build_Matrix3D. Columns match the retained affine layout.
// Native coefficients use double literals except the middle diagonal product.
pub(super) fn quaternion_axes(q: [f32; 4]) -> [[f32; 3]; 3] {
    let narrow = |value: f64| {
        value
            .to_f32()
            .expect("finite quaternion matrix coefficient")
    };
    // Separate products retain native binary32 rounding before double promotion.
    let xx = q[0] * q[0];
    let yy = q[1] * q[1];
    let zz = q[2] * q[2];
    let xy = q[0] * q[1];
    let zw = q[2] * q[3];
    let zx = q[2] * q[0];
    let yw = q[1] * q[3];
    let yz = q[1] * q[2];
    let xw = q[0] * q[3];
    let diagonal_x = 2.0 * f64::from(yy + zz);
    let diagonal_y = 2.0_f32 * (zz + xx);
    let diagonal_z = 2.0 * f64::from(yy + xx);
    let rows = [
        [
            narrow(1.0 - diagonal_x),
            narrow(2.0 * f64::from(xy - zw)),
            narrow(2.0 * f64::from(zx + yw)),
        ],
        [
            narrow(2.0 * f64::from(xy + zw)),
            narrow(1.0 - f64::from(diagonal_y)),
            narrow(2.0 * f64::from(yz - xw)),
        ],
        [
            narrow(2.0 * f64::from(zx - yw)),
            narrow(2.0 * f64::from(yz + xw)),
            narrow(1.0 - diagonal_z),
        ],
    ];
    std::array::from_fn(|column| std::array::from_fn(|row| rows[row][column]))
}

pub(super) fn transform_vector(axes: [[f32; 3]; 3], vector: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|row| {
        let x = axes[0][row] * vector[0];
        let y = axes[1][row] * vector[1];
        let z = axes[2][row] * vector[2];
        x + y + z
    })
}

pub(super) fn base_bound_transform(index: usize, pivots: &[Pivot]) -> Result<[[f32; 3]; 4], Error> {
    let mut transform = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0; 3]];
    for pivot in pivot_chain(index, pivots)?.into_iter().rev() {
        let axes = [transform[0], transform[1], transform[2]];
        let offset = transform_vector(axes, pivot.translation);
        let rotation = quaternion_axes(pivot.rotation).map(|axis| transform_vector(axes, axis));
        transform[..3].copy_from_slice(&rotation);
        for (position, offset) in transform[3].iter_mut().zip(offset) {
            *position += offset;
        }
    }
    Ok(transform)
}
