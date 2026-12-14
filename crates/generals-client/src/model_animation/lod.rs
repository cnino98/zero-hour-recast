//! Drawable.cpp filters draw modules once, when constructing the drawable.
use super::{Player, WorldPlayer, data::Draw};
use crate::settings::graphics_settings::GameLod;

// Preserve original module slots and Player's saved representation for omitted modules.
const OMITTED_STATE: usize = usize::MAX - 1;

#[derive(Clone, Copy)]
pub(super) struct Profile {
    level: usize,
    filter: bool,
}

impl Profile {
    pub(super) const fn all() -> Self {
        Self {
            level: 0,
            filter: false,
        }
    }

    pub(super) fn from_detail(detail: Option<&GameLod>) -> Self {
        detail.map_or_else(Self::all, |detail| Self {
            level: detail.level,
            filter: !detail.switches[5],
        })
    }

    pub(super) fn bind_world(
        self,
        visual: &mut WorldPlayer,
        draw: &Draw,
        generation: u32,
        tick: u64,
    ) -> bool {
        if visual.generation == Some(generation) {
            return false;
        }
        visual.player = self.construct(draw, [0.0; 2], tick);
        visual.generation = Some(generation);
        visual.player.omitted()
    }

    pub(super) const fn construct(self, draw: &Draw, position: [f32; 2], tick: u64) -> Player {
        let mut player = Player::new(position, tick);
        if self.filter && draw.minimum_lod > self.level {
            player.state = OMITTED_STATE;
        }
        player
    }
}

impl Player {
    pub(super) const fn omitted(&self) -> bool {
        self.state == OMITTED_STATE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use generals_assets::{content, virtual_assets::Asset};

    fn draw() -> Draw {
        let file = content::scan(Asset {
            path: "draw.ini".into(), origin: "draw LOD boundary".into(),
            bytes: b"Object Item\nDraw=W3DModelDraw Tag\nMinLODRequired=MEDIUM\nDefaultConditionState\nModel=None\nEnd\nEnd\nEnd\n".to_vec(),
        }).unwrap();
        let modules = crate::skirmish_data::blocks(&file.declarations[0].lines, 0, "Draw").unwrap();
        super::super::data::parse(modules[0]).unwrap()
    }

    #[test]
    fn medium_module_admission_is_creation_only_and_omitted_slot_roundtrips() {
        let draw = draw();
        assert_eq!(draw.minimum_lod, 1);
        let omitted = Profile {
            level: 0,
            filter: true,
        }
        .construct(&draw, [12.0, 34.0], 56);
        assert!(omitted.omitted());
        let bytes = crate::persistence::encode_value(&vec![omitted]).unwrap();
        let players: Vec<Player> = crate::persistence::decode_value(&bytes).unwrap();
        assert!(players[0].omitted());
        assert_eq!(
            players[0].position.map(f32::to_bits),
            [12.0_f32, 34.0].map(f32::to_bits)
        );
        assert_eq!(players[0].tick, 56);
        for profile in [
            Profile {
                level: 0,
                filter: false,
            },
            Profile {
                level: 1,
                filter: true,
            },
            Profile {
                level: 2,
                filter: true,
            },
            Profile {
                level: 4,
                filter: true,
            },
        ] {
            assert!(!profile.construct(&draw, [0.0; 2], 0).omitted());
            assert!(
                players[0].omitted(),
                "new profile cannot recreate an existing omitted module"
            );
        }
    }
}

#[cfg(all(test, local_validation))]
mod installed {
    use super::super::*;
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/model_animation/lod/installed.rs"
    ));
}
