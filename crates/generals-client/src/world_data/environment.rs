//! Global drawable bind conditions, followed by one-time placed-object overrides.
use generals_assets::{content, map::MapObject, virtual_assets::VirtualAssets};
use generals_sim::skirmish::ModelEnvironment;
use std::{collections::BTreeSet, error::Error};

pub(super) fn load(
    assets: &VirtualAssets,
    map_time: Option<u32>,
) -> Result<ModelEnvironment, Box<dyn Error>> {
    let file = content::scan(assets.read("data/ini/gamedata.ini")?)?;
    let lines = &file
        .declarations
        .iter()
        .find(|item| item.kind == "GameData")
        .ok_or("missing model environment GameData")?
        .lines;
    let text = |key| {
        crate::skirmish_data::field(lines, 0, key)
            .map(crate::skirmish_data::scalar)
            .transpose()
    };
    let follow = |key| -> Result<bool, Box<dyn Error>> {
        match text(key)? {
            None => Ok(true),
            Some(value) if value.eq_ignore_ascii_case("Yes") => Ok(true),
            Some(value) if value.eq_ignore_ascii_case("No") => Ok(false),
            _ => Err(format!("invalid {key}").into()),
        }
    };
    let night = if let Some(time) = map_time {
        if !(1..=4).contains(&time) {
            return Err("invalid map model time of day".into());
        }
        time == 4
    } else {
        match text("TimeOfDay")?
            .unwrap_or("AFTERNOON")
            .to_ascii_uppercase()
            .as_str()
        {
            "MORNING" | "AFTERNOON" | "EVENING" => false,
            "NIGHT" => true,
            _ => return Err("invalid model TimeOfDay".into()),
        }
    };
    let snow = match text("Weather")?
        .unwrap_or("NORMAL")
        .to_ascii_uppercase()
        .as_str()
    {
        "NORMAL" => false,
        "SNOWY" => true,
        _ => return Err("invalid model Weather".into()),
    };
    Ok(ModelEnvironment {
        night: follow("ForceModelsToFollowTimeOfDay")?.then_some(night),
        snow: follow("ForceModelsToFollowWeather")?.then_some(snow),
    })
}

pub(super) fn conditions(
    environment: ModelEnvironment,
    record: &MapObject,
) -> Result<BTreeSet<String>, Box<dyn Error>> {
    Ok(environment.conditions(
        super::neutral::property_int(record, "objectTime")?,
        super::neutral::property_int(record, "objectWeather")?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use generals_assets::{
        map::MapValue,
        virtual_assets::{Asset, Layer},
    };

    #[test]
    fn selected_empty_native_state_keeps_null_render_object_without_reading_a_filename() {
        let file = content::scan(Asset {
            path: "empty-state.ini".into(), origin: "source empty model state contract".into(),
            bytes: b"Object EmptyProp\nDraw=W3DModelDraw ModuleTag_01\nDefaultConditionState\nEnd\nConditionState=NIGHT\nModel=NONE\nEnd\nEnd\nEnd\n".to_vec(),
        }).unwrap();
        let draw = crate::skirmish_data::blocks(&file.declarations[0].lines, 0, "Draw").unwrap()[0];
        let assets = VirtualAssets::from_layers(Vec::new());
        for flags in [BTreeSet::new(), ["NIGHT".into()].into()] {
            let model =
                crate::skirmish_data::conditional_draw_model(&assets, draw, &flags).unwrap();
            assert!(model.meshes.is_empty() && model.hierarchy.is_none());
        }
    }

    #[test]
    fn global_model_environment_honors_map_time_follow_flags_and_raw_instance_values() {
        let path = std::env::temp_dir().join(format!("model-environment-{}", std::process::id()));
        std::fs::create_dir_all(path.join("data/ini")).unwrap();
        std::fs::write(
            path.join("data/ini/gamedata.ini"),
            b"GameData\nTimeOfDay=NIGHT\nWeather=SNOWY\nForceModelsToFollowTimeOfDay=No\nEnd\n",
        )
        .unwrap();
        let assets = VirtualAssets::from_layers(vec![Layer::Loose(path.clone())]);
        let environment = load(&assets, Some(2)).unwrap();
        assert_eq!(environment.night, None);
        assert_eq!(environment.snow, Some(true));
        let record = MapObject {
            template: "WeatherProp".into(),
            position: [0.0; 3],
            angle: 0.0,
            flags: 0,
            properties: [
                ("objectTime".into(), MapValue::Int(2)),
                ("objectWeather".into(), MapValue::Int(1)),
            ]
            .into(),
        };
        assert_eq!(
            conditions(environment, &record).unwrap(),
            ["NIGHT".into()].into()
        );
        std::fs::write(path.join("data/ini/gamedata.ini"), b"GameData\nEnd\n").unwrap();
        let environment = load(&assets, Some(4)).unwrap();
        assert_eq!(environment.night, Some(true));
        assert_eq!(environment.snow, Some(false));
        std::fs::write(
            path.join("data/ini/gamedata.ini"),
            b"GameData\nForceModelsToFollowWeather=Perhaps\nEnd\n",
        )
        .unwrap();
        assert!(load(&assets, Some(1)).is_err());
        std::fs::remove_dir_all(path).unwrap();
    }

    #[ignore = "requires original game installation"]
    #[test]
    fn same_static_template_day_and_night_placements_select_distinct_original_models() {
        let root = generals_assets::game_root().unwrap();
        let assets = VirtualAssets::for_zero_hour(
            root.join("GameData/Command and Conquer Generals"),
            root.join("GameData/Command and Conquer Generals Zero Hour"),
        ).unwrap().with_map_ini(vec![Asset {
            path: "data/ini/object/environment-prop.ini".into(), origin: "custom model environment declaration".into(),
            bytes: b"Object EnvironmentProp\nKindOf=PROP\nDraw=W3DModelDraw ModuleTag_01\nDefaultConditionState\nModel=ZBSupplyWH\nEnd\nConditionState=NIGHT\nModel=ZBSupplyWH_N\nEnd\nEnd\nEnd\n".to_vec(),
        }]).unwrap();
        let mut map = generals_assets::map::MapData::parse(
            &assets.read(crate::playtest::MAP_NAME).unwrap().bytes,
        )
        .unwrap();
        let mut data = crate::skirmish_data::load(&assets, &map.objects).unwrap();
        for (time, x) in [(1, 128.0), (2, 178.0)] {
            map.objects.push(MapObject {
                template: "EnvironmentProp".into(),
                position: [x, 128.0, 0.0],
                angle: 0.0,
                flags: 0,
                properties: [("objectTime".into(), MapValue::Int(time))].into(),
            });
        }
        let terrain = crate::terrain::Terrain::new(map.heightmap, map.tiles, true, true).unwrap();
        let (_, objects) = super::super::load(
            &assets,
            &map.objects,
            &terrain,
            &data.types,
            &mut data.models,
            Some(4),
        )
        .unwrap();
        let indices = [128.0_f32, 178.0].map(|x| {
            objects
                .0
                .iter()
                .find(|object| {
                    object.position[0].to_bits() == x.to_bits()
                        && object.position[1].to_bits() == 128.0_f32.to_bits()
                })
                .unwrap()
                .model_index
        });
        assert_ne!(
            indices[0], indices[1],
            "template cache must include effective native conditions"
        );
        for (index, name) in indices.into_iter().zip(["ZBSupplyWH", "ZBSupplyWH_N"]) {
            let expected = generals_assets::w3d::Model::load(&assets, name).unwrap();
            let actual = &data.models[index];
            assert!(!actual.meshes.is_empty());
            assert_eq!(
                actual
                    .meshes
                    .iter()
                    .map(|mesh| &mesh.name)
                    .collect::<Vec<_>>(),
                expected
                    .meshes
                    .iter()
                    .map(|mesh| &mesh.name)
                    .collect::<Vec<_>>()
            );
        }
    }
}
