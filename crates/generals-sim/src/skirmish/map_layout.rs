//! Original map placement records and terrain admission geometry.
use super::{
    CELL_SIZE, NeutralObject, RegularBridge, TerrainHeights, map_ambient, map_scripts, projectiles,
};

#[derive(serde::Serialize, serde::Deserialize)]
pub struct PlayerStart {
    pub position: [f32; 2],
    pub rally: Option<[f32; 2]>,
}

/// Native drawable bind assignments; None preserves constructor flags when follow is disabled.
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct ModelEnvironment {
    pub night: Option<bool>,
    pub snow: Option<bool>,
}

impl Default for ModelEnvironment {
    fn default() -> Self {
        Self {
            night: Some(false),
            snow: Some(false),
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct MapLayout {
    pub model_environment: ModelEnvironment,
    pub ambient: Vec<map_ambient::Placement>,
    pub height_map: Option<TerrainHeights>,
    pub map_sides: Vec<map_scripts::SideDefinition>,
    pub map_teams: Vec<map_scripts::TeamDefinition>,
    pub map_build_lists: Vec<map_scripts::BuildList>,
    pub map_template_order: Vec<map_scripts::TemplateDefinition>,
    pub scripts: Vec<map_scripts::Script>,
    pub partition_cell_size: f32,
    pub random_seed: u32,
    pub starts: Vec<PlayerStart>,
    pub regular_bridges: Vec<RegularBridge>,
    pub neutral_objects: Vec<NeutralObject>,
    pub supplies: Vec<usize>,
    pub obstacles: Vec<Footprint>,
    pub obstacle_teams: Vec<String>,
    pub world_objects: Vec<MapWorldObject>,
    pub world_object_order: Vec<MapWorldPlacement>,
    pub obstacle_objects: Vec<Option<usize>>,
    pub fences: Vec<MapFence>,
    pub obstacle_order: Vec<MapObstacle>,
}

impl MapLayout {
    pub(super) fn border_extent(&self, playable_extent: [[f32; 2]; 2]) -> [[f32; 2]; 2] {
        self.height_map.as_ref().map_or(playable_extent, |map| {
            let width = f32::from(map.width) * CELL_SIZE;
            let height = f32::from(map.height) * CELL_SIZE;
            [map.origin, [map.origin[0] + width, map.origin[1] + height]]
        })
    }

    pub(super) fn take_terrain(
        &mut self,
        extent: [f32; 2],
    ) -> Result<Option<projectiles::Terrain>, &'static str> {
        self.height_map
            .take()
            .map(|height_map| {
                projectiles::Terrain::new(
                    height_map.width,
                    height_map.height,
                    height_map.origin,
                    height_map.samples,
                    self.partition_cell_size,
                    extent,
                )
            })
            .transpose()
    }
}

/// Noncatalog original objects retained independently of their drawing and ground admission.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MapWorldObject {
    pub template: String,
    pub kind_of: Vec<String>,
    pub position: [f32; 3],
    pub angle: f32,
    pub geometry: crate::collision_geometry::Geometry,
    pub original_team: String,
}

/// `GameLogic::startGame` ordinary map creation order, before faction starting units.
#[derive(serde::Serialize, serde::Deserialize)]
pub enum MapWorldPlacement {
    Object(usize),
    Neutral(usize),
    Tree(usize),
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct MapFence {
    pub position: [f32; 2],
    pub angle: f32,
    pub width: f32,
    pub x_offset: f32,
}

/// Original map-file order before static footprints and live objects separate.
#[derive(serde::Serialize, serde::Deserialize)]
pub enum MapObstacle {
    Static { index: usize, transparent: bool },
    Neutral(usize),
    Fence { index: usize, transparent: bool },
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Footprint {
    pub position: [f32; 2],
    pub angle: f32,
    pub major: f32,
    pub minor: f32,
    pub shape: crate::collision_geometry::Shape,
}

impl Footprint {
    /// `GeometryInfo::isPointInFootprint` after transforming into object-local XY.
    pub(super) fn contains(&self, point: [f32; 2]) -> bool {
        let x = point[0] - self.position[0];
        let y = point[1] - self.position[1];
        if matches!(self.shape, crate::collision_geometry::Shape::Box) {
            let (sine, cosine) = self.angle.sin_cos();
            let x_cosine = x * cosine;
            let y_sine = y * sine;
            let y_cosine = y * cosine;
            let x_sine = x * sine;
            (x_cosine + y_sine).abs() <= self.major && (y_cosine - x_sine).abs() <= self.minor
        } else {
            let x_squared = x * x;
            let y_squared = y * y;
            x_squared + y_squared <= self.major.powi(2)
        }
    }
}
