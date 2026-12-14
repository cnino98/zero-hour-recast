//! Original `ParachuteContain` data and FREEFALL locomotor; pristine attachment bones.
use super::super::{blocks, definition, field, finite_number, locomotor, scalar};
use generals_assets::content::{ContentFile, Declaration};
use generals_sim::skirmish::LOGIC_FRAMES_PER_SECOND_REAL;
use generals_sim::skirmish::parachute::Rules;
use std::{error::Error, f32::consts::PI};

pub(in crate::skirmish_data) fn load(
    files: &[ContentFile],
    object: &Declaration,
) -> Result<Option<Rules>, Box<dyn Error>> {
    let modules = blocks(&object.lines, 0, "Behavior")?;
    let Some(module) = modules.iter().find(|module| {
        module[0]
            .tokens
            .get(1)
            .is_some_and(|name| name == "ParachuteContain")
    }) else {
        return Ok(None);
    };
    let declaration = object
        .lines
        .iter()
        .find(|line| {
            line.depth == Some(0)
                && line.tokens.first().is_some_and(|key| key == "Locomotor")
                && line.tokens.get(1).is_some_and(|set| set == "SET_FREEFALL")
        })
        .ok_or("Parachute requires original FREEFALL locomotor set")?;
    if declaration.tokens.len() != 3 {
        return Err("Parachute FREEFALL set requires a single authored locomotor".into());
    }
    let freefall = definition(files, "Locomotor", &declaration.tokens[2])?;
    let globals = definition(files, "GameData", "")?;
    let freefall = locomotor::load(&freefall.lines, &globals.lines, &object.lines)?;
    let number = |key, fallback| -> Result<f32, Box<dyn Error>> {
        field(module, 1, key).map_or(Ok(fallback), |line| finite_number(scalar(line)?))
    };
    Ok(Some(Rules {
        freefall,
        angular_rate: [number("PitchRateMax", 0.0)?, number("RollRateMax", 0.0)?]
            .map(|value| value * ((1.0 / LOGIC_FRAMES_PER_SECOND_REAL) * (PI / 180.0))),
        low_damping: number("LowAltitudeDamping", 0.2)?,
        open_distance: number("ParachuteOpenDist", 0.0)?,
        water_slop: number("KillWhenLandingInWaterSlop", 10.0)?,
        fall_damage: field(module, 1, "FreeFallDamagePercent").map_or(
            Ok(0.5),
            |line| -> Result<f32, Box<dyn Error>> {
                Ok(finite_number(scalar(line)?.trim_end_matches('%'))? / 100.0)
            },
        )?,
        open_sound: field(module, 1, "ParachuteOpenSound")
            .map(scalar)
            .transpose()?
            .unwrap_or_default()
            .into(),
    }))
}

#[cfg(all(test, local_validation))]
pub mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/skirmish_data/parachute/tests.rs"
    ));
}
