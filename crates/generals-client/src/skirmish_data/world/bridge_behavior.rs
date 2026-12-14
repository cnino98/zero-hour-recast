//! Bounded original `BridgeBehavior` data; custom timed effects remain unadmitted.
use super::super::{blocks, definition, field, number};
use generals_assets::content::{ContentFile, Declaration};
use generals_sim::skirmish::LOGIC_FRAMES_PER_SECOND_REAL;
use generals_sim::skirmish::bridge_behavior::Rules;
use std::error::Error;

pub(in crate::skirmish_data) fn load(
    files: &[ContentFile],
    object: &Declaration,
) -> Result<Vec<Rules>, Box<dyn Error>> {
    let mut result = Vec::new();
    for module in blocks(&object.lines, 0, "Behavior")? {
        if module[0]
            .tokens
            .get(1)
            .is_none_or(|name| name != "BridgeBehavior")
        {
            continue;
        }
        if !matches!(
            object.name.as_str(),
            "GenericBridge" | "MonumentTrainBridge"
        ) {
            return Err(format!("{}: unadmitted BridgeBehavior template", object.name).into());
        }
        for line in module.iter().filter(|line| line.depth == Some(1)) {
            if !matches!(
                line.tokens[0].as_str(),
                "LateralScaffoldSpeed" | "VerticalScaffoldSpeed"
            ) {
                return Err(format!(
                    "{}: unadmitted BridgeBehavior field {}",
                    object.name, line.tokens[0]
                )
                .into());
            }
        }
        if object.name == "MonumentTrainBridge" {
            let road = definition(files, "Bridge", &object.name)?;
            for line in &road.lines {
                if line.depth != Some(0) || line.tokens[0] == "End" {
                    continue;
                }
                if !matches!(
                    line.tokens[0].as_str(),
                    "RadarColor"
                        | "TowerObjectNameFromLeft"
                        | "TowerObjectNameFromRight"
                        | "TowerObjectNameToLeft"
                        | "TowerObjectNameToRight"
                        | "ScaffoldObjectName"
                        | "ScaffoldSupportObjectName"
                ) {
                    return Err(format!(
                        "{}: unadmitted bridge transition field {}",
                        object.name, line.tokens[0]
                    )
                    .into());
                }
            }
        }
        result.push(Rules {
            lateral_scaffold_speed: speed(module, "LateralScaffoldSpeed")?,
            vertical_scaffold_speed: speed(module, "VerticalScaffoldSpeed")?,
        });
    }
    Ok(result)
}

fn speed(
    lines: &[generals_assets::content::ContentLine],
    key: &str,
) -> Result<f32, Box<dyn Error>> {
    // The constructor default is already in internal units; authored values use
    // INI::parseVelocityReal's multiplication by LOGICFRAMES_PER_SECOND inverse.
    field(lines, 1, key).map_or(Ok(1.0), |_| {
        Ok(number(lines, 1, key)? * (1.0 / LOGIC_FRAMES_PER_SECOND_REAL))
    })
}

#[cfg(test)]
mod tests {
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
}
