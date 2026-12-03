//! Logical pose models retain their identity without redundant drawable prototypes.
use super::*;
#[cfg(local_validation)]
use std::hash::{DefaultHasher, Hash, Hasher};

#[test]
fn logical_only_excludes_shared_render_world_and_external_slots() {
    let file = generals_assets::content::scan(generals_assets::virtual_assets::Asset {
        path: "fixture.ini".into(), origin: "test".into(),
        bytes: b"Object Unit\nDraw=W3DModelDraw Tag\nDefaultConditionState\nModel=NULL\nEnd\nEnd\nEnd\n".to_vec(),
    }).unwrap();
    let draw = || data::parse(&file.declarations[0].lines).unwrap();
    let mut first = draw();
    first.states[0].model = Some(4);
    first.states[0].render_model = Some(8);
    let mut second = draw();
    second.states[0].model = Some(5);
    second.states[0].render_model = Some(4);
    let mut third = draw();
    third.states[0].model = Some(6);
    third.states[0].render_model = Some(8);
    let mut world = draw();
    world.states[0].model = Some(6);
    world.states[0].render_model = None;
    let mut animations = Animations::new(
        vec![vec![first, second, third]],
        BTreeMap::new(),
        [0.5, 0.1],
    );
    animations.world_draws.insert(9, world);
    assert_eq!(animations.logical_only_models(), BTreeSet::from([5]));
    assert!(!animations.logical_only_models().contains(&0));
    assert!(!animations.logical_only_models().contains(&10));
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/model_animation/logical_models_tests/installed_items.rs"
));
