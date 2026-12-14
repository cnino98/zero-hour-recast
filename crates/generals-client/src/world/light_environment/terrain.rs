//! `HeightMap`'s CPU vertex-buffer update, including its double attenuation factor.
use super::{Parameters, Resources, SourceMaterial, TerrainState, squared_length};
use crate::content::world_data::RENDER_TO_SOURCE;
use bevy::{mesh::VertexAttributeValues, prelude::*};
use num_traits::ToPrimitive;
use std::collections::BTreeMap;

#[cfg(test)]
mod traversal_tests;

// Terrain meshes have fewer than usize::MAX vertices; reserve that value for
// corners not yet touched by a light during this geometry/baseline revision.
const UNGROUPED_CORNER: usize = usize::MAX;
type CornerKey = ([u32; 3], [u32; 3], [u8; 3]);

pub(super) struct MeshState {
    revision: (u32, u64),
    original: Vec<[f32; 4]>,
    baseline: Vec<[u8; 4]>,
    parameters: Parameters,
    positions: [Vec4; super::MAX_ENABLED_DYNAMIC_LIGHTS],
    colors: [Vec4; super::MAX_ENABLED_DYNAMIC_LIGHTS],
    ambient: [Vec4; super::MAX_ENABLED_DYNAMIC_LIGHTS],
    regions: [Option<Region>; super::MAX_ENABLED_DYNAMIC_LIGHTS],
    output: Vec<[f32; 4]>,
    quad_rows: BTreeMap<i32, Vec<(i32, usize)>>,
    affected: Vec<usize>,
    corner_groups: Vec<usize>,
    corner_keys: BTreeMap<CornerKey, usize>,
    corners: Vec<Corner>,
    paint_stamp: u64,
}

struct Corner {
    stamp: u64,
    packed: [u8; 4],
}

pub(super) fn apply(
    resources: &mut Resources,
    surfaces: &Query<
        (&Mesh3d, &MeshMaterial3d<SourceMaterial>),
        With<crate::world::terrain::changes::Surface>,
    >,
    state: &mut TerrainState,
    positions: &[Vec4; super::MAX_ENABLED_DYNAMIC_LIGHTS],
    colors: &[Vec4; super::MAX_ENABLED_DYNAMIC_LIGHTS],
    ambient: &[Vec4; super::MAX_ENABLED_DYNAMIC_LIGHTS],
    regions: &[Option<Region>; super::MAX_ENABLED_DYNAMIC_LIGHTS],
) {
    let selected = regions.iter().any(Option::is_some);
    let revision = (
        resources.battle.generation,
        resources.battle.simulation.terrain_height_revision(),
    );
    for (mesh_handle, material_handle) in surfaces {
        if !selected && !state.meshes.contains_key(&mesh_handle.0.id()) {
            continue;
        }
        let Some(material) = resources.materials.get(&material_handle.0) else {
            continue;
        };
        let mut parameters = material.parameters.clone();
        parameters.terrain_lights = 0;
        let Some(mesh) = resources.meshes.get(&mesh_handle.0) else {
            continue;
        };
        let Some(VertexAttributeValues::Float32x4(original)) =
            mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("native terrain vertex colors");
        };
        let cached = state
            .meshes
            .entry(mesh_handle.0.id())
            .or_insert_with(|| MeshState {
                revision,
                original: original.clone(),
                baseline: Vec::new(),
                parameters: parameters.clone(),
                positions: [Vec4::ZERO; super::MAX_ENABLED_DYNAMIC_LIGHTS],
                colors: [Vec4::ZERO; super::MAX_ENABLED_DYNAMIC_LIGHTS],
                ambient: [Vec4::ZERO; super::MAX_ENABLED_DYNAMIC_LIGHTS],
                regions: [None; super::MAX_ENABLED_DYNAMIC_LIGHTS],
                output: Vec::new(),
                quad_rows: BTreeMap::new(),
                affected: Vec::new(),
                corner_groups: Vec::new(),
                corner_keys: BTreeMap::new(),
                corners: Vec::new(),
                paint_stamp: 0,
            });
        let changed = cached.prepare(mesh, revision, parameters);
        let write = changed
            || (selected
                && (cached.positions != *positions
                    || cached.colors != *colors
                    || cached.ambient != *ambient
                    || cached.regions != *regions));
        if write && cached.paint(mesh, positions, colors, ambient, regions) {
            let mut mesh = resources
                .meshes
                .get_mut(&mesh_handle.0)
                .expect("retained terrain mesh");
            let Some(VertexAttributeValues::Float32x4(output)) =
                mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
            else {
                unreachable!();
            };
            output.copy_from_slice(&cached.output);
        }
        cached.positions = *positions;
        cached.colors = *colors;
        cached.ambient = *ambient;
        cached.regions = *regions;
        let flag = 1;
        if resources
            .materials
            .get(&material_handle.0)
            .is_some_and(|material| material.parameters.terrain_lights != flag)
        {
            resources
                .materials
                .get_mut(&material_handle.0)
                .unwrap()
                .parameters
                .terrain_lights = flag;
        }
    }
    state.meshes.retain(|id, _| resources.meshes.contains(*id));
}

impl MeshState {
    fn prepare(&mut self, mesh: &Mesh, revision: (u32, u64), parameters: Parameters) -> bool {
        if self.revision != revision {
            self.revision = revision;
            let Some(VertexAttributeValues::Float32x4(original)) =
                mesh.attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                panic!("native terrain colors");
            };
            self.original.clone_from(original);
            self.baseline.clear();
        }
        // Surface XY/topology is authored by Terrain::batches and replaced only
        // by terrain::changes::update at this generation/height revision. Color
        // writers do not invalidate this index; revision rebuilds always do.
        if self.baseline.is_empty() {
            self.quad_rows = index_quads(mesh);
        }
        let changed = self.parameters != parameters || self.baseline.is_empty();
        if changed {
            self.parameters = parameters;
            let Some(VertexAttributeValues::Float32x3(normals)) =
                mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
            else {
                panic!("native terrain normals");
            };
            self.baseline.clear();
            self.baseline.extend(
                normals
                    .iter()
                    .zip(&self.original)
                    .map(|(normal, color)| baseline(&self.parameters, *normal, *color)),
            );
        }
        if changed {
            self.corner_groups.clear();
            self.corner_keys.clear();
            self.corners.clear();
            self.paint_stamp = 0;
            self.output.clear();
            self.output.extend(
                self.baseline
                    .iter()
                    .map(|color| color.map(|channel| f32::from(channel) / 255.0)),
            );
        }
        changed
    }
    fn paint(
        &mut self,
        mesh: &Mesh,
        positions: &[Vec4; super::MAX_ENABLED_DYNAMIC_LIGHTS],
        colors: &[Vec4; super::MAX_ENABLED_DYNAMIC_LIGHTS],
        ambient: &[Vec4; super::MAX_ENABLED_DYNAMIC_LIGHTS],
        regions: &[Option<Region>; super::MAX_ENABLED_DYNAMIC_LIGHTS],
    ) -> bool {
        let Some(VertexAttributeValues::Float32x3(points)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("native terrain positions");
        };
        let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("native terrain normals");
        };
        select_quads(&self.quad_rows, regions, &mut self.affected);
        if self.corner_groups.is_empty() && !self.affected.is_empty() {
            self.corner_groups.resize(points.len(), UNGROUPED_CORNER);
        }
        self.paint_stamp = self.paint_stamp.wrapping_add(1);
        if self.paint_stamp == 0 {
            for corner in &mut self.corners {
                corner.stamp = 0;
            }
            self.paint_stamp = 1;
        }
        for &quad_index in &self.affected {
            let quad = &points[quad_index * 4..quad_index * 4 + 4];
            for (corner, point) in quad.iter().enumerate() {
                let index = quad_index * 4 + corner;
                if self.corner_groups[index] == UNGROUPED_CORNER {
                    // Only first-touched corners enter the map. Whole-map blend
                    // batches must not build lighting groups for distant cells.
                    let base = self.baseline[index];
                    let key = (
                        point.map(f32::to_bits),
                        normals[index].map(f32::to_bits),
                        [base[0], base[1], base[2]],
                    );
                    self.corner_groups[index] = *self.corner_keys.entry(key).or_insert_with(|| {
                        let group = self.corners.len();
                        self.corners.push(Corner {
                            stamp: 0,
                            packed: [0; 4],
                        });
                        group
                    });
                }
                let cached = &mut self.corners[self.corner_groups[index]];
                if cached.stamp != self.paint_stamp {
                    let point = Vec3::new(
                        point[0] * RENDER_TO_SOURCE,
                        -point[2] * RENDER_TO_SOURCE,
                        point[1] * RENDER_TO_SOURCE,
                    );
                    let normal = normals[index];
                    let normal = Vec3::new(normal[0], -normal[2], normal[1]);
                    let mut base = self.baseline[index];
                    base[3] = 0;
                    cached.packed = illuminate(base, point, normal, positions, colors, ambient);
                    cached.stamp = self.paint_stamp;
                }
                // pack_rgb ORs alpha into a signed packed RGB word. Invalid
                // source arithmetic can set high bits; retain those bits too.
                let mut packed = cached.packed;
                packed[3] |= self.baseline[index][3];
                self.output[index] = packed.map(|channel| f32::from(channel) / 255.0);
            }
        }
        let Some(VertexAttributeValues::Float32x4(actual)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("native terrain colors");
        };
        // Compare the mesh, not only the cache: another writer may have changed it.
        actual
            .iter()
            .flatten()
            .map(|channel| channel.to_bits())
            .ne(self
                .output
                .iter()
                .flatten()
                .map(|channel| channel.to_bits()))
    }
}

fn index_quads(mesh: &Mesh) -> BTreeMap<i32, Vec<(i32, usize)>> {
    let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("native terrain positions");
    };
    let mut rows: BTreeMap<i32, Vec<(i32, usize)>> = BTreeMap::new();
    for (index, quad) in points.chunks_exact(4).enumerate() {
        let x = quad
            .iter()
            .map(|point| point[0])
            .fold(f32::INFINITY, f32::min);
        let y = quad
            .iter()
            .map(|point| -point[2])
            .fold(f32::INFINITY, f32::min);
        rows.entry(y.to_i32().expect("native quad grid Y"))
            .or_default()
            .push((x.to_i32().expect("native quad grid X"), index));
    }
    for row in rows.values_mut() {
        row.sort_unstable();
    }
    rows
}

fn select_quads(
    rows: &BTreeMap<i32, Vec<(i32, usize)>>,
    regions: &[Option<Region>; super::MAX_ENABLED_DYNAMIC_LIGHTS],
    selected: &mut Vec<usize>,
) {
    selected.clear();
    for region in regions.iter().flatten() {
        for [min_x, min_y, max_x, max_y] in [region.current, region.previous] {
            let min_x = min_x.saturating_sub(1);
            let min_y = min_y.saturating_sub(1);
            if min_x > max_x || min_y > max_y {
                continue;
            }
            for row in rows.range(min_y..=max_y).map(|(_, row)| row) {
                let start = row.partition_point(|&(x, _)| x < min_x);
                let end = row.partition_point(|&(x, _)| x <= max_x);
                selected.extend(row[start..end].iter().map(|&(_, index)| index));
            }
        }
    }
    // Overlapping lights and duplicate coordinates still visit each authored
    // quad once, in its original order, before accumulating all light slots.
    selected.sort_unstable();
    selected.dedup();
}

fn baseline(parameters: &Parameters, normal: [f32; 3], color: [f32; 4]) -> [u8; 4] {
    let normal = Vec3::from_array(normal).normalize();
    let mut diffuse = Vec3::ZERO;
    for (light, direction) in parameters
        .light_color
        .iter()
        .zip(&parameters.light_direction)
    {
        diffuse += light.truncate() * normal.dot(-direction.truncate()).max(0.0);
    }
    let ambient = parameters.ambient.truncate() * parameters.scene_ambient.truncate();
    let diffuse = parameters.diffuse.truncate() * diffuse;
    let lit = ambient + diffuse + parameters.emissive.truncate();
    let rgb = (lit.clamp(Vec3::ZERO, Vec3::ONE) * Vec3::from_array([color[0], color[1], color[2]]))
        .to_array();
    [pack(rgb[0]), pack(rgb[1]), pack(rgb[2]), pack(color[3])]
}

fn illuminate(
    base: [u8; 4],
    point: Vec3,
    normal: Vec3,
    positions: &[Vec4; super::MAX_ENABLED_DYNAMIC_LIGHTS],
    colors: &[Vec4; super::MAX_ENABLED_DYNAMIC_LIGHTS],
    ambient: &[Vec4; super::MAX_ENABLED_DYNAMIC_LIGHTS],
) -> [u8; 4] {
    let mut rgb = [
        f32::from(base[0]) * (1.0_f32 / 255.0),
        f32::from(base[1]) * (1.0_f32 / 255.0),
        f32::from(base[2]) * (1.0_f32 / 255.0),
    ];
    for ((position, color), ambient) in positions.iter().zip(colors).zip(ambient) {
        if position.w <= 0.0 {
            continue;
        }
        let delta = point - position.truncate();
        let distance = squared_length(delta).sqrt();
        if distance >= position.w {
            continue;
        }
        if ambient.w < 0.1 {
            continue;
        }
        let factor = factor(distance, ambient.w, position.w);
        // Vector3::operator/= computes one reciprocal, then multiplies.
        let reciprocal = 1.0 / distance;
        let normalized = if distance == 0.0 {
            // Selected x86 invalid-operation result of each zero*infinity.
            // Negation below is native HeightMap's separate lightRay operation.
            Vec3::splat(f32::from_bits(0xffc0_0000))
        } else {
            delta * reciprocal
        };
        let ray = -normalized;
        let products = (ray * normal).to_array();
        let shade = (((products[0] + products[1]) + products[2]) * factor).clamp(0.0, 1.0);
        for channel in 0..3 {
            let diffuse = shade * color[channel];
            rgb[channel] += diffuse;
            let ambient_component = factor * ambient[channel];
            rgb[channel] += ambient_component;
        }
    }
    pack_rgb(rgb, base[3])
}

fn factor(distance: f32, inner: f32, outer: f32) -> f32 {
    (1.0_f64 - (f64::from(distance) - f64::from(inner)) / (f64::from(outer) - f64::from(inner)))
        .to_f32()
        .expect("finite native terrain attenuation")
        .clamp(0.0, 1.0)
}
fn pack(value: f32) -> u8 {
    let scaled = value.clamp(0.0, 1.0) * 255.0;
    // WWMath::Float_To_Int_Chop; x86 masks variable shift counts to five bits.
    // This also retains the source machine's result for nonfinite inputs.
    chop(scaled).to_le_bytes()[0]
}

const fn chop(value: f32) -> i32 {
    let bits = i32::from_ne_bytes(value.to_ne_bytes());
    let sign = bits >> 31;
    let mantissa = (bits & 0x007f_ffff) | 0x0080_0000;
    let exponent = ((bits & 0x7fff_ffff) >> 23) - 127;
    let shift = u32::from_ne_bytes((31 - exponent).to_ne_bytes());
    let shifted = u32::from_ne_bytes(mantissa.to_ne_bytes())
        .wrapping_shl(8)
        .wrapping_shr(shift);
    let shifted = i32::from_ne_bytes(shifted.to_ne_bytes());
    ((shifted ^ sign).wrapping_sub(sign)) & !(exponent >> 31)
}

fn pack_rgb(rgb: [f32; 3], alpha: u8) -> [u8; 4] {
    let channels = rgb.map(|value| chop(value.clamp(0.0, 1.0) * 255.0));
    let signed = channels[2] | channels[1].wrapping_shl(8) | channels[0].wrapping_shl(16);
    let packed = u32::from_ne_bytes(signed.to_ne_bytes()) | u32::from(alpha).wrapping_shl(24);
    let [blue, green, red, alpha] = packed.to_le_bytes();
    [red, green, blue, alpha]
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Region {
    pub current: [i32; 4],
    pub previous: [i32; 4],
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn police_terrain_uses_separate_half_ambient_and_authored_inner_range() {
        let mut positions = [Vec4::ZERO; 20];
        let mut colors = [Vec4::ZERO; 20];
        let mut ambient = [Vec4::ZERO; 20];
        positions[0] = Vec4::new(0.0, 0.0, 3.0, 20.0);
        colors[0] = Vec4::new(0.25, 0.0, 0.0, 0.0);
        ambient[0] = Vec4::new(0.125, 0.0, 0.0, 3.0);
        assert_eq!(
            illuminate(
                [0, 0, 0, 255],
                Vec3::ZERO,
                Vec3::Z,
                &positions,
                &colors,
                &ambient
            ),
            [95, 0, 0, 255]
        );
    }

    #[test]
    fn double_factor_preserves_original_packed_boundary_and_ordered_additions() {
        let distance = 20.738_562_f32;
        let mut positions = [Vec4::ZERO; 20];
        let mut colors = [Vec4::ZERO; 20];
        positions[0] = Vec4::new(distance, 0.0, 0.0, 21.0);
        colors[0] = Vec4::splat(0.25);
        let actual = illuminate(
            [0, 0, 0, 255],
            Vec3::ZERO,
            Vec3::new(0.2, 0.0, 0.0),
            &positions,
            &colors,
            &colors.map(|value| value.truncate().extend(1.0)),
        );
        assert_eq!(actual, [1, 1, 1, 255]);
        let approximate = (1.0 - (distance - 1.0) / 20.0).clamp(0.0, 1.0);
        let diffuse = 0.2 * approximate * 0.25;
        let ambient = approximate * 0.25;
        assert_eq!(pack(diffuse + ambient), 0);
    }
    #[test]
    fn source_packed_color_preserves_x86_shift_and_nonfinite_sign_bits() {
        assert_eq!(
            [pack(0.0), pack(1.0 / 255.0), pack(0.5), pack(1.0)],
            [0, 1, 127, 255]
        );
        assert_eq!(pack(f32::from_bits(0x7fc0_0000)), 1);
        assert_eq!(pack(f32::from_bits(0xffc0_0000)), 255);
        assert_eq!(pack(f32::INFINITY), 255);
        assert_eq!(pack(f32::NEG_INFINITY), 0);
        assert_eq!(chop(f32::from_bits(0x7fc0_0000)), 1);
        assert_eq!(chop(f32::from_bits(0xffc0_0000)), -1);
        assert_eq!(chop(f32::INFINITY), 1);
        assert_eq!(chop(f32::NEG_INFINITY), -1);
        assert_eq!(
            pack_rgb([0.0, 0.0, f32::from_bits(0xffc0_0000)], 32),
            [255; 4]
        );
        let channels = [pack(f32::from_bits(0xffc0_0000)); 3];
        let rgb =
            u32::from(channels[0]) << 16 | u32::from(channels[1]) << 8 | u32::from(channels[2]);
        assert_eq!(rgb, 0x00ff_ffff);
    }
    #[test]
    fn coincident_vertex_preserves_selected_x86_invalid_then_light_ray_negation() {
        let mut positions = [Vec4::ZERO; 20];
        let mut colors = [Vec4::ZERO; 20];
        positions[0] = Vec4::new(0.0, 0.0, 0.0, 21.0);
        colors[0] = Vec4::splat(0.25);
        assert_eq!(
            illuminate(
                [0, 0, 0, 255],
                Vec3::ZERO,
                Vec3::Y,
                &positions,
                &colors,
                &colors.map(|value| value.truncate().extend(1.0))
            ),
            [1, 1, 1, 255]
        );
    }
    #[test]
    fn selective_quad_refresh_retains_unprocessed_region_and_authored_blend_alpha() {
        use bevy::{asset::RenderAssetUsages, render::render_resource::PrimitiveTopology};
        let points = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 0.0, -1.0],
            [0.0, 0.0, -1.0],
            [100.0, 0.0, 0.0],
            [101.0, 0.0, 0.0],
            [101.0, 0.0, -1.0],
            [100.0, 0.0, -1.0],
        ];
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 8])
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_COLOR,
            vec![[1.0, 1.0, 1.0, 127.0 / 255.0]; 8],
        );
        let parameters =
            SourceMaterial::new([1.0; 3], [1.0; 3], [0.0; 3], 1.0, AlphaMode::Opaque, false)
                .parameters;
        let mut state = MeshState {
            revision: (0, 0),
            original: vec![[1.0, 1.0, 1.0, 127.0 / 255.0]; 8],
            baseline: Vec::new(),
            parameters: parameters.clone(),
            positions: [Vec4::ZERO; 20],
            colors: [Vec4::ZERO; 20],
            ambient: [Vec4::ZERO; 20],
            regions: [None; 20],
            output: Vec::new(),
            quad_rows: BTreeMap::new(),
            affected: Vec::new(),
            corner_groups: Vec::new(),
            corner_keys: BTreeMap::new(),
            corners: Vec::new(),
            paint_stamp: 0,
        };
        state.prepare(&mesh, (0, 0), parameters);
        let mut positions = [Vec4::ZERO; 20];
        let mut colors = [Vec4::ZERO; 20];
        let mut regions = [None; 20];
        positions[0] = Vec4::new(0.0, 0.0, 5.0, 21.0);
        colors[0] = Vec4::splat(0.25);
        regions[0] = Some(Region {
            current: [-2, -2, 3, 3],
            previous: [-2, -2, 3, 3],
        });
        state.paint(
            &mesh,
            &positions,
            &colors,
            &colors.map(|value| value.truncate().extend(1.0)),
            &regions,
        );
        let retained = state.output[..4].to_vec();
        assert!(retained.iter().any(|color| color[0] > 0.0));
        positions[0] = Vec4::new(1000.0, 0.0, 5.0, 21.0);
        regions[0] = Some(Region {
            current: [98, -2, 103, 3],
            previous: [98, -2, 103, 3],
        });
        state.paint(
            &mesh,
            &positions,
            &colors,
            &colors.map(|value| value.truncate().extend(1.0)),
            &regions,
        );
        assert_eq!(&state.output[..4], retained);
        assert!(
            state
                .output
                .iter()
                .all(|color| color[3].to_bits() == (127.0_f32 / 255.0).to_bits())
        );
    }
}

#[cfg(test)]
mod dirty_tests;
