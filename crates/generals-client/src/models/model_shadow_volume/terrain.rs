//! `BaseHeightMap::Cast_Ray` and `W3DVolumetricShadow::updateOptimalExtrusionPadding`.
use bevy::prelude::*;
use generals_sim::skirmish::TerrainHeights;
use num_traits::ToPrimitive;

const CELL: f32 = 10.0;
const EXTRUSION_LENGTH: f32 = 512.0 * CELL;
const SAMPLING_INTERVAL: f32 = CELL * 2.0;
const OVERHANG_ANGLE: f32 = 80.0 / 180.0 * std::f32::consts::PI;

pub(super) struct Ground {
    map: TerrainHeights,
    minimum: f32,
    maximum: f32,
}
impl Ground {
    pub(super) fn new(terrain: &crate::world::terrain::Terrain) -> Self {
        let map = terrain.height_map();
        let minimum = map.samples.iter().copied().fold(f32::INFINITY, f32::min);
        let maximum = map
            .samples
            .iter()
            .copied()
            .fold(f32::NEG_INFINITY, f32::max);
        Self {
            map,
            minimum,
            maximum,
        }
    }
    fn height(&self, x: i32, y: i32) -> f32 {
        let border = (-self.map.origin[0] / CELL).to_i32().expect("map border");
        let x = (x + border).clamp(0, i32::from(self.map.width) - 1);
        let y = (y + border).clamp(0, i32::from(self.map.height) - 1);
        self.map.samples[usize::try_from(y).expect("height row") * usize::from(self.map.width)
            + usize::try_from(x).expect("height column")]
    }
    fn point(&self, x: i32, y: i32) -> Vec3 {
        Vec3::new(
            x.to_f32().expect("map x") * CELL,
            y.to_f32().expect("map y") * CELL,
            self.height(x, y),
        )
    }
    fn cast(&self, start: Vec3, end: Vec3) -> Option<Vec3> {
        // Source broad-phase narrows the ray's height slab at most three times.
        let border = -self.map.origin[0] / CELL;
        let overhang = 64.0 + border; // two VERTEX_BUFFER_TILE_LENGTH blocks
        let mut low = Vec3::new(-overhang * CELL, -overhang * CELL, self.minimum);
        let mut high = Vec3::new(
            (f32::from(self.map.width) + overhang) * CELL,
            (f32::from(self.map.height) + overhang) * CELL,
            self.maximum,
        );
        let mut previous = None;
        let mut cells = [0; 4];
        for iteration in 0..3 {
            let a = box_contact(start, end, low, high)?;
            let b = box_contact(end, start, low, high)?;
            if previous == Some((a, b)) {
                break;
            }
            previous = Some((a, b));
            let min = a.min(b) / CELL;
            let max = a.max(b) / CELL;
            cells = [
                min.x.floor().to_i32().expect("ray cell"),
                min.y.floor().to_i32().expect("ray cell"),
                max.x.ceil().to_i32().expect("ray cell"),
                max.y.ceil().to_i32().expect("ray cell"),
            ];
            if iteration == 2 {
                break;
            }
            let mut min_height = self.maximum;
            let mut max_height = 0.0_f32;
            for y in cells[1]..=cells[3] {
                for x in cells[0]..=cells[2] {
                    let height = self.height(x, y);
                    min_height = min_height.min(height);
                    max_height = max_height.max(height);
                }
            }
            // Raw heights are bytes; native expands this slab by one height unit.
            low = Vec3::new(
                (cells[0] - 1).to_f32().expect("ray cell") * CELL,
                (cells[1] - 1).to_f32().expect("ray cell") * CELL,
                min_height - generals_assets::HeightMap::HEIGHT_SCALE,
            );
            high = Vec3::new(
                (cells[2] + 1).to_f32().expect("ray cell") * CELL,
                (cells[3] + 1).to_f32().expect("ray cell") * CELL,
                max_height + generals_assets::HeightMap::HEIGHT_SCALE,
            );
        }
        for offset in [1, 3] {
            for y in cells[1] - offset..=cells[3] + offset {
                for x in cells[0] - offset..=cells[2] + offset {
                    let p = [
                        self.point(x, y),
                        self.point(x + 1, y),
                        self.point(x + 1, y + 1),
                        self.point(x, y + 1),
                    ];
                    // Preserve native `hit = hit || Collide(...)`: once true, later
                    // candidate tests are short-circuited, despite the stale comment.
                    for triangle in [[p[0], p[1], p[2]], [p[2], p[3], p[0]]] {
                        if let Some(hit) = triangle_contact(start, end, triangle) {
                            return Some(hit);
                        }
                    }
                }
            }
        }
        None
    }
}

fn box_contact(start: Vec3, end: Vec3, low: Vec3, high: Vec3) -> Option<Vec3> {
    if start.cmpge(low).all() && start.cmple(high).all() {
        return Some(start);
    }
    let delta = end - start;
    let mut near = 0.0_f32;
    let mut far = 1.0_f32;
    for axis in 0..3 {
        if delta[axis] == 0.0 {
            if start[axis] < low[axis] || start[axis] > high[axis] {
                return None;
            }
            continue;
        }
        let a = (low[axis] - start[axis]) / delta[axis];
        let b = (high[axis] - start[axis]) / delta[axis];
        near = near.max(a.min(b));
        far = far.min(a.max(b));
        if near > far {
            return None;
        }
    }
    (near < 1.0).then(|| start + delta * near)
}

fn triangle_contact(start: Vec3, end: Vec3, triangle: [Vec3; 3]) -> Option<Vec3> {
    let [first, second, third] = triangle;
    let normal = (second - first).cross(third - first).normalize_or_zero();
    let delta = end - start;
    let denominator = normal.dot(delta);
    if denominator == 0.0 {
        return None;
    }
    let fraction = -(normal.dot(start) - normal.dot(first)) / denominator;
    if !(0.0..1.0).contains(&fraction) {
        return None;
    }
    let point = start + delta * fraction;
    let magnitude = normal.abs();
    let [x, y] = if magnitude.x >= magnitude.y && magnitude.x >= magnitude.z {
        [1, 2]
    } else if magnitude.y >= magnitude.z {
        [0, 2]
    } else {
        [0, 1]
    };
    let sides = std::array::from_fn::<_, 3, _>(|index| {
        let first = triangle[index];
        let last = triangle[(index + 1) % 3];
        let edge = last - first;
        let offset = point - first;
        let cross_x = edge[x] * offset[y];
        let cross_y = edge[y] * offset[x];
        cross_x - cross_y >= 0.0
    });
    (sides[0] == sides[1] && sides[1] == sides[2]).then_some(point)
}

pub(super) fn padding(
    terrain: &crate::world::terrain::Terrain,
    ground: &Ground,
    position: Vec3,
    low: Vec3,
    high: Vec3,
    mut light: Vec3,
    mut clamp: f32,
) -> (f32, f32) {
    if clamp != 0.0 {
        let xx = light.x * light.x;
        let yy = light.y * light.y;
        light.z = light.z.max((xx + yy).sqrt() * clamp);
    }
    let mut base = position.z;
    let mut last = position;
    for corner in [
        high,
        Vec3::new(low.x, high.y, high.z),
        Vec3::new(low.x, low.y, high.z),
        Vec3::new(high.x, low.y, high.z),
    ] {
        let ray = (corner - light).normalize_or_zero();
        let Some(contact) = ground.cast(corner, corner + ray * EXTRUSION_LENGTH) else {
            continue;
        };
        let shadow = Vec3::new(contact.x - corner.x, contact.y - corner.y, 0.0);
        let steps = (shadow.length() / SAMPLING_INTERVAL)
            .ceil()
            .to_i32()
            .expect("shadow sampling steps");
        let step = 1.0 / steps.to_f32().expect("shadow sampling steps");
        let mut t = step;
        for index in 0..steps {
            let mut point = corner + shadow * t;
            point.z = 0.0;
            let height = terrain.sample(point.truncate() * super::SOURCE_TO_RENDER)
                * super::RENDER_TO_SOURCE;
            if height < position.z - 5.0 {
                if index == 0 {
                    base = height;
                    clamp = OVERHANG_ANGLE.tan();
                    break;
                }
                let ray = corner - last;
                let mut angle = (ray.z / ray.length()).asin();
                if angle >= std::f32::consts::FRAC_PI_2 || angle <= 0.0 {
                    angle = OVERHANG_ANGLE;
                }
                clamp = clamp.max(angle.tan());
                break;
            }
            if height < base {
                base = height;
                last = Vec3::new(point.x, point.y, base);
            }
            t += step;
        }
    }
    (position.z - base + 0.1, clamp)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_triangle_plane_intersection_includes_edges_but_not_segment_end() {
        let triangle = [Vec3::ZERO, Vec3::X * 10., Vec3::Y * 10.];
        assert_eq!(
            triangle_contact(Vec3::new(2., 3., 5.), Vec3::new(2., 3., -5.), triangle),
            Some(Vec3::new(2., 3., 0.))
        );
        assert_eq!(
            triangle_contact(Vec3::new(5., 5., 5.), Vec3::new(5., 5., -5.), triangle),
            Some(Vec3::new(5., 5., 0.))
        );
        assert_eq!(
            triangle_contact(Vec3::new(8., 8., 5.), Vec3::new(8., 8., -5.), triangle),
            None
        );
        assert_eq!(
            triangle_contact(Vec3::new(2., 3., 5.), Vec3::new(2., 3., 0.), triangle),
            None
        );
    }
}
