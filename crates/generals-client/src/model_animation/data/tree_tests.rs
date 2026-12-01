#[test]
#[ignore = "requires original game installation"]
fn original_actor_stump_keeps_tree_data_without_an_ordinary_draw() {
    let root = generals_assets::game_root().unwrap();
    let mut fixture = crate::playtest::map_fixture::Fixture::load(
        &root,
        "Maps\\BarrenBadlands\\BarrenBadlands.map",
    )
    .unwrap();
    let assets = generals_assets::virtual_assets::VirtualAssets::for_zero_hour(
        root.join("GameData/Command and Conquer Generals"),
        root.join("GameData/Command and Conquer Generals Zero Hour"),
    )
    .unwrap();
    let animations = super::load(&assets, &mut fixture.data.models, &fixture.data.types).unwrap();
    let stump = fixture
        .data
        .types
        .iter()
        .position(|unit| unit.name == "TreeSpruceStump")
        .unwrap();
    assert!(animations.draws[stump].is_empty());
    let (data, scale) = &animations.tree_draws[&stump];
    assert_eq!(data.model, "PTStumpSpr");
    assert_eq!(data.texture, "PTStump.tga");
    assert_eq!(scale.to_bits(), 1.0_f32.to_bits());
    assert!(data.shadow && data.topple);
    assert!(!data.vertices.is_empty());
    let effects = crate::tree_buffer::effect_names(
        &crate::playtest_view::WorldObjects(Vec::new()),
        &animations,
    );
    assert!(effects.contains("FX_ToppleTree"));
    assert!(effects.contains("FX_OptTreeBounce"));
}
