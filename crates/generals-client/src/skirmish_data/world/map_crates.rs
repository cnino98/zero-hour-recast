//! Original fixed money-crate family and `CrateCollide` defaults.
use super::super::{blocks, field, finite_number, scalar};
use generals_assets::content::ContentLine;
use generals_sim::skirmish::map_crates::{Boost, Rules};
use std::error::Error;

pub(in crate::skirmish_data) const OBJECTS: [&str; 7] = [
    "100DollarCrate",
    "200DollarCrate",
    "1000DollarCrate",
    "1500DollarCrate",
    "2500DollarCrate",
    "100DollarCrateForBuildings",
    "SupplyDropZoneCrate",
];

pub(in crate::skirmish_data) fn load(
    lines: &[ContentLine],
) -> Result<Option<Rules>, Box<dyn Error>> {
    let modules = blocks(lines, 0, "Behavior")?;
    let mut rules = None;
    for module in modules.into_iter().filter(|module| {
        module[0]
            .tokens
            .get(1)
            .is_some_and(|name| name == "MoneyCrateCollide")
    }) {
        if rules.is_some() {
            return Err("multiple MoneyCrateCollide modules are not translated".into());
        }
        for line in module.iter().filter(|line| line.depth == Some(1)) {
            if line.tokens.first().is_some_and(|name| {
                ![
                    "ForbiddenKindOf",
                    "MoneyProvided",
                    "BuildingPickup",
                    "UpgradedBoost",
                    "ExecuteAnimation",
                    "ExecuteAnimationTime",
                    "ExecuteAnimationZRise",
                    "ExecuteAnimationFades",
                    "End",
                ]
                .contains(&name.as_str())
            }) {
                return Err("unsupported money crate collision field".into());
            }
        }
        if !boolean(module, "ExecuteAnimationFades", true)? {
            return Err("unsupported nonfading money crate animation".into());
        }
        let mut boosts = Vec::new();
        for line in module.iter().filter(|line| {
            line.depth == Some(1)
                && line
                    .tokens
                    .first()
                    .is_some_and(|key| key == "UpgradedBoost")
        }) {
            let [_, upgrade, amount] = line.tokens.as_slice() else {
                return Err("malformed money crate upgrade pair".into());
            };
            boosts.push(Boost {
                upgrade: upgrade
                    .strip_prefix("UpgradeType:")
                    .ok_or("money crate upgrade type missing")?
                    .into(),
                amount: amount
                    .strip_prefix("Boost:")
                    .ok_or("money crate boost missing")?
                    .parse()?,
            });
        }
        rules = Some(Rules {
            money: field(module, 1, "MoneyProvided")
                .map(scalar)
                .transpose()?
                .unwrap_or("0")
                .parse()?,
            forbidden: field(module, 1, "ForbiddenKindOf")
                .map_or_else(Vec::new, |line| line.tokens[1..].to_vec()),
            building_pickup: boolean(module, "BuildingPickup", false)?,
            boosts,
            animation: field(module, 1, "ExecuteAnimation")
                .map(scalar)
                .transpose()?
                .unwrap_or_default()
                .into(),
            animation_seconds: real(module, "ExecuteAnimationTime")?,
            animation_rise: real(module, "ExecuteAnimationZRise")?,
        });
    }
    if rules.as_ref().is_some_and(|rules| {
        (!rules.animation.is_empty() && rules.animation != "MoneyPickUp")
            || rules.animation_seconds < 0.0
    }) {
        return Err("unsupported money crate animation template or duration".into());
    }
    Ok(rules)
}

fn real(module: &[ContentLine], key: &str) -> Result<f32, Box<dyn Error>> {
    field(module, 1, key)
        .map(scalar)
        .transpose()?
        .map_or(Ok(0.0), finite_number)
}

fn boolean(module: &[ContentLine], key: &str, default: bool) -> Result<bool, Box<dyn Error>> {
    match field(module, 1, key).map(scalar).transpose()? {
        Some(value) if value.eq_ignore_ascii_case("Yes") => Ok(true),
        Some(value) if value.eq_ignore_ascii_case("No") => Ok(false),
        None => Ok(default),
        Some(_) => Err(format!("invalid money crate {key}").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use generals_assets::{content, virtual_assets::Asset};

    #[test]
    fn unsupported_multipickup_and_science_are_rejected_before_admission() {
        for extra in ["AllowMultiPickup=Yes", "PickupScience=SCIENCE_Salvage"] {
            let file = content::scan(Asset {
                path: "crate.ini".into(),
                origin: "money crate unsupported branch".into(),
                bytes: format!(
                    "Object Crate\nBehavior=MoneyCrateCollide Module\n{extra}\nEnd\nEnd\n"
                )
                .into_bytes(),
            })
            .unwrap();
            assert!(load(&file.declarations[0].lines).is_err());
        }
    }

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/skirmish_data/map_crates/tests/installed_tests.rs"
    ));
}
