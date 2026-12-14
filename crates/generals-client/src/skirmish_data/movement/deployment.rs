//! Original `DeployStyleAIUpdateModuleData` admission for automatic animations.
use super::super::{blocks, duration_frames, field, scalar};
use generals_assets::content::{ContentLine, Declaration};
use generals_sim::skirmish::deployment::Rules;
use std::error::Error;

pub(in crate::skirmish_data) fn load(
    object: &Declaration,
) -> Result<Option<Rules>, Box<dyn Error>> {
    let modules = blocks(&object.lines, 0, "Behavior")?;
    let Some(lines) = modules.into_iter().find(|lines| {
        lines[0]
            .tokens
            .get(1)
            .is_some_and(|name| name == "DeployStyleAIUpdate")
    }) else {
        return Ok(None);
    };
    // The native field is parsed but never read by update/setMyState.
    let _reset = boolean(lines, "ResetTurretBeforePacking")?;
    let sounds = blocks(&object.lines, 0, "UnitSpecificSounds")?;
    let sounds = ["Deploy", "Undeploy"].map(|key| {
        sounds
            .first()
            .and_then(|lines| field(lines, 1, key))
            .map(scalar)
            .transpose()
            .map(|name| name.unwrap_or("").to_owned())
    });
    let [deploy, undeploy] = sounds;
    Ok(Some(Rules {
        manual: boolean(lines, "ManualDeployAnimations")?,
        pack: field(lines, 1, "PackTime").map_or(Ok(0), duration_frames)?,
        unpack: field(lines, 1, "UnpackTime").map_or(Ok(0), duration_frames)?,
        turret_only_deployed: boolean(lines, "TurretsFunctionOnlyWhenDeployed")?,
        center_before_packing: boolean(lines, "TurretsMustCenterBeforePacking")?,
        sounds: [deploy?, undeploy?],
    }))
}

fn boolean(lines: &[ContentLine], key: &str) -> Result<bool, Box<dyn Error>> {
    match field(lines, 1, key).map(scalar).transpose()? {
        None => Ok(false),
        Some(value) if value.eq_ignore_ascii_case("yes") => Ok(true),
        Some(value) if value.eq_ignore_ascii_case("no") => Ok(false),
        _ => Err(format!("invalid deployment flag {key}").into()),
    }
}

#[cfg(all(test, local_validation))]
mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/skirmish_data/deployment/tests.rs"
    ));
}
