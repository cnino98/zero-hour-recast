//! SH 2bfaea60 `RailroadBehaviorModuleData`; `PhysicsBehavior` fields retain their own parser.
use super::super::{blocks, duration_frames, field, locomotor, scalar};
use crate::content::world_data::{RENDER_TO_SOURCE, SOURCE_TO_RENDER};
use generals_assets::content::Declaration;
use generals_sim::skirmish::railroad::Rules;
use std::{error::Error, sync::Arc};

pub(in crate::skirmish_data) fn dependencies<'a>(
    files: &'a [generals_assets::content::ContentFile],
    selected: &[&str],
) -> Result<Vec<&'a str>, Box<dyn Error>> {
    let mut result = Vec::new();
    for name in selected {
        let object = super::super::definition(files, "Object", name)?;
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
                    super::super::definition(files, "Object", name)?;
                    if !result.contains(&name.as_str()) {
                        result.push(name.as_str());
                    }
                }
            }
        }
    }
    Ok(result)
}

pub(in crate::skirmish_data) fn rules(
    object: &Declaration,
) -> Result<Option<Arc<Rules>>, Box<dyn Error>> {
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
    terrain: &crate::world::terrain::Terrain,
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
            terrain.sample(bevy::prelude::Vec2::from_array(position) * SOURCE_TO_RENDER)
                * RENDER_TO_SOURCE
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

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/skirmish_data/railroad/tests/installed_tests.rs"
    ));
}
