//! SH 2bfaea60 `RailroadBehaviorModuleData`; `PhysicsBehavior` fields retain their own parser.
use super::{blocks, duration_frames, field, locomotor, scalar};
use generals_assets::content::Declaration;
use generals_sim::skirmish::railroad::Rules;
use std::{error::Error, sync::Arc};

pub(super) fn dependencies<'a>(
    files: &'a [generals_assets::content::ContentFile],
    selected: &[&str],
) -> Result<Vec<&'a str>, Box<dyn Error>> {
    let mut result = Vec::new();
    for name in selected {
        let object = super::definition(files, "Object", name)?;
        for module in blocks(&object.lines, 0, "Behavior")?
            .into_iter()
            .filter(|module| {
                module[0]
                    .tokens
                    .get(1)
                    .is_some_and(|name| name == "RailroadBehavior")
            })
        {
            for line in module.iter().filter(|line| {
                line.depth == Some(1)
                    && line
                        .tokens
                        .first()
                        .is_some_and(|name| name == "CarriageTemplateName")
            }) {
                for name in line
                    .tokens
                    .iter()
                    .skip(1)
                    .filter(|name| !name.eq_ignore_ascii_case("NONE"))
                {
                    super::definition(files, "Object", name)?;
                    if !result.contains(&name.as_str()) {
                        result.push(name.as_str());
                    }
                }
            }
        }
    }
    Ok(result)
}

pub(super) fn rules(object: &Declaration) -> Result<Option<Arc<Rules>>, Box<dyn Error>> {
    let modules = blocks(&object.lines, 0, "Behavior")?;
    let Some(module) = modules.iter().find(|module| {
        module[0]
            .tokens
            .get(1)
            .is_some_and(|name| name == "RailroadBehavior")
    }) else {
        return Ok(None);
    };
    if modules
        .iter()
        .filter(|module| {
            module[0]
                .tokens
                .get(1)
                .is_some_and(|name| name == "RailroadBehavior")
        })
        .count()
        != 1
    {
        return Err("Multiple RailroadBehavior modules require separate train state".into());
    }
    let text = |name| -> Result<String, Box<dyn Error>> {
        Ok(field(module, 1, name)
            .map(scalar)
            .transpose()?
            .unwrap_or("")
            .to_owned())
    };
    let real = |name, default| locomotor::signed_real(module, 1, name, default);
    let mut carriages = Vec::new();
    for line in module.iter().filter(|line| {
        line.depth == Some(1)
            && line
                .tokens
                .first()
                .is_some_and(|name| name == "CarriageTemplateName")
    }) {
        carriages.extend(line.tokens.iter().skip(1).cloned());
    }
    Ok(Some(Arc::new(Rules {
        locomotive: match field(module, 1, "IsLocomotive").map(scalar).transpose()? {
            None => false,
            Some(value) if value.eq_ignore_ascii_case("Yes") => true,
            Some(value) if value.eq_ignore_ascii_case("No") => false,
            Some(_) => return Err("Invalid railroad IsLocomotive".into()),
        },
        path_prefix: text("PathPrefixName")?,
        crash_template: text("CrashFXTemplateName")?,
        carriages,
        boarding_speed: real("RunningGarrisonSpeedMax", 1.0)?,
        kill_speed: real("KillSpeedMin", 1.0)?,
        speed_max: real("SpeedMax", 4.0)?,
        acceleration: real("Acceleration", 1.01)?,
        braking: real("Braking", 0.99)?,
        friction: real("Friction", 0.97)?,
        station_frames: field(module, 1, "WaitAtStationTime")
            .map(duration_frames)
            .transpose()?
            .unwrap_or(150),
        running_sound: text("RunningSound")?,
        clack_sound: text("ClicketyClackSound")?,
        whistle_sound: text("WhistleSound")?,
        big_impact_sound: text("BigMetalBounceSound")?,
        small_impact_sound: text("SmallMetalBounceSound")?,
        meaty_impact_sound: text("MeatyBounceSound")?,
    })))
}

pub fn validate_map(
    graph: &generals_sim::skirmish::OpponentMap,
    records: &[generals_assets::map::MapObject],
    types: &[generals_sim::skirmish::UnitType],
    terrain: &crate::terrain::Terrain,
) -> Result<(), Box<dyn Error>> {
    for record in records {
        if !types
            .iter()
            .find(|unit| unit.name == record.template)
            .and_then(|unit| unit.railroad.as_ref())
            .is_some_and(|rules| rules.locomotive)
        {
            continue;
        }
        let mut nearest = 99_999.9;
        let mut anchor = None;
        let ground = |position: [f32; 2]| {
            terrain.sample(bevy::prelude::Vec2::from_array(position) * 0.1) * 10.0
        };
        let source_z = record.position[2] + ground([record.position[0], record.position[1]]);
        for (index, point) in graph.waypoints.iter().enumerate() {
            let dx = point.position[0] - record.position[0];
            let dy = point.position[1] - record.position[1];
            let dz = ground(point.position) - source_z;
            let squared = [dx, dy, dz].map(|value| value * value);
            let distance = (squared[0] + squared[1] + squared[2]).sqrt();
            if distance < nearest {
                nearest = distance;
                anchor = Some(index);
            }
        }
        let Some(anchor) = anchor else {
            continue;
        };
        let mut visited = Vec::new();
        let mut cursor = anchor;
        let mut has_extent = false;
        loop {
            visited.push(cursor);
            let Some(next) = graph.waypoints[cursor]
                .links
                .first()
                .and_then(|id| graph.waypoints.iter().position(|point| point.id == *id))
            else {
                break;
            };
            has_extent |= graph.waypoints[next]
                .position
                .iter()
                .zip(graph.waypoints[cursor].position)
                .any(|(&left, right)| left.partial_cmp(&right) != Some(std::cmp::Ordering::Equal));
            if next == anchor {
                if !has_extent {
                    return Err("Looping railroad track has zero length".into());
                }
                break;
            }
            if visited.contains(&next) {
                return Err("Railroad first-link cycle does not return to its anchor".into());
            }
            cursor = next;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use generals_assets::{content, virtual_assets::Asset};

    #[ignore = "requires original game installation"]
    #[test]
    fn original_alpine_consist_moves_into_playable_area_during_its_first_route() {
        use generals_sim::skirmish::OpponentDifficulty;

        let root = generals_assets::game_root().unwrap();
        let path = "maps/alpine assault/alpine assault.map";
        let assets = crate::content_overlay::assets(&root, None).unwrap();
        let map = generals_assets::map::MapData::parse(&assets.read(path).unwrap().bytes).unwrap();
        let rules = crate::opponent_data::load(&assets, &map).unwrap();
        let fixture = crate::playtest::map_fixture::Fixture::load(&root, path).unwrap();
        let extent = [
            f32::from(fixture.terrain().width) * 10.0,
            f32::from(fixture.terrain().height) * 10.0,
        ];
        let mut game = fixture.into_simulation().unwrap();
        game.configure_opponent(rules, 1, OpponentDifficulty::Easy)
            .unwrap();
        game.step();
        let train: Vec<_> = game
            .entities
            .iter()
            .enumerate()
            .filter(|(_, actor)| game.catalog[actor.type_index].railroad.is_some())
            .map(|(id, _)| (id, game.object_position(id)))
            .collect();
        assert_eq!(train.len(), 13);
        // Original Alpine's first-link XYZ loop is 19,456.514 units. SpeedMax=5
        // plus the conservative 250-frame acceleration allowance gives 4,143.
        // The native capture needs the complete consist inside this margin.
        let mut entered = false;
        while game.tick < 4_143 {
            let previous_frame = game.tick;
            game.step();
            assert!(
                game.tick > previous_frame,
                "match stopped before train entry"
            );
            for &(id, _) in &train {
                let actor = &game.entities[id];
                assert_eq!(
                    actor.health.to_bits(),
                    actor.max_health.to_bits(),
                    "train actor {id} damaged at frame {}",
                    game.tick
                );
            }
            entered = train.iter().all(|&(id, _)| {
                let position = game.object_position(id);
                (0..2).all(|axis| position[axis] > 100.0 && position[axis] < extent[axis] - 100.0)
            });
            if entered {
                break;
            }
        }
        assert!(entered, "original train never entered playable bounds");
        for (id, initial) in train {
            assert_ne!(
                game.object_position(id).map(f32::to_bits),
                initial.map(f32::to_bits)
            );
        }
    }

    #[test]
    fn native_carriage_append_preserves_repeated_templates_and_station_milliseconds() {
        let file = content::scan(Asset {
            path: "railroad.ini".into(), origin: "RailroadBehavior parser regression".into(),
            bytes: b"Object Engine\nBehavior = RailroadBehavior Train\nIsLocomotive = Yes\nWaitAtStationTime = 10000\nCarriageTemplateName = Coal Coal\nCarriageTemplateName = Flat\nEnd\nEnd\n".to_vec(),
        }).unwrap();
        let rules = rules(&file.declarations[0]).unwrap().unwrap();
        assert!(rules.locomotive);
        assert_eq!(rules.carriages, ["Coal", "Coal", "Flat"]);
        assert_eq!(rules.station_frames, 300);
    }

    #[test]
    fn ordinary_carriage_defaults_and_explicit_no_do_not_become_locomotives() {
        for setting in ["", "IsLocomotive = No\n"] {
            let file = content::scan(Asset {
                path: "railroad.ini".into(),
                origin: "native carriage module regression".into(),
                bytes: format!(
                    "Object Car\nBehavior = RailroadBehavior Train\n{setting}End\nEnd\n"
                )
                .into_bytes(),
            })
            .unwrap();
            assert!(!rules(&file.declarations[0]).unwrap().unwrap().locomotive);
        }
    }

    #[ignore = "requires original game installation"]
    #[test]
    fn alpine_engine_original_dependency_chain_retains_twelve_ungarrisonable_cars() {
        let root = generals_assets::game_root().unwrap();
        let assets = generals_assets::virtual_assets::VirtualAssets::for_zero_hour(
            root.join("GameData/Command and Conquer Generals"),
            root.join("GameData/Command and Conquer Generals Zero Hour"),
        )
        .unwrap();
        let files = crate::skirmish_data::source_files::metadata_baseline(&assets).unwrap();
        let engine = super::super::definition(&files, "Object", "TrainEngineAlpine").unwrap();
        let rules = rules(engine).unwrap().unwrap();
        assert_eq!(rules.carriages.len(), 12);
        assert_eq!(
            rules
                .carriages
                .iter()
                .filter(|name| *name == "TrainCoal")
                .count(),
            5
        );
        assert_eq!(rules.carriages.last().unwrap(), "TrainCabUngarrisonable");
        let dependencies = dependencies(&files, &["TrainEngineAlpine"]).unwrap();
        assert_eq!(
            dependencies,
            [
                "TrainCoal",
                "TrainCarFlat",
                "TrainTank",
                "TrainCabUngarrisonable"
            ]
        );
    }
    #[ignore = "requires original game installation"]
    #[test]
    fn original_alpine_track_admits_and_nonanchor_custom_cycles_reject() {
        let root = generals_assets::game_root().unwrap();
        let assets = generals_assets::virtual_assets::VirtualAssets::for_zero_hour(
            root.join("GameData/Command and Conquer Generals"),
            root.join("GameData/Command and Conquer Generals Zero Hour"),
        )
        .unwrap();
        let map = generals_assets::map::MapData::parse(
            &assets
                .read("maps/alpine assault/alpine assault.map")
                .unwrap()
                .bytes,
        )
        .unwrap();
        let data = crate::skirmish_data::load(&assets, &map.objects).unwrap();
        let mut graph = crate::opponent_data::map_data(&map).unwrap();
        let terrain = crate::terrain::Terrain::new(map.heightmap, map.tiles, true, true).unwrap();
        validate_map(&graph, &map.objects, &data.types, &terrain).unwrap();
        let train = map
            .objects
            .iter()
            .find(|record| record.template == "TrainEngineAlpine")
            .unwrap();
        graph.waypoints = (0..3)
            .map(|id| {
                let offset = f32::from(u16::try_from(id).unwrap()) * 10.0;
                generals_sim::skirmish::AiWaypoint {
                    id,
                    name: format!("Train{id}"),
                    labels: Vec::new(),
                    position: [train.position[0] + offset, train.position[1]],
                    links: vec![if id == 2 { 1 } else { id + 1 }],
                    bidirectional: false,
                }
            })
            .collect();
        assert!(
            validate_map(&graph, &map.objects, &data.types, &terrain)
                .unwrap_err()
                .to_string()
                .contains("first-link cycle")
        );
        graph.waypoints[2].links = vec![0];
        validate_map(&graph, &map.objects, &data.types, &terrain).unwrap();
        for point in &mut graph.waypoints {
            point.position = [train.position[0], train.position[1]];
        }
        assert!(
            validate_map(&graph, &map.objects, &data.types, &terrain)
                .unwrap_err()
                .to_string()
                .contains("zero length")
        );
    }
}
