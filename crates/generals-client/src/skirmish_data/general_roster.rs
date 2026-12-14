//! Native starting objects, production command sets and their runtime closure.
use super::{blocks, definition, field, has_flag, scalar, source_files};
use generals_assets::{
    content::{self, ContentFile, Declaration},
    virtual_assets::VirtualAssets,
};
use generals_sim::skirmish::{Faction, Kind};
use std::{collections::BTreeMap, error::Error};

#[cfg(all(test, local_validation))]
mod earned_power_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/skirmish_data/general_roster/earned_power_tests.rs"
    ));
}
#[cfg(all(test, local_validation))]
mod nuke_carpet_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/skirmish_data/general_roster/nuke_carpet_tests.rs"
    ));
}
#[cfg(all(test, local_validation))]
mod power_runtime_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/skirmish_data/general_roster/power_runtime_tests.rs"
    ));
}
#[cfg(all(test, local_validation))]
mod tactical_mig_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/skirmish_data/general_roster/tactical_mig_tests.rs"
    ));
}
#[cfg(test)]
mod tests;
#[cfg(all(test, local_validation))]
mod usa_runtime_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/skirmish_data/general_roster/usa_runtime_tests.rs"
    ));
}

type Roster = Vec<(String, Faction, Kind)>;
type BoxError = Box<dyn Error>;

const FACTIONS: [Faction; 13] = [
    Faction::Civilian,
    Faction::Usa,
    Faction::China,
    Faction::Gla,
    Faction::UsaSuperweapon,
    Faction::UsaLaser,
    Faction::UsaAirForce,
    Faction::ChinaTank,
    Faction::ChinaInfantry,
    Faction::ChinaNuke,
    Faction::GlaToxin,
    Faction::GlaDemolition,
    Faction::GlaStealth,
];
// PlayerTemplate.cpp registers StartingUnit0 through StartingUnit9.
const STARTING_UNIT_COUNT: usize = 10;

/// Shell `GameLogic` retains the authored `PlayerTemplate` rather than skirmish slots.
pub(super) fn shell_factions(
    metadata: &generals_assets::scripts::MapScripts,
) -> Result<Vec<Faction>, BoxError> {
    let mut factions = Vec::new();
    for side in &metadata.sides {
        let name = match side.properties.get("playerFaction") {
            Some(generals_assets::map::MapValue::Ascii(name)) => name.as_str(),
            None => "",
            _ => return Err("Shell playerFaction must be text".into()),
        };
        if name.is_empty() {
            continue;
        }
        let faction = FACTIONS
            .into_iter()
            .find(|faction| faction.player_template().eq_ignore_ascii_case(name))
            .ok_or_else(|| format!("Unsupported shell PlayerTemplate {name}"))?;
        if faction != Faction::Civilian && !factions.contains(&faction) {
            factions.push(faction);
        }
    }
    Ok(factions)
}

pub(super) fn classify_shell(
    assets: &VirtualAssets,
    files: &[ContentFile],
    roster: &mut [(String, Faction, Kind)],
) -> Result<(), BoxError> {
    let players = [content::scan(assets.read("data/ini/playertemplate.ini")?)?];
    let sides = sides(&players)?;
    for (name, faction, kind) in roster {
        let object = definition(files, "Object", name)?;
        *faction = object_faction(object, &sides)?;
        *kind = object_kind(files, object)?;
    }
    Ok(())
}

pub(super) fn extend(
    assets: &VirtualAssets,
    factions: &[Faction],
    roster: &mut Roster,
) -> Result<(), BoxError> {
    if factions.is_empty() {
        return Ok(());
    }
    let players = [content::scan(assets.read("data/ini/playertemplate.ini")?)?];
    let sides = sides(&players)?;
    let original_count = roster.len();
    for faction in factions {
        if *faction == Faction::Civilian {
            return Err("Civilian has no playable starting roster".into());
        }
        let player = definition(&players, "PlayerTemplate", faction.player_template())?;
        for key in std::iter::once("StartingBuilding".to_owned())
            .chain((0..STARTING_UNIT_COUNT).map(|index| format!("StartingUnit{index}")))
        {
            if let Some(line) = field(&player.lines, 0, &key) {
                append(roster, scalar(line)?);
            }
        }
    }
    loop {
        let count = roster.len();
        let selected: Vec<_> = roster.iter().map(|(name, _, _)| name.as_str()).collect();
        let (files, _) = source_files::effective(assets, &selected)?;
        let commands = super::production::command_sets(&files)?;
        let mut additions = Vec::new();
        for name in &selected {
            additions.extend(children(
                &files,
                &commands,
                definition(&files, "Object", name)?,
            )?);
        }
        for name in additions {
            append(roster, &name);
        }
        // Keep the established projectile/OCL/death-object ordering and validation.
        let (files, _) = source_files::with_runtime_dependencies(assets, roster)?;
        for (name, faction, kind) in &mut roster[original_count..] {
            let object = definition(&files, "Object", name)?;
            *faction = object_faction(object, &sides)?;
            *kind = object_kind(&files, object)?;
        }
        if count == roster.len() {
            return Ok(());
        }
    }
}

fn append(roster: &mut Roster, name: &str) {
    if !name.is_empty()
        && !name.eq_ignore_ascii_case("NONE")
        && !roster.iter().any(|(existing, _, _)| existing == name)
    {
        roster.push((name.to_owned(), Faction::Civilian, Kind::Effect));
    }
}

fn sides(files: &[ContentFile]) -> Result<BTreeMap<String, Faction>, BoxError> {
    FACTIONS
        .into_iter()
        .map(|faction| {
            let player = definition(files, "PlayerTemplate", faction.player_template())?;
            Ok((super::text(&player.lines, 0, "Side")?.to_owned(), faction))
        })
        .collect()
}

fn object_faction(
    object: &Declaration,
    sides: &BTreeMap<String, Faction>,
) -> Result<Faction, BoxError> {
    let Some(side) = field(&object.lines, 0, "Side").map(scalar).transpose()? else {
        return Ok(Faction::Civilian);
    };
    sides
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(side))
        .map(|(_, faction)| *faction)
        .ok_or_else(|| format!("{}: unsupported authored Side {side}", object.name).into())
}

fn children(
    files: &[ContentFile],
    commands: &BTreeMap<String, Vec<String>>,
    object: &Declaration,
) -> Result<Vec<String>, BoxError> {
    let mut result = super::production::objects(files, object)?;
    for module in blocks(&object.lines, 0, "Behavior")? {
        match module[0].tokens.get(1).map(String::as_str) {
            Some("CommandSetUpgrade") => {
                // Native upgradeImplementation can install either authored set.
                for key in ["CommandSet", "CommandSetAlt"] {
                    if let Some(name) = field(module, 1, key).map(scalar).transpose()?
                        && !name.is_empty()
                        && !name.eq_ignore_ascii_case("NONE")
                    {
                        result.extend(
                            commands
                                .get(name)
                                .ok_or_else(|| {
                                    format!("{}: missing upgraded CommandSet {name}", object.name)
                                })?
                                .iter()
                                .cloned(),
                        );
                    }
                }
            }
            Some("SpawnBehavior") => {
                for line in module.iter().filter(|line| {
                    line.depth == Some(1)
                        && line
                            .tokens
                            .first()
                            .is_some_and(|key| key == "SpawnTemplateName")
                }) {
                    result.extend(line.tokens.iter().skip(1).cloned());
                }
            }
            _ => {}
        }
    }
    Ok(result)
}

fn object_kind(files: &[ContentFile], object: &Declaration) -> Result<Kind, BoxError> {
    let has = |flag| has_flag(&object.lines, "KindOf", flag);
    // These are port catalog categories, derived from original intrinsic flags.
    // More specific flags precede overlapping STRUCTURE/VEHICLE categories.
    for (flag, kind) in [
        ("PROJECTILE", Kind::Effect),
        ("CRATE", Kind::Crate),
        ("COMMANDCENTER", Kind::CommandCenter),
        ("DOZER", Kind::Builder),
        ("FS_SUPPLY_CENTER", Kind::SupplyCenter),
        ("FS_BARRACKS", Kind::Barracks),
        ("FS_FACTORY", Kind::Factory),
        ("FS_BASE_DEFENSE", Kind::Defense),
        ("DEMOTRAP", Kind::Defense),
        ("FS_POWER", Kind::PowerPlant),
        ("STRUCTURE", Kind::TechBuilding),
        ("HARVESTER", Kind::Harvester),
        ("INFANTRY", Kind::Infantry),
    ] {
        if has(flag) {
            return Ok(kind);
        }
    }
    if has("VEHICLE") || has("AIRCRAFT") {
        // AIUpdateModuleData::parseLocomotorSet recognizes None as an empty
        // set. Reuse the admitted ordered names rather than resolving the sentinel.
        let normal = super::locomotor::normal_set(&object.lines)?;
        if let Some(name) = normal.first() {
            let locomotor = definition(files, "Locomotor", name)?;
            if field(&locomotor.lines, 0, "Appearance")
                .map(scalar)
                .transpose()?
                == Some("TREADS")
            {
                return Ok(Kind::Tank);
            }
        }
        return Ok(Kind::Vehicle);
    }
    if has("PORTABLE_STRUCTURE") {
        return Ok(Kind::Vehicle);
    }
    Ok(Kind::Effect)
}
