//! Original native Fountain remains remembered until an ordinary paid scout reveals it.
use crate::render::sorted_view::submission::ModelSubmission;
use bevy::prelude::*;
use std::sync::Arc;
fn same_part(remembered: &ModelSubmission, live: &ModelSubmission) -> bool {
    Arc::ptr_eq(&remembered.mesh, &live.mesh)
        && remembered.mesh_order == live.mesh_order
        && remembered.subobject_order == live.subobject_order
        && remembered.pass == live.pass
        && remembered.polygon_order == live.polygon_order
        && remembered.shader == live.shader
        && remembered.vertex_material == live.vertex_material
}

fn has_triangle(mesh: &Mesh) -> bool {
    if mesh.primitive_topology() != bevy::mesh::PrimitiveTopology::TriangleList {
        return false;
    }
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(vertices)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return false;
    };
    if vertices
        .iter()
        .any(|point| !Vec3::from_array(*point).is_finite())
    {
        return false;
    }
    let Some(indices) = mesh.indices() else {
        // model_render::part_mesh expands original W3D indexed faces per pass.
        return vertices.len().is_multiple_of(3)
            && vertices
                .chunks_exact(3)
                .any(|points| triangle_area(points[0], points[1], points[2]) > 0.0);
    };
    if !indices.len().is_multiple_of(3) {
        return false;
    }
    let mut visible = false;
    let mut indices = indices.iter();
    while let (Some(a), Some(b), Some(c)) = (indices.next(), indices.next(), indices.next()) {
        let (Some(a), Some(b), Some(c)) = (vertices.get(a), vertices.get(b), vertices.get(c))
        else {
            return false;
        };
        visible |= triangle_area(*a, *b, *c) > 0.0;
    }
    visible
}

fn triangle_area(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> f32 {
    let [a, b, c] = [a, b, c].map(Vec3::from_array);
    (b - a).cross(c - a).length_squared()
}

#[cfg(test)]
mod tests;

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/world_interaction_capture/fountain_driver.rs"
));
