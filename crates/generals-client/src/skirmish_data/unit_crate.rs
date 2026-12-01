//! `UnitCrateCollide`'s real template reward and inherited `CrateCollide` restrictions.
use super::{
    blocks, definition, field, scalar,
    veterancy_crate::{boolean, kinds},
};
use generals_assets::content::{ContentFile, Declaration};
use generals_sim::skirmish::{unit_crate::Rules, veterancy_crate::Restrictions};
use std::error::Error;

pub(super) fn dependencies<'a>(
    files: &'a [ContentFile],
    selected: &[&str],
) -> Result<Vec<&'a str>, Box<dyn Error>> {
    let mut result = Vec::new();
    for name in selected {
        let object = definition(files, "Object", name)?;
        for module in blocks(&object.lines, 0, "Behavior")?
            .into_iter()
            .filter(|module| {
                module[0]
                    .tokens
                    .get(1)
                    .is_some_and(|name| name == "UnitCrateCollide")
            })
        {
            if let Some(name) = field(module, 1, "UnitName")
                .map(scalar)
                .transpose()?
                .filter(|name| !name.is_empty())
            {
                definition(files, "Object", name)?;
                if !result.contains(&name) {
                    result.push(name);
                }
            }
        }
    }
    Ok(result)
}

pub(super) fn load(
    files: &[ContentFile],
    object: &Declaration,
) -> Result<Vec<Rules>, Box<dyn Error>> {
    let mut result = Vec::new();
    for module in blocks(&object.lines, 0, "Behavior")?
        .into_iter()
        .filter(|module| {
            module[0]
                .tokens
                .get(1)
                .is_some_and(|name| name == "UnitCrateCollide")
        })
    {
        for line in module.iter().filter(|line| line.depth == Some(1)) {
            if !matches!(
                line.tokens.first().map(String::as_str),
                Some(
                    "UnitCount"
                        | "UnitName"
                        | "RequiredKindOf"
                        | "ForbiddenKindOf"
                        | "ForbidOwnerPlayer"
                        | "BuildingPickup"
                        | "HumanOnly"
                        | "AllowMultiPickup"
                        | "PickupScience"
                        | "ExecuteFX"
                        | "End"
                )
            ) {
                return Err("UnitCrateCollide field requires its native consumer".into());
            }
        }
        let text = |key| field(module, 1, key).map(scalar).transpose();
        let name = text("UnitName")?.unwrap_or_default();
        if !name.is_empty() {
            definition(files, "Object", name)?;
        }
        let effect = match text("ExecuteFX")? {
            Some(name) if super::fx_definition(files, name)?.is_some() => name,
            _ => "",
        };
        let misc = definition(files, "MiscAudio", "")?;
        result.push(Rules {
            unit: name.into(),
            count: text("UnitCount")?.unwrap_or("0").parse()?,
            restrictions: Restrictions {
                required: kinds(module, "RequiredKindOf")?,
                forbidden: kinds(module, "ForbiddenKindOf")?,
                forbid_owner: boolean(module, "ForbidOwnerPlayer", false)?,
                building_pickup: boolean(module, "BuildingPickup", false)?,
                human_only: boolean(module, "HumanOnly", false)?,
                science: text("PickupScience")?
                    .filter(|name| !name.eq_ignore_ascii_case("NONE"))
                    .map(str::to_owned),
            },
            allow_multi_pickup: boolean(module, "AllowMultiPickup", false)?,
            effect: effect.into(),
            sound: field(&misc.lines, 0, "CrateFreeUnit")
                .map(scalar)
                .transpose()?
                .unwrap_or_default()
                .into(),
        });
    }
    Ok(result)
}

#[cfg(test)]
mod tests;
