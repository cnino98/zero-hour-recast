//! Declarative placed-object sound properties; playback remains in the client.
use crate::skirmish::{MapWorldPlacement, Skirmish};

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Placement {
    pub object: MapWorldPlacement,
    pub sounds: [String; 4],
    pub name: Option<String>,
    pub enabled: Option<bool>,
    pub customized: bool,
    pub looping: Option<bool>,
    pub loop_count: Option<i32>,
    pub min_volume: Option<f32>,
    pub volume: Option<f32>,
    pub min_range: Option<f32>,
    pub max_range: Option<f32>,
    pub priority: Option<i32>,
}

impl Skirmish {
    #[must_use]
    pub fn map_ambient(&self) -> &[Placement] {
        &self.layout.ambient
    }

    #[must_use]
    pub fn map_ambient_object(
        &self,
        object: &MapWorldPlacement,
    ) -> Option<(Option<usize>, [f32; 3], usize, usize)> {
        match *object {
            MapWorldPlacement::Neutral(index) => {
                let id = self.registered_neutral_object(index)?;
                let actor = &self.entities[id];
                actor.exists().then(|| {
                    (
                        Some(id),
                        self.object_position(id),
                        self.body_damage_state(id),
                        actor.owner,
                    )
                })
            }
            MapWorldPlacement::Object(index) => {
                self.layout.world_objects.get(index).map(|object| {
                    (
                        None,
                        object.position,
                        0,
                        self.placed_map_team(&object.original_team).0,
                    )
                })
            }
            MapWorldPlacement::Tree(_) => None,
        }
    }
}
