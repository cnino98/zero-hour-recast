use super::*;

#[ignore = "requires original game installation"]
#[test]
fn original_salvage_marker_uses_junk_texture_and_source_radius_scaling() {
    let (assets, battle) = crate::cleanup_verification::tests::installed();
    let data = load(&assets, &battle.simulation.catalog).unwrap();
    let unit = battle
        .simulation
        .catalog
        .iter()
        .position(|unit| unit.name == "SalvageCrate")
        .unwrap();
    let template = data.templates[unit].as_ref().unwrap();
    assert!(template.crate_marker);
    assert!(!template.chemical_suit && !template.fake);
    assert_eq!(
        template.size,
        Vec2::splat(2.5 * battle.simulation.catalog[unit].geometry.major)
    );
    assert_eq!(template.offset, Vec2::ZERO);
    assert_eq!(TEXTURES[6], "EXJunkCrate");
    assert!(data.images[6].texture_descriptor.size.width > 1);
}
