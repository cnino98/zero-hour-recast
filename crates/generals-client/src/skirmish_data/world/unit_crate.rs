//! `UnitCrateCollide`'s real template reward and inherited `CrateCollide` restrictions.
use super::super::{
    blocks, definition, field, scalar,
    veterancy_crate::{boolean, kinds},
};
use generals_assets::content::{ContentFile, Declaration};
use generals_sim::skirmish::{unit_crate::Rules, veterancy_crate::Restrictions};
use std::error::Error;

pub(in crate::skirmish_data) fn dependencies<'a>(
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

pub(in crate::skirmish_data) fn load(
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
            Some(name) if super::super::fx_definition(files, name)?.is_some() => name,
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
mod tests {
    use super::*;
    use generals_assets::{content, virtual_assets::Asset};

    #[test]
    fn unit_rewards_resolve_real_dependencies_and_native_null_fx() {
        let file = content::scan(Asset {
            path: "unit-crates.ini".into(),
            origin: "bounded custom UnitCrateCollide contract".into(),
            bytes: b"MiscAudio\nCrateFreeUnit=RewardSound\nEnd\nFXList Pickup\nEnd\nObject Tank\nEnd\nObject Crate\nBehavior=UnitCrateCollide Reward\nUnitCount=2\nUnitName=Tank\nRequiredKindOf=VEHICLE\nForbiddenKindOf=PROJECTILE\nExecuteFX=Absent\nEnd\nBehavior=UnitCrateCollide Empty\nExecuteFX=Pickup\nEnd\nEnd\n".to_vec(),
        }).unwrap();
        let files = [file];
        let object = definition(&files, "Object", "Crate").unwrap();
        assert_eq!(dependencies(&files, &["Crate"]).unwrap(), ["Tank"]);
        let rules = load(&files, object).unwrap();
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].unit, "Tank");
        assert_eq!(rules[0].count, 2);
        assert_eq!(rules[0].restrictions.required, ["VEHICLE"]);
        assert_eq!(rules[0].restrictions.forbidden, ["PROJECTILE"]);
        assert_eq!(rules[0].sound, "RewardSound");
        assert!(rules[0].effect.is_empty());
        assert_eq!(rules[1].effect, "Pickup");
        assert!(rules[1].unit.is_empty());
        assert_eq!(rules[1].count, 0);
    }

    #[test]
    fn unsupported_custom_reward_fields_reject_before_map_admission() {
        let file = content::scan(Asset {
            path: "unit-crate-animation.ini".into(),
            origin: "custom crate unsupported world animation".into(),
            bytes: b"Object Crate\nBehavior=UnitCrateCollide Reward\nExecuteAnimation=CrateSpin\nEnd\nEnd\n".to_vec(),
        }).unwrap();
        assert!(load(std::slice::from_ref(&file), &file.declarations[0]).is_err());
    }

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/skirmish_data/unit_crate/tests/installed_tests.rs"
    ));
}
