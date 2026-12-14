//! Original SCB script lists, groups, conditions, actions and team dictionaries.
//!
//! `SuperHackers` 2bfaea60: `Scripts.cpp` chunk readers and `SidesList.cpp`.
//! Unknown operation names and parameter types are retained for the interpreter
//! to reject explicitly; parsing a script does not claim its behavior is ported.

use std::collections::BTreeMap;

// ScriptAction/Parameter serialized admission limits and native parameter enum.
const MAX_SCRIPT_LISTS: usize = 16;
const MAX_SCRIPT_PLAYERS: i32 = 16;
const MAX_CALL_PARAMETERS: i32 = 12;
const PARAM_COORD3D: i32 = 16;
const PARAM_OBJECT_TYPE: i32 = 15;
const PARAM_UPGRADE: i32 = 32;
mod map;
pub use map::{MapBuildEntry, MapScripts, MapSide, map_scripts};

use crate::{
    AssetError,
    binary::Reader,
    heightmap::read_symbols,
    map::{Chunk, MapValue, ascii, finish, integer, read_chunk, read_dict, real},
};

pub struct ScriptBundle {
    pub players: Vec<ScriptPlayer>,
    pub teams: Vec<BTreeMap<String, MapValue>>,
    pub lists: Vec<ScriptList>,
    pub unparsed_chunks: Vec<String>,
}

pub struct ScriptPlayer {
    pub name: String,
    pub properties: BTreeMap<String, MapValue>,
}

pub struct ScriptList {
    pub scripts: Vec<Script>,
    pub groups: Vec<ScriptGroup>,
}

pub struct ScriptGroup {
    pub name: String,
    pub active: bool,
    pub subroutine: bool,
    pub scripts: Vec<Script>,
}

pub struct Script {
    pub name: String,
    pub active: bool,
    pub one_shot: bool,
    /// Easy, normal and hard, in serialized source order.
    pub difficulty: [bool; 3],
    pub subroutine: bool,
    pub delay_seconds: i32,
    /// Each inner list is AND; the outer list is OR, in file order.
    pub conditions: Vec<Vec<ScriptCall>>,
    pub actions: Vec<ScriptCall>,
    pub false_actions: Vec<ScriptCall>,
}

pub struct ScriptCall {
    pub id: i32,
    pub name: Option<String>,
    pub parameters: Vec<ScriptParameter>,
}

/// Source parameters carry all three scalar slots, except COORD3D (type 16).
pub struct ScriptParameter {
    pub kind: i32,
    pub integer: i32,
    pub real: f32,
    pub text: String,
    pub position: Option<[f32; 3]>,
}

impl ScriptBundle {
    /// Read the original uncompressed skirmish script bundle.
    ///
    /// # Errors
    /// Rejects invalid chunk bounds, symbols, strings, counts and versions.
    pub fn parse(bytes: &[u8]) -> Result<Self, AssetError> {
        let mut reader = Reader::new(bytes);
        if reader.take(4)? != b"CkMp" {
            return Err(AssetError::Invalid("script bundle has no CkMp signature"));
        }
        let symbols = read_symbols(&mut reader)?;
        let mut players = None;
        let mut teams = None;
        let mut lists = None;
        let mut unparsed_chunks = Vec::new();
        while !reader.is_empty() {
            let chunk = read_chunk(&mut reader, &symbols)?;
            match chunk.name {
                "ScriptsPlayers" if players.is_none() => {
                    players = Some(read_players(&chunk, &symbols)?);
                }
                "ScriptTeams" if teams.is_none() => {
                    if chunk.version != 1 {
                        return Err(AssetError::Invalid("unsupported script teams version"));
                    }
                    let mut data = Reader::new(chunk.bytes);
                    let mut entries = Vec::new();
                    while !data.is_empty() {
                        entries.push(read_dict(&mut data, &symbols)?);
                    }
                    teams = Some(entries);
                }
                "PlayerScriptsList" if lists.is_none() => {
                    if chunk.version != 5 {
                        return Err(AssetError::Invalid("unsupported script bundle version"));
                    }
                    let mut data = Reader::new(chunk.bytes);
                    let mut entries = Vec::new();
                    while !data.is_empty() {
                        let list = read_chunk(&mut data, &symbols)?;
                        if list.name != "ScriptList"
                            || list.version != 1
                            || entries.len() >= MAX_SCRIPT_LISTS
                        {
                            return Err(AssetError::Invalid("invalid player script list"));
                        }
                        entries.push(read_list(list.bytes, &symbols)?);
                    }
                    lists = Some(entries);
                }
                "ScriptsPlayers" | "ScriptTeams" | "PlayerScriptsList" => {
                    return Err(AssetError::Invalid("duplicate script bundle chunk"));
                }
                name => unparsed_chunks.push(name.to_owned()),
            }
        }
        let players = players.ok_or(AssetError::Invalid("script bundle has no players"))?;
        let lists = lists.ok_or(AssetError::Invalid("script bundle has no script lists"))?;
        if players.len() != lists.len() {
            return Err(AssetError::Invalid("script player/list count differs"));
        }
        Ok(Self {
            players,
            teams: teams.unwrap_or_default(),
            lists,
            unparsed_chunks,
        })
    }
}

fn read_players(
    chunk: &Chunk<'_, '_>,
    symbols: &BTreeMap<u32, String>,
) -> Result<Vec<ScriptPlayer>, AssetError> {
    if !(1..=2).contains(&chunk.version) {
        return Err(AssetError::Invalid("unsupported script player version"));
    }
    let mut reader = Reader::new(chunk.bytes);
    let dictionaries = chunk.version >= 2 && integer(&mut reader)? != 0;
    let count = integer(&mut reader)?;
    if !(0..=MAX_SCRIPT_PLAYERS).contains(&count) {
        return Err(AssetError::Invalid("invalid script player count"));
    }
    let mut players = Vec::new();
    for _ in 0..count {
        players.push(ScriptPlayer {
            name: ascii(&mut reader)?,
            properties: if dictionaries {
                read_dict(&mut reader, symbols)?
            } else {
                BTreeMap::new()
            },
        });
    }
    finish(&reader)?;
    Ok(players)
}

fn read_list(bytes: &[u8], symbols: &BTreeMap<u32, String>) -> Result<ScriptList, AssetError> {
    let mut reader = Reader::new(bytes);
    let mut scripts = Vec::new();
    let mut groups = Vec::new();
    while !reader.is_empty() {
        let chunk = read_chunk(&mut reader, symbols)?;
        match chunk.name {
            "Script" => scripts.push(read_script(&chunk, symbols)?),
            "ScriptGroup" => {
                if !(1..=2).contains(&chunk.version) {
                    return Err(AssetError::Invalid("unsupported script group version"));
                }
                let mut data = Reader::new(chunk.bytes);
                let name = ascii(&mut data)?;
                let active = data.byte()? != 0;
                let subroutine = chunk.version >= 2 && data.byte()? != 0;
                let mut group_scripts = Vec::new();
                while !data.is_empty() {
                    let script = read_chunk(&mut data, symbols)?;
                    if script.name != "Script" {
                        return Err(AssetError::Invalid("unexpected script group child"));
                    }
                    group_scripts.push(read_script(&script, symbols)?);
                }
                groups.push(ScriptGroup {
                    name,
                    active,
                    subroutine,
                    scripts: group_scripts,
                });
            }
            _ => return Err(AssetError::Invalid("unexpected script list child")),
        }
    }
    Ok(ScriptList { scripts, groups })
}

fn read_script(
    chunk: &Chunk<'_, '_>,
    symbols: &BTreeMap<u32, String>,
) -> Result<Script, AssetError> {
    if !(1..=2).contains(&chunk.version) {
        return Err(AssetError::Invalid("unsupported script version"));
    }
    let mut reader = Reader::new(chunk.bytes);
    let name = ascii(&mut reader)?;
    for _ in 0..3 {
        ascii(&mut reader)?; // Editor comments have no runtime effect.
    }
    let mut script = Script {
        name,
        active: reader.byte()? != 0,
        one_shot: reader.byte()? != 0,
        difficulty: [
            reader.byte()? != 0,
            reader.byte()? != 0,
            reader.byte()? != 0,
        ],
        subroutine: reader.byte()? != 0,
        delay_seconds: if chunk.version >= 2 {
            integer(&mut reader)?
        } else {
            0
        },
        conditions: Vec::new(),
        actions: Vec::new(),
        false_actions: Vec::new(),
    };
    while !reader.is_empty() {
        let child = read_chunk(&mut reader, symbols)?;
        match child.name {
            "OrCondition" => {
                if child.version != 1 {
                    return Err(AssetError::Invalid("unsupported OR condition version"));
                }
                let mut data = Reader::new(child.bytes);
                let mut conditions = Vec::new();
                while !data.is_empty() {
                    let condition = read_chunk(&mut data, symbols)?;
                    if condition.name != "Condition" {
                        return Err(AssetError::Invalid("unexpected OR condition child"));
                    }
                    conditions.push(read_call(&condition, symbols, 4)?);
                }
                script.conditions.push(conditions);
            }
            "ScriptAction" => script.actions.push(read_call(&child, symbols, 2)?),
            "ScriptActionFalse" => script.false_actions.push(read_call(&child, symbols, 2)?),
            _ => return Err(AssetError::Invalid("unexpected script child")),
        }
    }
    Ok(script)
}

fn read_call(
    chunk: &Chunk<'_, '_>,
    symbols: &BTreeMap<u32, String>,
    named_version: u16,
) -> Result<ScriptCall, AssetError> {
    if !(1..=named_version).contains(&chunk.version) {
        return Err(AssetError::Invalid("unsupported script call version"));
    }
    let mut reader = Reader::new(chunk.bytes);
    let id = integer(&mut reader)?;
    let name = if chunk.version >= named_version {
        let key = reader.le_u32()?;
        if key & crate::map::DICT_TYPE_MASK != crate::map::DICT_ASCII {
            return Err(AssetError::Invalid("script name key has wrong type"));
        }
        Some(
            symbols
                .get(&(key >> crate::map::DICT_TYPE_BITS))
                .ok_or(AssetError::Invalid("unknown script name key"))?
                .clone(),
        )
    } else {
        None
    };
    let count = integer(&mut reader)?;
    if !(0..=MAX_CALL_PARAMETERS).contains(&count) {
        return Err(AssetError::Invalid("invalid script parameter count"));
    }
    let mut parameters = Vec::new();
    for _ in 0..count {
        let kind = integer(&mut reader)?;
        let mut parameter = ScriptParameter {
            kind,
            integer: 0,
            real: 0.0,
            text: String::new(),
            position: None,
        };
        if kind == PARAM_COORD3D {
            parameter.position = Some([real(&mut reader)?, real(&mut reader)?, real(&mut reader)?]);
        } else {
            parameter.integer = integer(&mut reader)?;
            parameter.real = real(&mut reader)?;
            parameter.text = ascii(&mut reader)?;
            // Original loader migrations for old editor template names.
            if kind == PARAM_OBJECT_TYPE
                && let Some(suffix) = parameter.text.strip_prefix("Fundamentalist")
            {
                parameter.text = format!("GLA{suffix}");
            }
            if kind == PARAM_UPGRADE
                && matches!(
                    parameter.text.as_str(),
                    "Upgrade_AmericaRangerCaptureBuilding"
                        | "Upgrade_ChinaRedguardCaptureBuilding"
                        | "Upgrade_GLARebelCaptureBuilding"
                )
            {
                "Upgrade_InfantryCaptureBuilding".clone_into(&mut parameter.text);
            }
        }
        parameters.push(parameter);
    }
    finish(&reader)?;
    Ok(ScriptCall {
        id,
        name,
        parameters,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scalar(kind: i32, text: &str) -> Vec<u8> {
        let mut bytes = kind.to_le_bytes().to_vec();
        bytes.extend(42_i32.to_le_bytes());
        bytes.extend(1.25_f32.to_le_bytes());
        bytes.extend(u16::try_from(text.len()).unwrap().to_le_bytes());
        bytes.extend(text.as_bytes());
        bytes
    }

    #[test]
    fn unknown_calls_keep_parameter_slots_and_coordinate_alignment() {
        let symbols = BTreeMap::from([(1, String::from("FutureOperation"))]);
        let mut bytes = 999_i32.to_le_bytes().to_vec();
        bytes.extend(259_u32.to_le_bytes());
        bytes.extend(3_i32.to_le_bytes());
        bytes.extend(scalar(15, "FundamentalistInfantryRebel"));
        bytes.extend(16_i32.to_le_bytes());
        for position in [12.0_f32, -3.0, 7.0] {
            bytes.extend(position.to_le_bytes());
        }
        bytes.extend(scalar(32, "Upgrade_GLARebelCaptureBuilding"));
        let call = read_call(
            &Chunk {
                name: "ScriptAction",
                version: 2,
                bytes: &bytes,
            },
            &symbols,
            2,
        )
        .unwrap();
        assert_eq!(call.id, 999);
        assert_eq!(call.name.as_deref(), Some("FutureOperation"));
        assert_eq!(call.parameters[0].text, "GLAInfantryRebel");
        assert_eq!(call.parameters[0].integer, 42);
        assert!((call.parameters[0].real - 1.25).abs() < f32::EPSILON);
        assert_eq!(call.parameters[1].position, Some([12.0, -3.0, 7.0]));
        assert_eq!(call.parameters[2].text, "Upgrade_InfantryCaptureBuilding");
        bytes.pop();
        assert!(matches!(
            read_call(
                &Chunk {
                    name: "ScriptAction",
                    version: 2,
                    bytes: &bytes
                },
                &symbols,
                2
            ),
            Err(AssetError::Invalid("truncated input"))
        ));
    }

    #[test]
    fn malformed_name_keys_and_parameter_counts_are_rejected() {
        let symbols = BTreeMap::from([(1, String::from("True"))]);
        for (key, count, expected) in [
            (258_u32, 0_i32, "script name key has wrong type"),
            (515, 0, "unknown script name key"),
            (259, -1, "invalid script parameter count"),
            (259, 13, "invalid script parameter count"),
        ] {
            let mut bytes = 0_i32.to_le_bytes().to_vec();
            bytes.extend(key.to_le_bytes());
            bytes.extend(count.to_le_bytes());
            assert!(
                matches!(read_call(&Chunk { name: "Condition", version: 4, bytes: &bytes }, &symbols, 4), Err(AssetError::Invalid(reason)) if reason == expected)
            );
        }
    }
}
