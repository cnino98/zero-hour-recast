//! SH `W3DShadowGeometryMesh` / `buildSilhouette` / `constructVolume`.
use bevy::prelude::*;

pub(super) struct Geometry {
    vertices: Vec<Vec3>,
    faces: Vec<[usize; 3]>,
    normals: Vec<Vec3>,
    neighbors: Vec<Vec<(usize, [usize; 2])>>,
}

impl Geometry {
    pub(super) fn new(positions: &[[f32; 3]], indices: &[u32]) -> Self {
        let vertices: Vec<_> = positions.iter().copied().map(Vec3::from_array).collect();
        // The native shadow cache welds only exactly equal positions. UV seams
        // therefore share silhouette edges; nearby distinct geometry stays distinct.
        let parents: Vec<_> = vertices
            .iter()
            .enumerate()
            .map(|(index, point)| {
                vertices[..index]
                    .iter()
                    .position(|other| (*other - *point).length_squared() == 0.0)
                    .unwrap_or(index)
            })
            .collect();
        let faces: Vec<_> = indices
            .chunks_exact(3)
            .map(|face| {
                std::array::from_fn(|i| {
                    parents[usize::try_from(face[i]).expect("source vertex index")]
                })
            })
            .collect();
        let normals: Vec<_> = faces
            .iter()
            .map(|face| {
                let [a, b, c] = face.map(|index| vertices[index]);
                (b - c).cross(b - a).normalize_or_zero()
            })
            .collect();
        let mut neighbors = vec![Vec::new(); faces.len()];
        for (i, face) in faces.iter().enumerate() {
            for (j, other) in faces.iter().enumerate() {
                if i == j
                    || neighbors[i].len() == 3
                    || (normals[i].dot(normals[j]) + 1.0).abs() <= 0.01
                {
                    continue;
                }
                if face.iter().filter(|index| other.contains(index)).count() != 2 {
                    continue;
                }
                for edge in 0..3 {
                    let [a, b] = [face[edge], face[(edge + 1) % 3]];
                    if (0..3).any(|edge| other[edge] == b && other[(edge + 1) % 3] == a) {
                        neighbors[i].push((j, [a, b]));
                        break;
                    }
                }
            }
        }
        Self {
            vertices,
            faces,
            normals,
            neighbors,
        }
    }

    fn silhouette(&self, light: Vec3) -> Vec<[usize; 2]> {
        let visible: Vec<_> = self
            .faces
            .iter()
            .zip(&self.normals)
            .map(|(face, normal)| (self.vertices[face[0]] - light).dot(*normal) < 0.0)
            .collect();
        let mut edges = Vec::new();
        for (i, face) in self.faces.iter().enumerate() {
            if !visible[i] {
                continue;
            }
            for edge in 0..3 {
                let pair = [face[edge], face[(edge + 1) % 3]];
                let neighbors: Vec<_> = self.neighbors[i]
                    .iter()
                    .filter(|(_, edge)| *edge == pair)
                    .collect();
                if neighbors.is_empty() {
                    edges.push(pair);
                } else {
                    for (neighbor, _) in neighbors {
                        if !visible[*neighbor] {
                            edges.push(pair);
                        }
                    }
                }
            }
        }
        edges
    }

    pub(super) fn volume(&self, light: Vec3, extrusion: f32) -> Vec<Vec3> {
        let mut triangles = Vec::new();
        for [a, b] in self.silhouette(light) {
            let [a, b] = [self.vertices[a], self.vertices[b]];
            let ae = (a - light) * extrusion + a;
            let be = (b - light) * extrusion + b;
            // constructVolume's strip emits these two triangles; there are no
            // near/far caps in the native depth-pass algorithm.
            triangles.extend([a, ae, b, b, ae, be]);
        }
        triangles
    }
}

/// Native updateMeshVolume uses the largest normalized top-corner ray scale.
pub(super) fn extrusion(low: Vec3, high: Vec3, light: Vec3, floor: f32) -> f32 {
    let mut maximum = 0.0_f32;
    for corner in [
        high,
        Vec3::new(low.x, high.y, high.z),
        Vec3::new(low.x, low.y, high.z),
        Vec3::new(high.x, low.y, high.z),
    ] {
        let ray = corner - light;
        let reciprocal = 1.0 / ray.length();
        let ray = ray * reciprocal;
        let scale = ((corner.z - floor) / ray.z).abs() * reciprocal;
        maximum = maximum.max(scale);
    }
    maximum
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn welded_quad_has_four_extruded_walls_and_no_diagonal_or_caps() {
        let mesh = Geometry::new(
            &[
                [0., 0., 1.],
                [2., 0., 1.],
                [2., 2., 1.],
                [0., 0., 1.],
                [2., 2., 1.],
                [0., 2., 1.],
            ],
            &[0, 1, 2, 3, 4, 5],
        );
        assert_eq!(mesh.silhouette(Vec3::new(1., 1., 10.)).len(), 4);
        let output = mesh.volume(Vec3::new(1., 1., 10.), 1.0 / 9.0);
        assert_eq!(output.len(), 24);
        assert_eq!(output[0], Vec3::new(0., 0., 1.));
        assert_eq!(output[1], Vec3::new(-1.0 / 9.0, -1.0 / 9.0, 0.));
        assert!(mesh.volume(Vec3::ZERO, 1.).is_empty());
    }
    #[test]
    fn opposite_coincident_faces_are_not_neighbors() {
        let mesh = Geometry::new(
            &[[0., 0., 1.], [2., 0., 1.], [0., 2., 1.]],
            &[0, 1, 2, 2, 1, 0],
        );
        assert!(mesh.neighbors.iter().all(Vec::is_empty));
        assert_eq!(mesh.silhouette(Vec3::new(0., 0., 10.)).len(), 3);
    }
    #[test]
    fn top_corner_scale_reaches_source_floor() {
        let scale = extrusion(
            Vec3::ZERO,
            Vec3::new(2., 2., 4.),
            Vec3::new(0., 0., 20.),
            0.,
        );
        assert!((scale - 0.25).abs() <= f32::EPSILON);
    }
}
