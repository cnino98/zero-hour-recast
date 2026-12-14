//! Native terrain full-update, scorch invalidation and road-lighting consumers.
use super::Terrain;
use crate::content::world_data::RENDER_TO_SOURCE;
use crate::playtest::Match;
use bevy::{
    camera::primitives::{Aabb, MeshAabb},
    mesh::VertexAttributeValues,
    prelude::*,
};
use generals_assets::HeightMap;
use num_traits::ToPrimitive;

// Batch order follows immutable opaque tile/class keys and blended layer/class indices.
#[derive(Component)]
pub struct Surface(pub usize);

#[derive(Component)]
pub struct Road;

pub fn update(
    battle: Res<Match>,
    mut terrain: ResMut<Terrain>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut surfaces: Query<(&Surface, &Mesh3d, Option<&mut Aabb>)>,
    roads: Query<&Mesh3d, With<Road>>,
    mut applied: Local<Option<(u32, u64)>>,
) {
    let battle = battle.into_inner();
    let revision = (
        battle.generation,
        battle.simulation.terrain_height_revision(),
    );
    if *applied == Some(revision) {
        return;
    }
    let Some(heights) = battle.simulation.terrain_height_map() else {
        return;
    };
    terrain.apply_height_map(&heights);
    let mut batches: Vec<_> = terrain
        .batches()
        .into_iter()
        .map(|batch| Some(batch.mesh))
        .collect();
    for (surface, handle, bounds) in &mut surfaces {
        let mesh = batches[surface.0].take().expect("unique terrain batch");
        if let Some(mut bounds) = bounds {
            *bounds = mesh.compute_aabb().expect("nonempty terrain batch");
        }
        *meshes.get_mut(&handle.0).expect("prepared terrain mesh") = mesh;
    }
    // W3DRoadBuffer::updateSegLighting updates shading at existing road vertices;
    // flattenTerrain does not rebuild the road's floating geometry.
    for handle in &roads {
        let mut mesh = meshes.get_mut(&handle.0).expect("prepared road mesh");
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("native road vertex positions");
        };
        let normals: Vec<_> = positions
            .iter()
            .map(|point| {
                terrain
                    .road_vertex_normal(Vec2::new(
                        point[0] * RENDER_TO_SOURCE,
                        -point[2] * RENDER_TO_SOURCE,
                    ))
                    .to_array()
            })
            .collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    }
    *applied = Some(revision);
}

impl Terrain {
    fn apply_height_map(&mut self, map: &generals_sim::skirmish::TerrainHeights) {
        assert_eq!([self.raw_width, self.raw_height], [map.width, map.height]);
        assert_eq!(self.heights.len(), map.samples.len());
        for (height, &sample) in self.heights.iter_mut().zip(&map.samples) {
            *height = (sample / HeightMap::HEIGHT_SCALE)
                .to_u16()
                .expect("native raw terrain byte");
        }
        self.minimum_raw_height = *self.heights.iter().min().expect("validated terrain extent");
        self.maximum_raw_height = *self.heights.iter().max().expect("validated terrain extent");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[test]
    fn updated_vertices_rebuild_terrain_normals_and_scorch_surface_with_original_uvs() {
        let mut terrain = crate::world::terrain::tests::terrain().unwrap();
        terrain.heights.fill(16);
        terrain.adjust_cliff_textures = false;
        let before = terrain.batches().remove(0).mesh;
        let old_uv = before.attribute(Mesh::ATTRIBUTE_UV_0).unwrap().clone();
        let mut map = terrain.height_map();
        map.samples[27] = 0.0;
        terrain.apply_height_map(&map);
        assert_eq!(terrain.sample(Vec2::ONE).to_bits(), 0.0_f32.to_bits());
        let after = terrain.batches().remove(0).mesh;
        assert_ne!(
            after.attribute(Mesh::ATTRIBUTE_POSITION),
            before.attribute(Mesh::ATTRIBUTE_POSITION)
        );
        assert_ne!(
            after.attribute(Mesh::ATTRIBUTE_NORMAL),
            before.attribute(Mesh::ATTRIBUTE_NORMAL)
        );
        assert_eq!(after.attribute(Mesh::ATTRIBUTE_UV_0).unwrap(), &old_uv);
        let scorch = terrain.scorch_mesh(
            &VecDeque::from([crate::effects::scorch::Mark {
                position: [5.0, 5.0, 0.0],
                radius: 5.0,
                kind: 0,
            }]),
            [1.0; 4],
        );
        let Some(VertexAttributeValues::Float32x3(vertices)) =
            scorch.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("scorch vertices")
        };
        assert_eq!(vertices[3][1].to_bits(), 0.00625_f32.to_bits());
    }

    #[test]
    fn changed_height_extrema_reach_terrain_ray_clipping() {
        let mut terrain = crate::world::terrain::tests::terrain().unwrap();
        let mut map = terrain.height_map();
        map.samples.fill(10.0);
        terrain.apply_height_map(&map);
        let point = Vec3::new(1.5, 0.0, -1.5);
        let contact = terrain
            .cast_ray([point + Vec3::Y * 2.0, point - Vec3::Y])
            .unwrap();
        assert!((contact.y - 1.0).abs() < 0.00001);
        map.samples.fill(0.0);
        terrain.apply_height_map(&map);
        let contact = terrain
            .cast_ray([point + Vec3::Y * 0.5, point - Vec3::Y])
            .unwrap();
        assert!(contact.y.abs() < 0.00001);
    }
}
