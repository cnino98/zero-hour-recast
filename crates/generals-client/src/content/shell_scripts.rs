//! Admission of the original shell map's authored scripts and team recipes.
use generals_assets::{
    map::{MapObject, MapValue},
    scripts::{MapScripts, ScriptCall},
    virtual_assets::VirtualAssets,
};
use generals_sim::skirmish::{
    OpponentMap, UnitType,
    map_scripts::{Action, Condition, Group, Presentation, Script, ShellAction, ShellCondition},
};
use num_traits::ToPrimitive;
use std::{collections::BTreeMap, error::Error};
type BoxError = Box<dyn Error>;

pub fn load_startup(
    metadata: &MapScripts,
    catalog: &[UnitType],
    assets: &VirtualAssets,
) -> Result<crate::content::map_scripts::Startup, BoxError> {
    crate::content::map_scripts::startup::load_shell(metadata, catalog, assets)
}

fn text<'a>(properties: &'a BTreeMap<String, MapValue>, key: &str) -> Result<&'a str, BoxError> {
    match properties.get(key) {
        Some(MapValue::Ascii(value)) => Ok(value),
        None => Ok(""),
        _ => Err(format!("{key}: expected authored text").into()),
    }
}
fn integer(properties: &BTreeMap<String, MapValue>, key: &str) -> Result<i32, BoxError> {
    match properties.get(key) {
        Some(MapValue::Int(value)) => Ok(*value),
        None => Ok(0),
        _ => Err(format!("{key}: expected authored integer").into()),
    }
}
fn operation(call: &ScriptCall) -> Result<&str, BoxError> {
    // SH Scripts.h enums and ScriptEngine::init action/condition templates.
    let name = call
        .name
        .as_deref()
        .ok_or("Shell script lacks its native opcode name")?;
    let (id, kinds): (i32, &[i32]) = match name {
        "AUDIO_OVERRIDE_VOLUME_TYPE" => (220, &[12, 1]),
        "CALL_SUBROUTINE" => (10, &[13]),
        "CAMERA_MOD_LOOK_TOWARD" => (32, &[7]),
        "CONDITION_FALSE" => (0, &[]),
        "CONDITION_TRUE" => (3, &[]),
        "COUNTER" => (1, &[4, 6, 0]),
        "CREATE_NAMED_ON_TEAM_AT_WAYPOINT" => (40, &[14, 15, 3, 7]),
        "CREATE_REINFORCEMENT_TEAM" => (34, &[3, 7]),
        "DECREMENT_COUNTER" => (16, &[0, 4]),
        "DISABLE_BORDER_SHROUD" => (317, &[]),
        "DISABLE_SCRIPT" => (9, &[2]),
        "DISABLE_SPECIAL_POWER_DISPLAY" => (156, &[]),
        "ENABLE_SCRIPT" => (8, &[2]),
        "EVA_SET_ENABLED_DISABLED" => (293, &[8]),
        "FLAG" => (2, &[5, 8]),
        "INCREMENT_COUNTER" => (15, &[0, 4]),
        "MAP_REVEAL_ALL_PERM" => (229, &[11]),
        "MOVE_CAMERA_TO" => (14, &[7, 1, 1, 1, 1]),
        "MOVE_NAMED_UNIT_TO" => (38, &[14, 7]),
        "MUSIC_SET_TRACK" => (99, &[22, 8, 8]),
        "MUSIC_SET_VOLUME" => (144, &[1]),
        "NAMED_ATTACK_NAMED" => (39, &[14, 14]),
        "NAMED_DELETE" => (71, &[14]),
        "NAMED_EXIT_ALL" => (54, &[14]),
        "NAMED_FIRE_SPECIAL_POWER_AT_WAYPOINT" => (168, &[14, 30, 7]),
        "NAMED_FOLLOW_WAYPOINTS" => (56, &[14, 24]),
        "NAMED_KILL" => (73, &[14]),
        "NAMED_SET_HELD" => (225, &[14, 8]),
        "NAMED_USE_COMMANDBUTTON_ABILITY_AT_WAYPOINT" => (199, &[14, 33, 7]),
        "OPTIONS_SET_DRAWICON_UI_MODE" => (296, &[8]),
        "OPTIONS_SET_OCCLUSION_MODE" => (294, &[8]),
        "OPTIONS_SET_PARTICLE_CAP_MODE" => (297, &[8]),
        "PLAYER_ENABLE_UNIT_CONSTRUCTION" => (67, &[11]),
        "PLAYER_HAS_OBJECT_COMPARISON" => (57, &[11, 6, 0, 15]),
        "PLAYER_SET_RANKLEVELLIMIT" => (275, &[0]),
        "RADAR_FORCE_ENABLE" => (208, &[]),
        "SET_COUNTER" => (2, &[4, 0]),
        "SET_FLAG" => (1, &[5, 8]),
        "SET_MILLISECOND_TIMER" => (20, &[4, 1]),
        "SET_TIMER" => (6, &[4, 0]),
        "SOUND_DISABLE_TYPE" => (217, &[12]),
        "SOUND_SET_VOLUME" => (315, &[1]),
        "SPEECH_PLAY" => (83, &[21, 8]),
        "SPEECH_SET_VOLUME" => (316, &[1]),
        "TEAM_CREATED" => (25, &[3]),
        "TEAM_DELETE" => (72, &[3]),
        "TEAM_DESTROYED" => (8, &[3]),
        "TEAM_ENTER_NAMED" => (53, &[3, 14]),
        "TEAM_FOLLOW_WAYPOINTS" => (36, &[3, 24, 8]),
        "TEAM_GUARD" => (58, &[3]),
        "TEAM_GUARD_POSITION" => (202, &[3, 7]),
        "TEAM_HUNT" => (60, &[3]),
        "TEAM_MERGE_INTO_TEAM" => (93, &[3, 3]),
        "TEAM_PANIC" => (113, &[3, 24]),
        "TIMER_EXPIRED" => (4, &[4]),
        _ => return Err(format!("Untranslated shell opcode {name}").into()),
    };
    if call.id != id
        || call.parameters.len() != kinds.len()
        || call
            .parameters
            .iter()
            .zip(kinds)
            .any(|(parameter, kind)| parameter.kind != *kind)
    {
        return Err(
            format!("Shell opcode {name} disagrees with its native ID or parameter types").into(),
        );
    }
    Ok(name)
}
fn word(call: &ScriptCall, index: usize) -> Result<String, BoxError> {
    Ok(call
        .parameters
        .get(index)
        .ok_or("Missing shell string parameter")?
        .text
        .clone())
}
fn number(call: &ScriptCall, index: usize) -> Result<i32, BoxError> {
    Ok(call
        .parameters
        .get(index)
        .ok_or("Missing shell integer parameter")?
        .integer)
}
fn real(call: &ScriptCall, index: usize) -> Result<f32, BoxError> {
    let value = call
        .parameters
        .get(index)
        .ok_or("Missing shell real parameter")?
        .real;
    if !value.is_finite() {
        return Err("Nonfinite shell parameter".into());
    }
    Ok(value)
}
fn comparison(value: i32) -> Result<u8, BoxError> {
    match value {
        0..=5 => Ok(u8::try_from(value)?),
        _ => Err("Invalid source comparison".into()),
    }
}
fn template(catalog: &[UnitType], name: &str) -> Result<usize, BoxError> {
    catalog
        .iter()
        .position(|unit| unit.name == name)
        .ok_or_else(|| {
            format!("Shell script template {name} is absent from the mounted catalog").into()
        })
}
fn waypoint(
    records: &[MapObject],
    terrain: &crate::world::terrain::Terrain,
    name: &str,
) -> Result<[f32; 3], BoxError> {
    records
        .iter()
        .rev()
        .find(|object| object.waypoint_name() == Some(name))
        .map(|object| {
            [
                object.position[0],
                object.position[1],
                terrain.sample(
                    bevy::prelude::Vec2::new(object.position[0], object.position[1])
                        * crate::content::world_data::SOURCE_TO_RENDER,
                ) * crate::content::world_data::RENDER_TO_SOURCE,
            ]
        })
        .ok_or_else(|| format!("Shell waypoint {name} is absent").into())
}

pub fn load(
    metadata: &MapScripts,
    records: &[MapObject],
    catalog: &[UnitType],
    map: &OpponentMap,
    terrain: &crate::world::terrain::Terrain,
    assets: &VirtualAssets,
) -> Result<Vec<Script>, BoxError> {
    let lines = crate::content::opponent_data::ai_data(assets)?;
    let graph = std::sync::Arc::new(generals_sim::skirmish::WaypointRules {
        points: map.waypoints.clone(),
        group_fudge: crate::skirmish_data::number(&lines, 0, "SkirmishGroupFudgeDistance")?,
    });
    let mut scripts = Vec::new();
    // Inactive groups with no enable/group-subroutine reference never execute.
    // Retain all inactive scripts inside reachable groups: shell cycles enable them.
    let enabled: Vec<_> = metadata
        .script_lists
        .iter()
        .flat_map(|list| {
            list.scripts
                .iter()
                .chain(list.groups.iter().flat_map(|group| &group.scripts))
        })
        .flat_map(|script| script.actions.iter().chain(&script.false_actions))
        .filter(|call| {
            matches!(
                call.name.as_deref(),
                Some("ENABLE_SCRIPT" | "CALL_SUBROUTINE")
            )
        })
        .filter_map(|call| {
            call.parameters
                .first()
                .map(|parameter| parameter.text.as_str())
        })
        .collect();
    for (side, list) in metadata.script_lists.iter().enumerate() {
        let owner = metadata
            .sides
            .get(side)
            .map(|side| text(&side.properties, "playerName"))
            .transpose()?
            .unwrap_or("");
        for (source, group) in list.scripts.iter().map(|script| (script, None)).chain(
            list.groups
                .iter()
                .filter(|group| group.active || enabled.contains(&group.name.as_str()))
                .flat_map(|group| {
                    group
                        .scripts
                        .iter()
                        .map(move |script| (script, Some(group)))
                }),
        ) {
            let actions = |calls: &[ScriptCall]| {
                calls
                    .iter()
                    .map(|call| action(call, metadata, catalog, &graph, records, terrain))
                    .collect::<Result<Vec<_>, BoxError>>()
            };
            scripts.push(Script {
                owner: owner.into(),
                name: source.name.clone(),
                active: source.active,
                one_shot: source.one_shot,
                difficulty: source.difficulty,
                delay_frames: u32::try_from(source.delay_seconds)?
                    .checked_mul(30)
                    .ok_or("Shell evaluation delay overflow")?,
                subroutine: source.subroutine,
                group: group.map(|group| Group {
                    name: group.name.clone(),
                    active: group.active,
                    subroutine: group.subroutine,
                }),
                conditions: source
                    .conditions
                    .iter()
                    .map(|branch| branch.iter().map(|call| condition(call, catalog)).collect())
                    .collect::<Result<_, BoxError>>()?,
                actions: actions(&source.actions)
                    .map_err(|error| format!("{}: {error}", source.name))?,
                false_actions: actions(&source.false_actions)?,
            });
        }
    }
    Ok(scripts)
}

fn condition(call: &ScriptCall, catalog: &[UnitType]) -> Result<Condition, BoxError> {
    Ok(match operation(call)? {
        "CONDITION_TRUE" => Condition::True,
        "CONDITION_FALSE" => Condition::False,
        "FLAG" => Condition::Shell(ShellCondition::Flag(word(call, 0)?, number(call, 1)? != 0)),
        "COUNTER" => Condition::Counter(
            word(call, 0)?,
            comparison(number(call, 1)?)?,
            number(call, 2)?,
        ),
        "TIMER_EXPIRED" => Condition::TimerExpired(word(call, 0)?),
        "TEAM_DESTROYED" => Condition::Shell(ShellCondition::TeamDestroyed(word(call, 0)?)),
        "TEAM_CREATED" => Condition::Shell(ShellCondition::TeamCreated(word(call, 0)?)),
        "PLAYER_HAS_OBJECT_COMPARISON" => Condition::Shell(ShellCondition::PlayerObjects {
            player: word(call, 0)?,
            template: template(catalog, &word(call, 3)?)?,
            comparison: comparison(number(call, 1)?)?,
            count: number(call, 2)?,
        }),
        name => return Err(format!("Untranslated shell condition {name}").into()),
    })
}

fn action(
    call: &ScriptCall,
    metadata: &MapScripts,
    catalog: &[UnitType],
    graph: &std::sync::Arc<generals_sim::skirmish::WaypointRules>,
    records: &[MapObject],
    terrain: &crate::world::terrain::Terrain,
) -> Result<Action, BoxError> {
    let operation = operation(call)?;
    let shell = match operation {
        "SET_FLAG" => ShellAction::Flag(word(call, 0)?, number(call, 1)? != 0),
        "SET_COUNTER" => return Ok(Action::SetCounter(word(call, 0)?, number(call, 1)?)),
        "INCREMENT_COUNTER" => ShellAction::Increment(word(call, 1)?, number(call, 0)?),
        "DECREMENT_COUNTER" => {
            return Ok(Action::DecrementCounter(word(call, 1)?, number(call, 0)?));
        }
        "SET_TIMER" | "SET_MILLISECOND_TIMER" => ShellAction::Timer(word(call, 0)?, timer(call)?),
        "CALL_SUBROUTINE" => ShellAction::Subroutine(word(call, 0)?),
        "ENABLE_SCRIPT" | "DISABLE_SCRIPT" => {
            return Ok(Action::EnableScript(
                word(call, 0)?,
                operation == "ENABLE_SCRIPT",
            ));
        }
        "OPTIONS_SET_DRAWICON_UI_MODE" => return Ok(Action::DrawIconUi(number(call, 0)? != 0)),
        "PLAYER_ENABLE_UNIT_CONSTRUCTION" => {
            return Ok(Action::PlayerBuild(word(call, 0)?, true, true));
        }
        "MAP_REVEAL_ALL_PERM" => ShellAction::Reveal(word(call, 0)?),
        "PLAYER_SET_RANKLEVELLIMIT" => ShellAction::RankLimit(number(call, 0)?),
        "NAMED_KILL" => return Ok(Action::NamedKill(word(call, 0)?)),
        "NAMED_DELETE" => return Ok(Action::NamedDelete(word(call, 0)?)),
        "CREATE_NAMED_ON_TEAM_AT_WAYPOINT" => ShellAction::CreateNamed {
            name: word(call, 0)?,
            template: template(catalog, &word(call, 1)?)?,
            team: word(call, 2)?,
            position: waypoint(records, terrain, &word(call, 3)?)?,
        },
        "CREATE_REINFORCEMENT_TEAM" => reinforcement(call, metadata, catalog, records, terrain)?,
        "TEAM_HUNT" => ShellAction::Hunt(word(call, 0)?),
        "TEAM_DELETE" => ShellAction::DeleteTeam(word(call, 0)?),
        "TEAM_FOLLOW_WAYPOINTS" | "NAMED_FOLLOW_WAYPOINTS" => ShellAction::Follow {
            name: word(call, 0)?,
            team: operation == "TEAM_FOLLOW_WAYPOINTS",
            path: word(call, 1)?,
            as_team: operation == "TEAM_FOLLOW_WAYPOINTS" && number(call, 2)? != 0,
            graph: std::sync::Arc::clone(graph),
        },
        "TEAM_ENTER_NAMED" => ShellAction::Enter(word(call, 0)?, word(call, 1)?),
        "MOVE_NAMED_UNIT_TO" => {
            ShellAction::Move(word(call, 0)?, waypoint(records, terrain, &word(call, 1)?)?)
        }
        "NAMED_EXIT_ALL" => ShellAction::Exit(word(call, 0)?),
        "TEAM_MERGE_INTO_TEAM" => ShellAction::Merge(word(call, 0)?, word(call, 1)?),
        "TEAM_GUARD" => ShellAction::Guard(word(call, 0)?, None),
        "TEAM_GUARD_POSITION" => ShellAction::Guard(
            word(call, 0)?,
            Some(waypoint(records, terrain, &word(call, 1)?)?),
        ),
        "TEAM_PANIC" => {
            return Ok(Action::TeamPanic(
                word(call, 0)?,
                word(call, 1)?,
                graph
                    .points
                    .iter()
                    .map(|point| generals_sim::skirmish::AiWaypoint {
                        name: point.name.clone(),
                        id: point.id,
                        position: point.position,
                        labels: point.labels.clone(),
                        links: point.links.clone(),
                        bidirectional: point.bidirectional,
                    })
                    .collect(),
            ));
        }
        "NAMED_SET_HELD" => ShellAction::Held(word(call, 0)?, number(call, 1)? != 0),
        "NAMED_ATTACK_NAMED" => ShellAction::Attack(word(call, 0)?, word(call, 1)?),
        "NAMED_USE_COMMANDBUTTON_ABILITY_AT_WAYPOINT" | "NAMED_FIRE_SPECIAL_POWER_AT_WAYPOINT" => {
            ShellAction::Power {
                name: word(call, 0)?,
                power: word(call, 1)?,
                button: operation == "NAMED_USE_COMMANDBUTTON_ABILITY_AT_WAYPOINT",
                position: waypoint(records, terrain, &word(call, 2)?)?,
            }
        }
        _ => ShellAction::Presentation(presentation(call, records, terrain)?),
    };
    Ok(Action::Shell(shell))
}

fn reinforcement(
    call: &ScriptCall,
    metadata: &MapScripts,
    catalog: &[UnitType],
    records: &[MapObject],
    terrain: &crate::world::terrain::Terrain,
) -> Result<ShellAction, BoxError> {
    let name = word(call, 0)?;
    let team = metadata
        .teams
        .iter()
        .find(|team| text(team, "teamName").ok() == Some(name.as_str()))
        .ok_or("Reinforcement team absent")?;
    for key in ["teamTransport", "teamReinforcementOrigin"] {
        if !text(team, key)?.is_empty() {
            return Err(
                format!("Shell reinforcement {key} needs its transport/origin consumer").into(),
            );
        }
    }
    let mut units = Vec::new();
    for slot in 1..=7 {
        let count = u32::try_from(integer(team, &format!("teamUnitMaxCount{slot}"))?)?;
        if count != 0 {
            units.push((
                template(catalog, text(team, &format!("teamUnitType{slot}"))?)?,
                count,
            ));
        }
    }
    Ok(ShellAction::Reinforcement {
        team: name,
        units,
        position: waypoint(records, terrain, &word(call, 1)?)?,
    })
}

fn presentation(
    call: &ScriptCall,
    records: &[MapObject],
    terrain: &crate::world::terrain::Terrain,
) -> Result<Presentation, BoxError> {
    Ok(match operation(call)? {
        "MOVE_CAMERA_TO" => Presentation::CameraMove {
            destination: waypoint(records, terrain, &word(call, 0)?)?,
            milliseconds: (real(call, 1)? * 1000.0)
                .to_i32()
                .ok_or("Camera duration outside native integer range")?,
            shutter: (real(call, 2)? * 1000.0)
                .to_i32()
                .ok_or("Camera shutter outside native integer range")?,
            ease_in: real(call, 3)? * 1000.0,
            ease_out: real(call, 4)? * 1000.0,
        },
        "CAMERA_MOD_LOOK_TOWARD" => {
            Presentation::CameraLookToward(waypoint(records, terrain, &word(call, 0)?)?)
        }
        "SOUND_DISABLE_TYPE" => Presentation::SoundEnabled(word(call, 0)?, false),
        "DISABLE_BORDER_SHROUD" => Presentation::BorderShroud(false),
        "RADAR_FORCE_ENABLE" => Presentation::RadarEnabled(true),
        "EVA_SET_ENABLED_DISABLED" => Presentation::EvaEnabled(number(call, 0)? != 0),
        "OPTIONS_SET_OCCLUSION_MODE" => Presentation::OcclusionEnabled(number(call, 0)? != 0),
        "DISABLE_SPECIAL_POWER_DISPLAY" => Presentation::SpecialPowerDisplay(false),
        "OPTIONS_SET_PARTICLE_CAP_MODE" => Presentation::ParticleCap(number(call, 0)? != 0),
        "MUSIC_SET_TRACK" => Presentation::MusicTrack {
            name: word(call, 0)?,
            fade_out: number(call, 1)? != 0,
            fade_in: number(call, 2)? != 0,
        },
        "MUSIC_SET_VOLUME" => Presentation::MusicVolume(real(call, 0)?),
        "SOUND_SET_VOLUME" => Presentation::SoundVolume(real(call, 0)?),
        "SPEECH_SET_VOLUME" => Presentation::SpeechVolume(real(call, 0)?),
        "SPEECH_PLAY" => Presentation::Speech {
            name: word(call, 0)?,
            allow_overlap: number(call, 1)? != 0,
        },
        "AUDIO_OVERRIDE_VOLUME_TYPE" => Presentation::AudioVolume(word(call, 0)?, real(call, 1)?),
        name => return Err(format!("Untranslated shell action {name}").into()),
    })
}

/// Actual script/recipe object dependencies before the catalog is resolved.
pub fn templates(metadata: &MapScripts) -> Result<Vec<String>, BoxError> {
    let mut names = Vec::new();
    for team in &metadata.teams {
        for slot in 1..=7 {
            let name = text(team, &format!("teamUnitType{slot}"))?;
            if !name.is_empty() && !names.iter().any(|old| old == name) {
                names.push(name.to_owned());
            }
        }
    }
    for list in &metadata.script_lists {
        for script in list
            .scripts
            .iter()
            .chain(list.groups.iter().flat_map(|group| &group.scripts))
        {
            for call in script.actions.iter().chain(&script.false_actions) {
                if call.name.as_deref() == Some("CREATE_NAMED_ON_TEAM_AT_WAYPOINT") {
                    let name = word(call, 1)?;
                    if !names.contains(&name) {
                        names.push(name);
                    }
                }
            }
        }
    }
    Ok(names)
}

fn timer(call: &ScriptCall) -> Result<i32, BoxError> {
    if operation(call)? == "SET_TIMER" {
        return number(call, 1);
    }
    ((real(call, 1)? * 1000.0) * (30.0 / 1000.0))
        .ceil()
        .to_i32()
        .ok_or_else(|| "Shell timer out of native range".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shell_timer_opcodes_preserve_native_integer_frames_and_real_seconds() {
        let mut call = ScriptCall {
            id: 6,
            name: Some("SET_TIMER".into()),
            parameters: vec![
                generals_assets::scripts::ScriptParameter {
                    kind: 4,
                    integer: 0,
                    real: 0.0,
                    text: "Repeat".into(),
                    position: None,
                },
                generals_assets::scripts::ScriptParameter {
                    kind: 0,
                    integer: 120,
                    real: 0.0,
                    text: String::new(),
                    position: None,
                },
            ],
        };
        assert_eq!(timer(&call).unwrap(), 120);
        call.name = Some("SET_MILLISECOND_TIMER".into());
        call.id = 20;
        call.parameters[1].kind = 1;
        call.parameters[1].real = 10.0;
        assert_eq!(timer(&call).unwrap(), 300);
        call.parameters[1].real = 0.001;
        assert_eq!(timer(&call).unwrap(), 1);
        call.parameters[1].kind = 0;
        assert!(timer(&call).is_err());
        call.parameters[1].kind = 1;
        call.id = 6;
        assert!(timer(&call).is_err());
    }
}
