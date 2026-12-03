use super::*;
#[cfg(local_validation)]
use generals_assets::map::MapData;
use generals_assets::virtual_assets::Asset;

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/model_animation/data/bridge_tests/installed_items.rs"
));

#[test]
fn empty_default_draw_uses_its_real_module_contract_for_every_template() {
    for (name, body, accepted) in [
        (
            "GenericBridge",
            "Draw = W3DDefaultDraw Tag\nEnd",
            Some(true),
        ),
        (
            "GenericBridge",
            "Draw = W3DDefaultDraw Tag\nModel = Test\nEnd",
            None,
        ),
        ("GenericBridge", "Draw = W3DModelDraw Tag\nEnd", Some(false)),
        (
            "GenericBridge",
            "Draw = W3DDefaultDraw A\nEnd\nDraw = W3DDefaultDraw B\nEnd",
            None,
        ),
        ("Other", "Draw = W3DDefaultDraw Tag\nEnd", Some(true)),
    ] {
        let file = content::scan(Asset {
            path: "bridge.ini".into(),
            origin: "original empty draw contract".into(),
            bytes: format!("Object {name}\n{body}\nEnd\n").into_bytes(),
        })
        .unwrap();
        let draws = blocks(&file.declarations[0].lines, 0, "Draw").unwrap();
        if let Some(accepted) = accepted {
            assert_eq!(external_draw(name, &draws).unwrap(), accepted);
            if !accepted {
                assert!(parse(draws[0]).is_err());
            }
        } else {
            assert!(external_draw(name, &draws).is_err());
        }
    }
}
