//! Original jet death timings and physical OCL dependencies.
use super::super::{field, locomotor, physical_ocl, scalar};
use generals_assets::content::{ContentFile, ContentLine};
use generals_sim::skirmish::aircraft_death::{Jet, Phase};
use std::error::Error;

#[cfg(all(test, local_validation))]
mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/skirmish_data/aircraft_death/tests.rs"
    ));
}

pub(in crate::skirmish_data) fn validate_targets(
    catalog: &[super::super::UnitType],
) -> Result<(), Box<dyn Error>> {
    for unit in catalog {
        for list in generals_sim::skirmish::physical_ocl::lists(unit) {
            for (_, object) in &list.ordinary_nuggets {
                for name in object
                    .names
                    .iter()
                    .chain((!object.container.is_empty()).then_some(&object.container))
                {
                    if !catalog.iter().any(|unit| &unit.name == name) {
                        return Err(format!(
                            "{}: death OCL {} requires admitted object {name}",
                            unit.name, list.name
                        )
                        .into());
                    }
                }
            }
            for nugget in &list.nuggets {
                for name in &nugget.names {
                    let target = if nugget.debris_mass.is_some() {
                        "GenericDebris"
                    } else {
                        name
                    };
                    if !catalog
                        .iter()
                        .any(|unit| unit.name == target && unit.physical.is_some())
                    {
                        return Err(format!(
                            "{}: physical death OCL {} requires admitted physical object {target}",
                            unit.name, list.name
                        )
                        .into());
                    }
                }
            }
        }
    }
    Ok(())
}

pub(in crate::skirmish_data) fn jet(
    files: &[ContentFile],
    module: &[ContentLine],
) -> Result<Jet, Box<dyn Error>> {
    let phase = |fx, ocl| -> Result<Phase, Box<dyn Error>> {
        let effect = name(module, fx)?;
        let ocl = name(module, ocl)?;
        Ok(Phase {
            effect,
            objects: (!ocl.is_empty())
                .then(|| physical_ocl::load(files, &ocl))
                .transpose()?,
        })
    };
    Ok(Jet {
        phases: [
            phase("FXOnGroundDeath", "OCLOnGroundDeath")?,
            phase("FXInitialDeath", "OCLInitialDeath")?,
            phase("FXSecondary", "OCLSecondary")?,
            phase("FXHitGround", "OCLHitGround")?,
            phase("FXFinalBlowUp", "OCLFinalBlowUp")?,
        ],
        secondary_delay: frames(module, "DelaySecondaryFromInitialDeath")?,
        final_delay: frames(module, "DelayFinalBlowUpFromHitGround")?,
        roll_rate: locomotor::signed_real(module, 1, "RollRate", 0.0)?,
        roll_delta: percent(module, "RollRateDelta", 1.0)?,
        pitch_rate: locomotor::signed_real(module, 1, "PitchRate", 0.0)?,
        fall_speed: percent(module, "FallHowFast", 0.0)?,
        loop_sound: name(module, "DeathLoopSound")?,
    })
}

fn name(module: &[ContentLine], key: &str) -> Result<String, Box<dyn Error>> {
    let name = field(module, 1, key).map(scalar).transpose()?.unwrap_or("");
    Ok(if name.eq_ignore_ascii_case("NONE") {
        String::new()
    } else {
        name.into()
    })
}
fn frames(module: &[ContentLine], key: &str) -> Result<u32, Box<dyn Error>> {
    field(module, 1, key).map_or(Ok(0), |line| {
        super::super::source_numbers::duration_frames(scalar(line)?)
    })
}
fn percent(module: &[ContentLine], key: &str, default: f32) -> Result<f32, Box<dyn Error>> {
    field(module, 1, key).map_or(Ok(default), |line| {
        let value: f32 = scalar(line)?.trim_end_matches('%').parse()?;
        if !value.is_finite() {
            return Err("invalid aircraft death percentage".into());
        }
        Ok(value * 0.01)
    })
}
