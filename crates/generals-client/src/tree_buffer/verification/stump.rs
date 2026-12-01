//! Actual destructor-inserted actor stump in the optimized submitted batch.
use super::{Frame, Match};
use bevy::{mesh::VertexAttributeValues, prelude::*};
use std::error::Error;

impl Frame<'_, '_> {
    pub fn stump(
        &self,
        battle: &Match,
        object: usize,
        viewport: Rect,
    ) -> Result<Option<bool>, Box<dyn Error>> {
        let position = battle.simulation.object_position(object);
        let found: Vec<_> = self
            .trees
            .buffer
            .trees
            .iter()
            .enumerate()
            .filter(|(_, tree)| {
                tree.placement.is_none()
                    && tree.position.map(f32::to_bits) == position.map(f32::to_bits)
                    && tree
                        .kind
                        .is_some_and(|kind| self.trees.buffer.types[kind].model == "PTStumpSpr")
            })
            .collect();
        if battle.simulation.entities[object].exists() {
            if !found.is_empty() {
                return Err("actor stump entered tree buffer before Drawable destruction".into());
            }
            return Ok(None);
        }
        let [(index, tree)] = found.as_slice() else {
            return Err("destroyed original stump did not enter tree buffer exactly once".into());
        };
        if self.trees.buffer.changed {
            return Ok(None);
        }
        let Some(range) = self.vertex_range_at(*index) else {
            return Ok(None);
        };
        let Some(mesh_handle) = &self.trees.mesh else {
            return Ok(None);
        };
        let Some(material_handle) = &self.trees.material else {
            return Ok(None);
        };
        if !self.rendered.iter().any(|(mesh, material, visible)| {
            mesh.0 == *mesh_handle && material.0 == *material_handle && visible.get()
        }) {
            return Ok(None);
        }
        let mesh = self
            .meshes
            .get(mesh_handle)
            .ok_or("actual stump tree batch missing")?;
        let material = self
            .materials
            .get(material_handle)
            .ok_or("actual stump tree material missing")?;
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return Err("stump tree batch has no positions".into());
        };
        let points = positions
            .get(range.clone())
            .ok_or("stump vertices missing from submitted batch")?;
        let above = points
            .iter()
            .any(|point| point[2] > battle.simulation.ground_height([point[0], point[1]]));
        if above && !self.in_view(mesh, material, range, viewport)? {
            return Ok(None);
        }
        println!(
            "Original destructor stump: object={object} position={position:?} scale={} submitted_vertices={} above_terrain={above}",
            tree.scale,
            points.len()
        );
        Ok(Some(above))
    }
}
