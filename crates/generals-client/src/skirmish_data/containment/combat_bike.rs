//! Installed rider profiles, alternate locomotor sets and animation timing.
use super::super::{blocks, definition, field, locomotor, number, scalar, source_numbers};
use generals_assets::content::{ContentFile, Declaration};
use generals_sim::skirmish::{
    LocomotorVariant,
    combat_bike::{RIDER_MODELS, Rider, Rules, rider_status_bit, rider_weapon_flag},
    locomotor_set as set,
};
use std::error::Error;

pub(in crate::skirmish_data) fn load(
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
pub(in crate::skirmish_data) fn truck_suspension(
    files: &[ContentFile],
    object: &Declaration,
) -> Result<bool, Box<dyn Error>> {
    if !blocks(&object.lines, 0, "Behavior")?.iter().any(|module| {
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
            Some("FOUR_WHEELS" | "MOTORCYCLE" | "TREADS")
        ) {
            // The wheel body solver is independent of tire suspension enablement.
            // Other appearances are handled by their own Drawable body solver.
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod truck_tests {
    use super::*;
    use generals_assets::{content, virtual_assets::Asset};

    #[test]
    fn wheel_body_motion_requires_actual_physics_and_locomotor_not_draw_class_or_tire_options() {
        for (draw, physics, normal, appearance, suspension, bounce, expected) in [
            ("W3DTruckDraw", true, true, "FOUR_WHEELS", "Yes", 0, true),
            ("W3DTruckDraw", true, true, "MOTORCYCLE", "Yes", 0, true),
            ("W3DModelDraw", true, true, "FOUR_WHEELS", "Yes", 0, true),
            ("W3DTruckDraw", false, true, "FOUR_WHEELS", "Yes", 0, false),
            ("W3DTruckDraw", true, false, "FOUR_WHEELS", "Yes", 0, false),
            ("W3DTruckDraw", true, true, "HOVER", "Yes", 0, false),
            ("W3DTruckDraw", true, true, "TREADS", "Yes", 0, true),
            ("W3DTruckDraw", true, true, "FOUR_WHEELS", "No", 0, true),
            ("W3DTruckDraw", true, true, "FOUR_WHEELS", "Yes", 50, true),
        ] {
            let text = format!(
                "Object AuthoredAlias\nDraw={draw} DrawTag\nEnd\n{}{}End\nLocomotor SourceMotion\nAppearance={appearance}\nHasSuspension={suspension}\nBounceAmount={bounce}\nEnd\n",
                if physics {
                    "Behavior=PhysicsBehavior Physics\nEnd\n"
                } else {
                    ""
                },
                if normal {
                    "Locomotor=SET_NORMAL SourceMotion\n"
                } else {
                    ""
                }
            );
            let file = content::scan(Asset {
                path: "truck.ini".into(),
                origin: "test".into(),
                bytes: text.into_bytes(),
            })
            .unwrap();
            assert_eq!(
                truck_suspension(std::slice::from_ref(&file), &file.declarations[0]).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn truck_suspension_checks_actual_sluggish_variants_as_well_as_normal() {
        for (appearance, bounce, expected) in [
            ("FOUR_WHEELS", 0, true),
            ("HOVER", 0, false),
            ("FOUR_WHEELS", 50, true),
        ] {
            let text = format!(
                "Object AuthoredAlias\nDraw=W3DTruckDraw DrawTag\nEnd\nBehavior=PhysicsBehavior Physics\nEnd\nLocomotor=SET_NORMAL Normal\nLocomotor=SET_SLUGGISH Sluggish\nEnd\nLocomotor Normal\nAppearance=FOUR_WHEELS\nHasSuspension=Yes\nEnd\nLocomotor Sluggish\nAppearance={appearance}\nHasSuspension=Yes\nBounceAmount={bounce}\nEnd\n"
            );
            let file = content::scan(Asset {
                path: "truck.ini".into(),
                origin: "test".into(),
                bytes: text.into_bytes(),
            })
            .unwrap();
            assert_eq!(
                truck_suspension(std::slice::from_ref(&file), &file.declarations[0]).unwrap(),
                expected
            );
        }
    }
}
