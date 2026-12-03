use super::*;
use generals_assets::content;
use generals_assets::virtual_assets::Asset;

fn files(extra: &str) -> Vec<ContentFile> {
    vec![content::scan(Asset {
        path: "bridge.ini".into(), origin: "bounded source fixture".into(),
        bytes: format!("Object MonumentTrainBridge\nBehavior=BridgeBehavior Bridge\nLateralScaffoldSpeed=100\nVerticalScaffoldSpeed=70\n{extra}\nEnd\nEnd\nBridge MonumentTrainBridge\nRadarColor=R:192 G:192 B:192\nEnd\n").into_bytes(),
    }).unwrap()]
}

#[test]
fn bridge_parser_preserves_native_velocity_and_rejects_unimplemented_timed_routes() {
    let source = files("");
    let rules = load(
        &source,
        definition(&source, "Object", "MonumentTrainBridge").unwrap(),
    )
    .unwrap();
    assert_eq!(
        rules[0].lateral_scaffold_speed.to_bits(),
        (100.0_f32 * (1.0 / 30.0)).to_bits()
    );
    assert_eq!(
        rules[0].vertical_scaffold_speed.to_bits(),
        (70.0_f32 * (1.0 / 30.0)).to_bits()
    );
    for entry in [
        "BridgeDieFX=FX:FX_RailroadBridgeCollapse Delay:100",
        "BridgeDieOCL=OCL:OCL_StructureCollapseFinal Delay:100",
    ] {
        let source = files(entry);
        assert!(
            load(
                &source,
                definition(&source, "Object", "MonumentTrainBridge").unwrap()
            )
            .is_err()
        );
    }
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/bridge_behavior/tests/installed_tests.rs"
));
