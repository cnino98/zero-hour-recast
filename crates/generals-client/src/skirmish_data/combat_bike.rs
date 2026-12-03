//! Installed rider profiles, alternate locomotor sets and animation timing.
use super::{blocks, definition, field, locomotor, number, scalar, source_numbers};
use generals_assets::content::{ContentFile, Declaration};
use generals_sim::skirmish::{
    LocomotorVariant,
    combat_bike::{RIDER_MODELS, Rider, Rules, rider_status_bit, rider_weapon_flag},
    locomotor_set as set,
};
use std::error::Error;

pub(super) fn load(
    files: &[ContentFile],
    object: &Declaration,
) -> Result<Option<Rules>, Box<dyn Error>> {
    let behaviors = blocks(&object.lines, 0, "Behavior")?;
    let Some(contain) = behaviors.iter().copied().find(|module| {
        module[0]
            .tokens
            .get(1)
            .is_some_and(|name| name == "RiderChangeContain")
    }) else {
        return Ok(None);
    };
    if field(contain, 1, "ScuttleStatus")
        .map(scalar)
        .transpose()?
        .is_some_and(|name| name != "TOPPLED")
    {
        return Err("unsupported bike ScuttleStatus".into());
    }
    let scuttle_frames = field(contain, 1, "ScuttleDelay")
        .map_or(Ok(0), |line| source_numbers::duration_frames(scalar(line)?))?;
    let steering = behaviors
        .into_iter()
        .find(|module| {
            module[0]
                .tokens
                .get(1)
                .is_some_and(|name| name == "AnimationSteeringUpdate")
        })
        .ok_or("bike lacks its steering module")?;
    let steering_frames = field(steering, 1, "MinTransitionTime")
        .map_or(Ok(0), |line| source_numbers::duration_frames(scalar(line)?))?;
    let mut riders = Vec::new();
    for index in 1..=8 {
        let Some(line) = field(contain, 1, &format!("Rider{index}")) else {
            continue;
        };
        let [_, template, model, weapon, status, commands, locomotor] = line.tokens.as_slice()
        else {
            return Err("expected template, model, weapon, status, command set and locomotor in Rider entry".into());
        };
        let model = RIDER_MODELS
            .into_iter()
            .find(|name| *name == model)
            .ok_or("invalid rider model condition")?;
        let weapon = rider_weapon_flag(weapon).ok_or("invalid rider weapon flag")?;
        let status = rider_status_bit(status).ok_or("invalid rider object status")?;
        definition(files, "CommandSet", commands)?;
        let locomotor = match locomotor.as_str() {
            "SET_NORMAL" => set::NORMAL,
            "SET_SLUGGISH" => set::SLUGGISH,
            _ => return Err("untranslated rider locomotor set".into()),
        };
        riders.push(Rider {
            template: template.clone(),
            model,
            weapon,
            status,
            command_set: commands.clone(),
            locomotor,
        });
    }
    let globals = &definition(files, "GameData", "")?.lines;
    let sluggish = locomotor::named_set(&object.lines, "SET_SLUGGISH")?
        .into_iter()
        .map(|name| {
            let lines = &definition(files, "Locomotor", name)?.lines;
            Ok(LocomotorVariant {
                speed: number(lines, 0, "Speed")?,
                locomotor: locomotor::load(lines, globals, &object.lines)?,
            })
        })
        .collect::<Result<Vec<_>, Box<dyn Error>>>()?;
    if riders.is_empty()
        || sluggish.is_empty()
            && riders
                .iter()
                .any(|profile| profile.locomotor == set::SLUGGISH)
    {
        return Err("bike lacks required rider or locomotor declarations".into());
    }
    Ok(Some(Rules {
        riders,
        sluggish,
        scuttle_frames,
        steering_frames,
    }))
}

#[cfg(all(test, local_validation))]
mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/skirmish_data/combat_bike/tests.rs"
    ));
}

// W3DTruckDraw::doDrawModule requires Physics; Drawable::calcPhysicsXform
// chooses four-wheel/motorcycle suspension from the current locomotor appearance.
pub(super) fn truck_suspension(
    files: &[ContentFile],
    object: &Declaration,
) -> Result<bool, Box<dyn Error>> {
    if !blocks(&object.lines, 0, "Draw")?.iter().any(|draw| {
        draw[0]
            .tokens
            .get(1)
            .is_some_and(|name| name == "W3DTruckDraw")
    }) || !blocks(&object.lines, 0, "Behavior")?.iter().any(|module| {
        module[0]
            .tokens
            .get(1)
            .is_some_and(|name| matches!(name.as_str(), "PhysicsBehavior" | "RailroadBehavior"))
    }) {
        return Ok(false);
    }
    let normal = locomotor::normal_set(&object.lines)?;
    if normal.is_empty() {
        return Ok(false);
    }
    let sluggish = locomotor::named_set(&object.lines, "SET_SLUGGISH")?;
    for name in normal.into_iter().chain(sluggish) {
        let rules = &definition(files, "Locomotor", name)?.lines;
        if !matches!(
            field(rules, 0, "Appearance").map(scalar).transpose()?,
            Some("FOUR_WHEELS" | "MOTORCYCLE")
        ) || field(rules, 0, "HasSuspension")
            .map(scalar)
            .transpose()?
            .is_none_or(|value| !value.eq_ignore_ascii_case("yes"))
            || locomotor::signed_real(rules, 0, "BounceAmount", 0.0)? != 0.0
        {
            // Other source truck consumers retain their existing wheels-only path.
            // Nonzero bounce suspension is not translated by the current adapter.
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod truck_tests;
