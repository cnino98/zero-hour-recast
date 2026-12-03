//! `WeaponTemplate::fireWeaponTemplate`'s ordinary projectile detonation OCL.
use super::{blocks, definition, field, has_flag, object_creation, scalar};
use generals_assets::content::{ContentFile, Declaration};
use generals_sim::skirmish::{UnitType, object_creation::List};
use std::error::Error;

#[cfg(test)]
mod tests;

pub(super) fn load(files: &[ContentFile], unit: &mut UnitType) -> Result<(), Box<dyn Error>> {
    for index in 0..unit.weapon_template_count() {
        let Some(weapon) = unit.weapon_template_mut(index) else {
            continue;
        };
        if !weapon.name.is_empty() {
            weapon.detonation_objects =
                ordinary_list(files, definition(files, "Weapon", &weapon.name)?)?;
        }
    }
    Ok(())
}

pub(super) fn dependencies<'a>(
    files: &'a [ContentFile],
    weapon: &Declaration,
) -> Result<Vec<&'a str>, Box<dyn Error>> {
    let mut result = Vec::new();
    if let Some(list) = ordinary_list(files, weapon)? {
        for object in list.objects {
            for name in object
                .names
                .iter()
                .chain(std::iter::once(&object.container))
                .filter(|name| !name.is_empty())
            {
                let name = definition(files, "Object", name)?.name.as_str();
                if !result.contains(&name) {
                    result.push(name);
                }
            }
        }
    }
    Ok(result)
}

fn ordinary_list(
    files: &[ContentFile],
    weapon: &Declaration,
) -> Result<Option<List>, Box<dyn Error>> {
    let Some(name) = field(&weapon.lines, 0, "ProjectileDetonationOCL")
        .map(scalar)
        .transpose()?
        .filter(|name| !name.eq_ignore_ascii_case("NONE"))
    else {
        return Ok(None);
    };
    let list = definition(files, "ObjectCreationList", name)?;
    for create in blocks(&list.lines, 0, "CreateObject")? {
        if let Some(names) = field(create, 1, "ObjectNames") {
            for name in names.tokens.iter().skip(1) {
                let object = definition(files, "Object", name)?;
                // These existing specialized consumers retain their strict admission.
                if has_flag(&object.lines, "KindOf", "CLEANUP_HAZARD")
                    || super::fire::OBJECTS.contains(&name.as_str())
                {
                    return Ok(None);
                }
            }
        }
    }
    object_creation::parse_list(list).map(Some)
}
