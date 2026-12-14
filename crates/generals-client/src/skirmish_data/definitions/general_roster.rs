//! Native starting objects, production command sets and their runtime closure.
use super::super::{blocks, definition, field, has_flag, scalar, source_files};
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
pub(in crate::skirmish_data) fn shell_factions(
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

pub(in crate::skirmish_data) fn classify_shell(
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

pub(in crate::skirmish_data) fn extend(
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
        let commands = super::super::production::command_sets(&files)?;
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
            Ok((
                super::super::text(&player.lines, 0, "Side")?.to_owned(),
                faction,
            ))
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
    let mut result = super::super::production::objects(files, object)?;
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
        let normal = super::super::locomotor::normal_set(&object.lines)?;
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

pub(in crate::skirmish_data) const ROSTER: &[(&str, Faction, Kind)] = &[
    ("AmericaCommandCenter", Faction::Usa, Kind::CommandCenter),
    ("AmericaVehicleDozer", Faction::Usa, Kind::Builder),
    ("AmericaSupplyCenter", Faction::Usa, Kind::SupplyCenter),
    ("AmericaBarracks", Faction::Usa, Kind::Barracks),
    ("AmericaWarFactory", Faction::Usa, Kind::Factory),
    ("AmericaAirfield", Faction::Usa, Kind::Factory),
    ("AmericaJetRaptor", Faction::Usa, Kind::Vehicle),
    ("AmericaJetStealthFighter", Faction::Usa, Kind::Vehicle),
    ("AmericaJetStealthHulk", Faction::Usa, Kind::Effect),
    ("AmericaJetAurora", Faction::Usa, Kind::Vehicle),
    ("AmericaVehicleComanche", Faction::Usa, Kind::Vehicle),
    ("AmericaPowerPlant", Faction::Usa, Kind::PowerPlant),
    ("AmericaStrategyCenter", Faction::Usa, Kind::TechBuilding),
    (
        "AmericaParticleCannonUplink",
        Faction::Usa,
        Kind::TechBuilding,
    ),
    ("AmericaSupplyDropZone", Faction::Usa, Kind::TechBuilding),
    ("AmericaInfantryRanger", Faction::Usa, Kind::Infantry),
    ("AmericaInfantryPathfinder", Faction::Usa, Kind::Infantry),
    ("AmericaInfantryColonelBurton", Faction::Usa, Kind::Infantry),
    ("RemoteC4Charge", Faction::Usa, Kind::Effect),
    ("TimedC4Charge", Faction::Usa, Kind::Effect),
    ("AmericaTankCrusader", Faction::Usa, Kind::Tank),
    ("AmericaTankPaladin", Faction::Usa, Kind::Tank),
    ("AmericaVehicleTomahawk", Faction::Usa, Kind::Vehicle),
    ("AmericaVehicleBattleDrone", Faction::Usa, Kind::Vehicle),
    ("AmericaVehicleHellfireDrone", Faction::Usa, Kind::Vehicle),
    ("AmericaVehicleScoutDrone", Faction::Usa, Kind::Vehicle),
    ("AmericaVehicleSentryDrone", Faction::Usa, Kind::Vehicle),
    ("AmericaVehicleSentryDroneHulk", Faction::Usa, Kind::Effect),
    ("AmericaTankMicrowave", Faction::Usa, Kind::Tank),
    ("AmericaTankAvenger", Faction::Usa, Kind::Vehicle),
    ("AmericaTankAvengerLaserTurret", Faction::Usa, Kind::Vehicle),
    ("AmericaVehicleChinook", Faction::Usa, Kind::Harvester),
    (
        "AmericaInfantryMissileDefender",
        Faction::Usa,
        Kind::Infantry,
    ),
    ("AmericaVehicleHumvee", Faction::Usa, Kind::Vehicle),
    ("AmericaVehicleHumveeDeadHull", Faction::Usa, Kind::Effect),
    ("AmericaVehicleMedic", Faction::Usa, Kind::Vehicle),
    ("ChinaCommandCenter", Faction::China, Kind::CommandCenter),
    ("ChinaVehicleDozer", Faction::China, Kind::Builder),
    ("ChinaSupplyCenter", Faction::China, Kind::SupplyCenter),
    ("ChinaBarracks", Faction::China, Kind::Barracks),
    ("ChinaWarFactory", Faction::China, Kind::Factory),
    ("ChinaAirfield", Faction::China, Kind::Factory),
    ("ChinaJetMIG", Faction::China, Kind::Vehicle),
    ("ChinaVehicleHelix", Faction::China, Kind::Vehicle),
    ("ChinaHelixGattlingCannon", Faction::China, Kind::Vehicle),
    ("ChinaHelixPropagandaTower", Faction::China, Kind::Vehicle),
    ("ChinaHelixBattleBunker", Faction::China, Kind::Vehicle),
    ("HelixRubbleHull", Faction::China, Kind::Effect),
    ("NapalmBomb", Faction::China, Kind::Effect),
    ("AmericaParachute", Faction::Usa, Kind::Effect),
    ("ChinaPowerPlant", Faction::China, Kind::PowerPlant),
    ("ChinaInfantryRedguard", Faction::China, Kind::Infantry),
    ("ChinaTankBattleMaster", Faction::China, Kind::Tank),
    ("ChinaTankDragon", Faction::China, Kind::Tank),
    ("ChinaVehicleInfernoCannon", Faction::China, Kind::Vehicle),
    ("ChinaVehicleNukeLauncher", Faction::China, Kind::Vehicle),
    (
        "ChinaNuclearMissileLauncher",
        Faction::China,
        Kind::TechBuilding,
    ),
    ("FireWallSegment", Faction::China, Kind::Effect),
    ("FireWallSegmentUpgraded", Faction::China, Kind::Effect),
    ("FireFieldSmall", Faction::China, Kind::Effect),
    ("FireFieldUpgradedSmall", Faction::China, Kind::Effect),
    ("FirestormSmall", Faction::China, Kind::Effect),
    ("BlackNapalmFirestormSmall", Faction::China, Kind::Effect),
    ("ChinaVehicleSupplyTruck", Faction::China, Kind::Harvester),
    ("ChinaInfantryTankHunter", Faction::China, Kind::Infantry),
    ("ChinaInfantryHacker", Faction::China, Kind::Infantry),
    ("ChinaInfantryBlackLotus", Faction::China, Kind::Infantry),
    ("ChinaTankGattling", Faction::China, Kind::Tank),
    ("ChinaTankECM", Faction::China, Kind::Tank),
    ("ChinaPropagandaCenter", Faction::China, Kind::TechBuilding),
    ("ChinaTankOverlord", Faction::China, Kind::Tank),
    ("GLACommandCenter", Faction::Gla, Kind::CommandCenter),
    ("GLAInfantryWorker", Faction::Gla, Kind::Builder),
    ("GLASupplyStash", Faction::Gla, Kind::SupplyCenter),
    ("GLABarracks", Faction::Gla, Kind::Barracks),
    ("GLAArmsDealer", Faction::Gla, Kind::Factory),
    ("GLAInfantryAngryMobNexus", Faction::Gla, Kind::Infantry),
    ("GLAInfantryAngryMobPistol01", Faction::Gla, Kind::Infantry),
    ("GLAInfantryAngryMobRock02", Faction::Gla, Kind::Infantry),
    ("GLAInfantryAngryMobMolotov02", Faction::Gla, Kind::Infantry),
    ("GLAInfantryAngryMobPistol03", Faction::Gla, Kind::Infantry),
    ("GLAInfantryAngryMobRock04", Faction::Gla, Kind::Infantry),
    ("GLAInfantryAngryMobPistol05", Faction::Gla, Kind::Infantry),
    ("GLAVehicleBattleBus", Faction::Gla, Kind::Vehicle),
    ("GLAVehicleCombatBike", Faction::Gla, Kind::Vehicle),
    ("GLAVehicleBombTruck", Faction::Gla, Kind::Vehicle),
    ("DeadBombTruckHulk", Faction::Gla, Kind::Effect),
    ("GLAInfantryRebel", Faction::Gla, Kind::Infantry),
    ("GLAInfantryJarmenKell", Faction::Gla, Kind::Infantry),
    ("GLAInfantryTerrorist", Faction::Gla, Kind::Infantry),
    ("GLAInfantrySaboteur", Faction::Gla, Kind::Infantry),
    ("GLAInfantryHijacker", Faction::Gla, Kind::Infantry),
    ("ToxicInfantry_TerroristOnly", Faction::Gla, Kind::Infantry),
    (
        "ToxicInfantryBeta_TerroristOnly",
        Faction::Gla,
        Kind::Infantry,
    ),
    ("GLATankScorpion", Faction::Gla, Kind::Tank),
    ("GLAInfantryTunnelDefender", Faction::Gla, Kind::Infantry),
    ("GLAInfantryStingerSoldier", Faction::Gla, Kind::Infantry),
    ("GLAStingerSite", Faction::Gla, Kind::Defense),
    ("GLADemoTrap", Faction::Gla, Kind::Defense),
    ("GLAHoleStingerSite", Faction::Gla, Kind::TechBuilding),
    ("FlamingInfantry", Faction::Civilian, Kind::Infantry),
    ("ToxicInfantry", Faction::Civilian, Kind::Infantry),
    ("ToxicInfantryBeta", Faction::Civilian, Kind::Infantry),
    ("GLAVehicleQuadCannon", Faction::Gla, Kind::Vehicle),
    ("GLAVehicleRocketBuggy", Faction::Gla, Kind::Vehicle),
    ("GLAVehicleScudLauncher", Faction::Gla, Kind::Vehicle),
    ("GLAVehicleToxinTruck", Faction::Gla, Kind::Vehicle),
    ("GLATankMarauder", Faction::Gla, Kind::Tank),
    ("GLAVehicleRadarVan", Faction::Gla, Kind::Vehicle),
    ("GLAPalace", Faction::Gla, Kind::TechBuilding),
    ("GLAScudStorm", Faction::Gla, Kind::TechBuilding),
    ("GLAHoleScudStorm", Faction::Gla, Kind::TechBuilding),
    ("GLABlackMarket", Faction::Gla, Kind::TechBuilding),
    ("FakeGLACommandCenter", Faction::Gla, Kind::TechBuilding),
    ("FakeGLABarracks", Faction::Gla, Kind::TechBuilding),
    ("FakeGLASupplyStash", Faction::Gla, Kind::TechBuilding),
    ("FakeGLAArmsDealer", Faction::Gla, Kind::TechBuilding),
    ("FakeGLABlackMarket", Faction::Gla, Kind::TechBuilding),
    ("GLAHolePalace", Faction::Gla, Kind::TechBuilding),
    ("GLAHoleBlackMarket", Faction::Gla, Kind::TechBuilding),
    ("GLAHoleCommandCenter", Faction::Gla, Kind::TechBuilding),
    ("GLAHoleBarracks", Faction::Gla, Kind::TechBuilding),
    ("GLAHoleSupplyStash", Faction::Gla, Kind::TechBuilding),
    ("GLAHoleArmsDealer", Faction::Gla, Kind::TechBuilding),
    ("TruckWork", Faction::Civilian, Kind::Vehicle),
    ("CarSport01", Faction::Civilian, Kind::Vehicle),
    ("CarCompact", Faction::Civilian, Kind::Vehicle),
    ("CarSport02", Faction::Civilian, Kind::Vehicle),
    ("TractorCombine", Faction::Civilian, Kind::Vehicle),
    ("ForkliftSmall", Faction::Civilian, Kind::Vehicle),
    ("CarTaxiCab02", Faction::Civilian, Kind::Vehicle),
    ("CarScrap", Faction::Civilian, Kind::Vehicle),
    ("TechOilDerrick", Faction::Civilian, Kind::TechBuilding),
    ("TechHospital", Faction::Civilian, Kind::TechBuilding),
    ("TechOilRefinery", Faction::Civilian, Kind::TechBuilding),
    ("TechRepairPad", Faction::Civilian, Kind::TechBuilding),
    ("TechRepairbay", Faction::Civilian, Kind::TechBuilding),
    ("TechArtilleryPlatform", Faction::Civilian, Kind::Defense),
    ("AmericaPatriotBattery", Faction::Usa, Kind::Defense),
    ("AmericaFireBase", Faction::Usa, Kind::Defense),
    ("ChinaGattlingCannon", Faction::China, Kind::Defense),
    ("ChinaBunker", Faction::China, Kind::Defense),
    ("ChinaSpeakerTower", Faction::China, Kind::Defense),
    ("ChinaInternetCenter", Faction::China, Kind::TechBuilding),
    (
        "ChinaTankOverlordGattlingCannon",
        Faction::China,
        Kind::Vehicle,
    ),
    (
        "ChinaTankOverlordPropagandaTower",
        Faction::China,
        Kind::Vehicle,
    ),
    (
        "ChinaTankOverlordBattleBunker",
        Faction::China,
        Kind::Vehicle,
    ),
    ("GLATunnelNetwork", Faction::Gla, Kind::Defense),
    ("GLAHoleTunnelNetwork", Faction::Gla, Kind::TechBuilding),
    ("GLAVehicleTechnical", Faction::Gla, Kind::Vehicle),
    ("GLAVehicleTechnicalChassisOne", Faction::Gla, Kind::Vehicle),
    ("GLAVehicleTechnicalChassisTwo", Faction::Gla, Kind::Vehicle),
    (
        "GLAVehicleTechnicalChassisThree",
        Faction::Gla,
        Kind::Vehicle,
    ),
    ("100DollarCrate", Faction::Civilian, Kind::Crate),
    ("200DollarCrate", Faction::Civilian, Kind::Crate),
    ("1000DollarCrate", Faction::Civilian, Kind::Crate),
    ("1500DollarCrate", Faction::Civilian, Kind::Crate),
    ("2500DollarCrate", Faction::Civilian, Kind::Crate),
    ("100DollarCrateForBuildings", Faction::Civilian, Kind::Crate),
    ("SupplyDropZoneCrate", Faction::Civilian, Kind::Crate),
    ("SalvageCrate", Faction::Civilian, Kind::Crate),
    ("SmallLevelUpCrate", Faction::Civilian, Kind::Crate),
    ("MediumLevelUpCrate", Faction::Civilian, Kind::Crate),
    ("2FreeCrusadersCrate", Faction::Civilian, Kind::Crate),
    ("ChinaVehicleTroopCrawler", Faction::China, Kind::Vehicle),
    ("GenericDebris", Faction::Civilian, Kind::Effect),
    ("DeadBattleBusHulk", Faction::Gla, Kind::Effect),
    ("DeadCrusaderHulk", Faction::Usa, Kind::Effect),
    ("AmericaJetRaptorHulk", Faction::Usa, Kind::Effect),
    ("AmericaJetAuroraHulk", Faction::Usa, Kind::Effect),
    ("ChinaJetMIGHulk", Faction::China, Kind::Effect),
    (
        "ChinaVehicleListeningOutpost",
        Faction::China,
        Kind::Vehicle,
    ),
    (
        "ChinaVehicleListeningOutpostDeadHull",
        Faction::China,
        Kind::Effect,
    ),
];
