//! Original fake-building replacement and Worker command-set upgrades.
use super::{blocks, definition, field, finite_number, scalar, selected_pair, text};
use generals_assets::content::{ContentFile, Declaration};
use generals_sim::skirmish::LOGIC_FRAMES_PER_SECOND_REAL;
use generals_sim::skirmish::{Research, UnitType, fake_buildings::Replacement};
use std::error::Error;

pub const FAKE_TEMPLATES: [&str; 5] = [
    "FakeGLACommandCenter",
    "FakeGLABarracks",
    "FakeGLASupplyStash",
    "FakeGLAArmsDealer",
    "FakeGLABlackMarket",
];

pub const REAL_TEMPLATES: [&str; 5] = [
    "GLACommandCenter",
    "GLABarracks",
    "GLASupplyStash",
    "GLAArmsDealer",
    "GLABlackMarket",
];

pub(super) fn load(
    files: &[ContentFile],
    object: &Declaration,
    unit: &mut UnitType,
) -> Result<(), Box<dyn Error>> {
    if !unit.fake_building()
        && !matches!(unit.ai.update, generals_sim::skirmish::UnitAiUpdate::Worker)
    {
        return Ok(());
    }
    if unit.fake_building() {
        let sets = blocks(&object.lines, 0, "WeaponSet")?;
        let [set] = sets.as_slice() else {
            return Err("Fake building requires its single original suicide weapon set".into());
        };
        if field(set, 1, "AutoChooseSources")
            .is_none_or(|line| line.tokens[1..] != ["PRIMARY", "None"])
            || selected_pair(set, 1, "Weapon", "PRIMARY")? != Some("SuicideWeapon")
        {
            return Err("Fake building command weapon requires source admission".into());
        }
        // Ordinary auto-choice admission skips None; this explicit command still
        // owns its original PRIMARY weapon and parses the shared weapon rules.
        unit.weapon.name = "SuicideWeapon".into();
        super::weapons::parse(
            &mut unit.weapon,
            &definition(files, "Weapon", "SuicideWeapon")?.lines,
        )?;
        unit.weapon.auto_choose = 0;
    }
    for module in blocks(&object.lines, 0, "Behavior")? {
        match module[0].tokens.get(1).map(String::as_str) {
            Some("ReplaceObjectUpgrade") => {
                let upgrade = text(module, 1, "TriggeredBy")?.to_owned();
                let replacement = text(module, 1, "ReplaceObject")?.to_owned();
                definition(files, "Object", &replacement)?;
                unit.maintenance.replacement = Some(Replacement {
                    upgrade: upgrade.clone(),
                    object: replacement,
                });
                research(files, &upgrade, unit)?;
            }
            Some("CommandSetUpgrade") => {
                let upgrade = text(module, 1, "TriggeredBy")?.to_owned();
                let declaration = definition(files, "Upgrade", &upgrade)?;
                // Player-scoped command-set upgrades remain owned by the shared UpgradeMux.
                if field(&declaration.lines, 0, "Type")
                    .map(scalar)
                    .transpose()?
                    != Some("OBJECT")
                {
                    continue;
                }
                if field(module, 1, "TriggerAlt").is_some()
                    || field(module, 1, "CommandSetAlt").is_some()
                {
                    return Err("Worker command-set alternate upgrade requires translation".into());
                }
                research(files, &upgrade, unit)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn research(files: &[ContentFile], name: &str, unit: &mut UnitType) -> Result<(), Box<dyn Error>> {
    if unit
        .maintenance
        .research
        .iter()
        .any(|upgrade| upgrade.name == name)
    {
        return Ok(());
    }
    let upgrade = &definition(files, "Upgrade", name)?.lines;
    if text(upgrade, 0, "Type")? != "OBJECT" {
        return Err("Fake-building upgrade must have authored OBJECT scope".into());
    }
    let frames =
        (finite_number(text(upgrade, 0, "BuildTime")?)? * LOGIC_FRAMES_PER_SECOND_REAL).trunc();
    if frames > f32::from(u16::MAX) {
        return Err("Fake-building upgrade duration exceeds source representation".into());
    }
    unit.maintenance.research.push(Research {
        name: name.to_owned(),
        cost: scalar(field(upgrade, 0, "BuildCost").ok_or("missing original upgrade cost")?)?
            .parse()?,
        frames: frames.to_string().parse()?,
        player: false,
        sciences: Vec::new(),
        ignores_underpowered: false,
    });
    Ok(())
}

// ReplaceObjectUpgrade stores an authored name, resolved at execution, not an eager template pointer.
pub(super) fn replacement_names(object: &Declaration) -> Result<Vec<String>, Box<dyn Error>> {
    blocks(&object.lines, 0, "Behavior")?
        .into_iter()
        .filter(|module| {
            module[0]
                .tokens
                .get(1)
                .is_some_and(|name| name == "ReplaceObjectUpgrade")
        })
        .map(|module| {
            Ok(field(module, 1, "ReplaceObject")
                .map(scalar)
                .transpose()?
                .unwrap_or("")
                .into())
        })
        .collect()
}

#[cfg(all(test, local_validation))]
mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/skirmish_data/fake_buildings/tests.rs"
    ));
}

#[cfg(test)]
#[cfg(local_validation)]
mod general_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/skirmish_data/fake_buildings/general_tests.rs"
    ));
}
