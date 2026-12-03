use super::*;
use generals_assets::virtual_assets::{Asset, Layer};

fn draw(source: &str) -> Draw {
    let file = content::scan(Asset {
        path: "prototype.ini".into(),
        origin: "prototype reuse regression".into(),
        bytes: format!("Object Item\nDraw=W3DModelDraw Tag\n{source}\nEnd\nEnd\n").into_bytes(),
    })
    .unwrap();
    let modules = blocks(&file.declarations[0].lines, 0, "Draw").unwrap();
    parse(modules[0]).unwrap()
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/model_animation/data/prototype_tests/installed_items.rs"
));

#[test]
fn missing_and_malformed_model_attempts_never_enter_the_variant_registry() {
    let root = std::env::temp_dir().join(format!(
        "animation-prototypes-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(root.join("art/w3d")).unwrap();
    let assets = VirtualAssets::from_layers(vec![Layer::Loose(root.clone())]);
    let mut draw = draw("DefaultConditionState\nModel=Absent\nEnd");
    let mut models = Vec::new();
    let mut clips = BTreeMap::new();
    let mut variants = ModelVariants::new();
    load_state(
        &assets,
        &mut draw.states[0],
        &mut models,
        &mut clips,
        &mut variants,
    )
    .unwrap();
    assert!(draw.states[0].model.is_none());
    assert!(variants.is_empty());
    std::fs::write(root.join("art/w3d/absent.w3d"), [0_u8; 3]).unwrap();
    assert!(
        load_state(
            &assets,
            &mut draw.states[0],
            &mut models,
            &mut clips,
            &mut variants
        )
        .is_err()
    );
    assert!(variants.is_empty() && models.is_empty());
    std::fs::remove_dir_all(root).unwrap();
}
