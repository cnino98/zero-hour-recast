use super::*;
#[cfg(local_validation)]
use crate::{model_render, playtest_view::PreparedPart, source_material::mappers::Mappers};
#[cfg(local_validation)]
use bevy::{asset::AssetPlugin, ecs::system::RunSystemOnce};
#[cfg(local_validation)]
use generals_sim::skirmish::{Faction, Kind, visibility::VisibilityRules};

#[test]
fn retained_native_world_memory_resizes_observers_on_generation_change() {
    let mut memory = Memory {
        players: vec![Some(Entity::PLACEHOLDER), None],
        seen: vec![true; 2],
        generation: 1,
    };
    memory.reset_generation(2, 8);
    assert_eq!(memory.players.len(), 8);
    assert!(memory.players.iter().all(Option::is_none));
    assert_eq!(memory.seen, vec![false; 8]);
    assert!(matches!(
        world_status(Status::Fogged, false, &mut memory.seen[7]),
        Status::Shrouded
    ));
    assert!(matches!(
        world_status(Status::Partial, false, &mut memory.seen[7]),
        Status::Partial
    ));
    assert!(matches!(
        world_status(Status::Fogged, false, &mut memory.seen[7]),
        Status::Fogged
    ));
    assert!(matches!(
        world_status(Status::Shrouded, false, &mut memory.seen[7]),
        Status::Shrouded
    ));
    assert!(!memory.seen[7]);
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/playtest_view/ghosts/world_tests/installed_items.rs"
));
