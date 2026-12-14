use super::super::module_metadata::{self, TemplateMetadata};
use generals_assets::{
    content::{self, ContentFile},
    virtual_assets::VirtualAssets,
};
use std::{collections::BTreeMap, error::Error};

type BoxError = Box<dyn Error>;

const SOURCE_NAMES: &[&str] = &[
    "default/object",
    "object/factionbuilding",
    "object/civilianbuilding",
    "object/civilianprop",
    "object/natureprop",
    "object/natureunit",
    "object/techbuildings",
    "object/civilianunit",
    "object/americaair",
    "object/americamiscunit",
    "object/chinaair",
    "object/chinamiscunit",
    "object/glaair",
    "object/glamiscunit",
    "object/hulk",
    "object/weaponobjects",
    "object/specialpowerobjects",
    "object/system",
    "object/gc_chem_glasystem",
    "object/americainfantry",
    "object/americavehicle",
    "object/chinainfantry",
    "object/chinavehicle",
    "objectcreationlist",
    "object/glainfantry",
    "object/glavehicle",
    "weapon",
    "crate",
    "locomotor",
    "armor",
    "damagefx",
    "fxlist",
    "gamedata",
    "roads",
    "miscaudio",
    "upgrade",
    "specialpower",
    "science",
    "commandbutton",
    "commandset",
    "particlesystem",
];

// The installed General object files use these template namespaces. AFG_ is
// Air Force's supply Chinook; AirF_ names its separate combat transport.
// Keep unselected General definitions out of the base-match parse path. The
// installed namespace regression checks every declaration, including reskins.
const GENERAL_SOURCES: &[(&str, &[&str])] = &[
    ("airforcegeneral", &["AirF_", "AFG_"]),
    ("chemicalgeneral", &["Chem_"]),
    ("demogeneral", &["Demo_"]),
    ("gc_chem_glaunits", &["GC_Chem_"]),
    ("infantrygeneral", &["Infa_"]),
    ("lasergeneral", &["Lazr_"]),
    ("nukegeneral", &["Nuke_"]),
    ("stealthgeneral", &["Slth_"]),
    ("superweapongeneral", &["SupW_"]),
    ("tankgeneral", &["Tank_"]),
];

pub(in crate::skirmish_data) fn lexical(
    assets: &VirtualAssets,
    baseline: bool,
) -> Result<Vec<ContentFile>, BoxError> {
    let mut files = Vec::new();
    for name in SOURCE_NAMES {
        let path = format!("data/ini/{name}.ini");
        let asset = if baseline {
            assets.read_without_map_ini(&path)?
        } else {
            assets.read(&path)?
        };
        files.push(content::scan(asset)?);
    }
    reconcile_upgrades(&mut files)?;
    Ok(files)
}

// UpgradeCenter::parseUpgradeDefinition reuses the existing template. Its flat
// field parsers replace declared values while omitted fields keep their value.
fn reconcile_upgrades(files: &mut [ContentFile]) -> Result<(), BoxError> {
    let mut known = BTreeMap::<String, (usize, usize)>::new();
    for file_index in 0..files.len() {
        let declarations = std::mem::take(&mut files[file_index].declarations);
        for mut declaration in declarations {
            if declaration.kind != "Upgrade" {
                files[file_index].declarations.push(declaration);
                continue;
            }
            if declaration.parent.is_some()
                || declaration.lines.iter().any(|line| line.depth != Some(0))
            {
                return Err(format!(
                    "unresolved Upgrade {} in {}",
                    declaration.name, files[file_index].path
                )
                .into());
            }
            let location = known.get(&declaration.name).copied();
            if let Some((prior_file, prior_index)) = location {
                let prior = &mut files[prior_file].declarations[prior_index];
                for line in declaration.lines {
                    let Some(key) = line.tokens.first() else {
                        continue;
                    };
                    if key == "End" {
                        continue;
                    }
                    prior.lines.retain(|old| {
                        old.tokens
                            .first()
                            .is_none_or(|name| !name.eq_ignore_ascii_case(key))
                    });
                    let end = prior.lines.len().saturating_sub(1);
                    prior.lines.insert(end, line);
                }
            } else {
                // Repeated fields inside the first definition use the same
                // sequential assignment rule as a later definition.
                let mut lines = Vec::<content::ContentLine>::new();
                for line in std::mem::take(&mut declaration.lines) {
                    if let Some(key) = line.tokens.first() {
                        lines.retain(|old| {
                            old.tokens
                                .first()
                                .is_none_or(|name| !name.eq_ignore_ascii_case(key))
                        });
                    }
                    lines.push(line);
                }
                declaration.lines = lines;
                known.insert(
                    declaration.name.clone(),
                    (file_index, files[file_index].declarations.len()),
                );
                files[file_index].declarations.push(declaration);
            }
        }
    }
    Ok(())
}

pub fn metadata_baseline(assets: &VirtualAssets) -> Result<Vec<ContentFile>, BoxError> {
    lexical(assets, true)
}

pub(in crate::skirmish_data) fn for_templates(
    assets: &VirtualAssets,
    baseline: bool,
    selected: &[&str],
) -> Result<Vec<ContentFile>, BoxError> {
    let mut files = lexical(assets, baseline)?;
    let base_count = files.len();
    let mut requested: Vec<_> = selected.iter().map(|name| (*name).to_owned()).collect();
    let mut loaded = vec![false; GENERAL_SOURCES.len()];
    loop {
        for (index, (name, prefixes)) in GENERAL_SOURCES.iter().enumerate() {
            if loaded[index]
                || !requested
                    .iter()
                    .any(|template| prefixes.iter().any(|prefix| template.starts_with(prefix)))
            {
                continue;
            }
            let path = format!("data/ini/object/{name}.ini");
            let asset = if baseline {
                assets.read_without_map_ini(&path)?
            } else {
                assets.read(&path)?
            };
            // Keep the original source-file order when a dependency adds an earlier file.
            let position = base_count + loaded[..index].iter().filter(|&&value| value).count();
            files.insert(position, content::scan(asset)?);
            loaded[index] = true;
        }
        let additions = general_reference_sources(&files, &requested)?;
        if additions.is_empty() {
            break;
        }
        requested.extend(additions);
    }
    Ok(files)
}

// Read typed object references before consumers require their actual definitions.
// A deployment may name another General's gunship; a weapon can name a GC helper.
fn general_reference_sources(
    files: &[ContentFile],
    selected: &[String],
) -> Result<Vec<String>, BoxError> {
    let mut result = Vec::new();
    for name in selected {
        let Some(object) = files
            .iter()
            .flat_map(|file| &file.declarations)
            .find(|object| object.kind == "Object" && &object.name == name)
        else {
            continue;
        };
        let mut references = Vec::new();
        for module in super::super::blocks(&object.lines, 0, "Behavior")? {
            let key = match module[0].tokens.get(1).map(String::as_str) {
                Some("SpectreGunshipDeploymentUpdate") => "GunshipTemplateName",
                Some("SpectreGunshipUpdate") => "GattlingTemplateName",
                _ => continue,
            };
            if let Some(line) = super::super::field(module, 1, key) {
                references.push(super::super::scalar(line)?);
            }
        }
        for set in super::super::blocks(&object.lines, 0, "WeaponSet")? {
            for line in set.iter().filter(|line| {
                line.depth == Some(1) && line.tokens.first().is_some_and(|key| key == "Weapon")
            }) {
                let Some(name) = line
                    .tokens
                    .get(2)
                    .filter(|name| !name.eq_ignore_ascii_case("NONE"))
                else {
                    continue;
                };
                let weapon = super::super::definition(files, "Weapon", name)?;
                for key in ["ProjectileObject", "LaserName"] {
                    if let Some(line) = super::super::field(&weapon.lines, 0, key) {
                        references.push(super::super::scalar(line)?);
                    }
                }
            }
        }
        for name in references {
            if GENERAL_SOURCES
                .iter()
                .any(|(_, prefixes)| prefixes.iter().any(|prefix| name.starts_with(prefix)))
                && !selected.iter().any(|selected| selected == name)
                && !result.iter().any(|selected| selected == name)
            {
                result.push(name.to_owned());
            }
        }
    }
    Ok(result)
}

pub(in crate::skirmish_data) fn overrides(
    assets: &VirtualAssets,
) -> Result<Vec<ContentFile>, BoxError> {
    assets
        .map_ini_sources()
        .iter()
        .map(|asset| {
            content::scan(generals_assets::virtual_assets::Asset {
                path: asset.path.clone(),
                origin: asset.origin.clone(),
                bytes: asset.bytes.clone(),
            })
            .map_err(Into::into)
        })
        .collect()
}

/// Resolve the concrete native object closure before any catalog/model consumer.
pub(in crate::skirmish_data) fn with_runtime_dependencies(
    assets: &VirtualAssets,
    roster: &mut Vec<(
        String,
        generals_sim::skirmish::Faction,
        generals_sim::skirmish::Kind,
    )>,
) -> Result<(Vec<ContentFile>, BTreeMap<String, TemplateMetadata>), BoxError> {
    loop {
        let selected: Vec<_> = roster.iter().map(|(name, _, _)| name.as_str()).collect();
        let (files, metadata) = effective(assets, &selected)?;
        let ropes = super::super::chinook::rope_templates(&files, &selected)?;
        let (files, metadata) = if ropes.is_empty() {
            (files, metadata)
        } else {
            let mut drawable_selection = selected.clone();
            for rope in &ropes {
                if !drawable_selection.contains(&rope.as_str()) {
                    drawable_selection.push(rope);
                }
            }
            effective(assets, &drawable_selection)?
        };
        let additions = runtime_dependencies(&files, &selected)?;
        if additions.is_empty() {
            return Ok((files, metadata));
        }
        roster.extend(additions.into_iter().map(|name| {
            (
                name.to_owned(),
                generals_sim::skirmish::Faction::Civilian,
                generals_sim::skirmish::Kind::Effect,
            )
        }));
    }
}

fn runtime_dependencies<'a>(
    files: &'a [ContentFile],
    selected: &[&str],
) -> Result<Vec<&'a str>, BoxError> {
    let mut additions = super::super::projectile_templates::dependencies(files, selected)?;
    for name in super::super::power_ocl::dependencies(files, selected)?
        .into_iter()
        .chain(super::super::particle_uplink::dependencies(
            files, selected,
        )?)
    {
        if !selected.contains(&name) && !additions.contains(&name) {
            additions.push(name);
        }
    }
    for name in super::super::hazards::field_templates(files, selected)? {
        if !selected.contains(&name) && !additions.contains(&name) {
            additions.push(name);
        }
    }
    for name in super::super::create_object_die::dependencies(files, selected)? {
        if !selected.contains(&name) && !additions.contains(&name) {
            additions.push(name);
        }
    }
    for name in super::super::eject_pilot::dependencies(files, selected)? {
        if !selected.contains(&name) && !additions.contains(&name) {
            additions.push(name);
        }
    }
    for name in super::super::reinforcement::dependencies(files, selected)? {
        if !selected.contains(&name) && !additions.contains(&name) {
            additions.push(name);
        }
    }
    for name in super::super::countermeasures::dependencies(files, selected)? {
        if !selected.contains(&name) && !additions.contains(&name) {
            additions.push(name);
        }
    }
    for name in aircraft_dependencies(files, selected)? {
        if !selected.contains(&name) && !additions.contains(&name) {
            additions.push(name);
        }
    }
    for name in physical_ocl_dependencies(files, selected)? {
        if !selected.contains(&name) && !additions.contains(&name) {
            additions.push(name);
        }
    }
    for name in super::super::object_creation::dependencies(files, selected)? {
        if !selected.contains(&name) && !additions.contains(&name) {
            additions.push(name);
        }
    }
    for name in variation_dependencies(files, selected)? {
        if !selected.contains(&name) && !additions.contains(&name) {
            additions.push(name);
        }
    }
    for name in super::super::minefield::dependencies(files, selected)? {
        if !selected.contains(&name) && !additions.contains(&name) {
            additions.push(name);
        }
    }
    for name in super::super::assisted_targeting::dependencies(files, selected)? {
        if !selected.contains(&name) && !additions.contains(&name) {
            additions.push(name);
        }
    }
    for name in super::super::toppling::dependencies(files, selected)? {
        if !selected.contains(&name) && !additions.contains(&name) {
            additions.push(name);
        }
    }
    for name in super::super::unit_crate::dependencies(files, selected)? {
        if !selected.contains(&name) && !additions.contains(&name) {
            additions.push(name);
        }
    }
    for name in super::super::railroad::dependencies(files, selected)? {
        if !selected.contains(&name) && !additions.contains(&name) {
            additions.push(name);
        }
    }
    Ok(additions)
}

fn variation_dependencies<'a>(
    files: &'a [ContentFile],
    selected: &[&str],
) -> Result<Vec<&'a str>, BoxError> {
    let mut result = Vec::new();
    for name in selected {
        let object = super::super::definition(files, "Object", name)?;
        if let Some(line) = super::super::field(&object.lines, 0, "BuildVariations") {
            for name in line.tokens.iter().skip(1) {
                let template = super::super::definition(files, "Object", name)?;
                if !selected.contains(&template.name.as_str())
                    && !result.contains(&template.name.as_str())
                {
                    result.push(template.name.as_str());
                }
            }
        }
    }
    Ok(result)
}

fn aircraft_dependencies<'a>(
    files: &'a [ContentFile],
    selected: &[&str],
) -> Result<Vec<&'a str>, BoxError> {
    let mut result = Vec::new();
    for name in selected {
        let object = super::super::definition(files, "Object", name)?;
        for module in super::super::blocks(&object.lines, 0, "Behavior")? {
            if module[0].tokens.get(1).is_some_and(|family| {
                matches!(
                    family.as_str(),
                    "SpecialAbility"
                        | "OCLSpecialPower"
                        | "SpyVisionSpecialPower"
                        | "CashHackSpecialPower"
                )
            }) {
                for rules in super::super::special_power::load(files, object)? {
                    if rules.view_range != 0.0
                        && rules.view_frames != 0
                        && let Some(name) = rules.view_template
                        && !selected.contains(&name.as_str())
                        && !result.contains(&name.as_str())
                    {
                        result.push(
                            super::super::definition(files, "Object", &name)?
                                .name
                                .as_str(),
                        );
                    }
                }
            }
            if module[0]
                .tokens
                .get(1)
                .is_some_and(|family| family == "SpecialAbilityUpdate")
                && let Some(line) = super::super::field(module, 1, "SpecialObject")
            {
                let name = super::super::scalar(line)?;
                if let Some(template) = files
                    .iter()
                    .flat_map(|file| &file.declarations)
                    .find(|template| template.kind == "Object" && template.name == name)
                    && !selected.contains(&template.name.as_str())
                    && !result.contains(&template.name.as_str())
                {
                    result.push(template.name.as_str());
                }
            }
            let key = match module[0].tokens.get(1).map(String::as_str) {
                Some("SpectreGunshipDeploymentUpdate") => "GunshipTemplateName",
                Some("SpectreGunshipUpdate") => "GattlingTemplateName",
                Some("JetAIUpdate") => "LockonCursor",
                Some("HelicopterSlowDeathBehavior") => "FinalRubbleObject",
                _ => continue,
            };
            let Some(line) = super::super::field(module, 1, key) else {
                continue;
            };
            let name = super::super::scalar(line)?;
            if name.is_empty()
                || name.eq_ignore_ascii_case("NONE")
                || selected.contains(&name)
                || result.contains(&name)
            {
                continue;
            }
            result.push(
                super::super::definition(files, "Object", name)?
                    .name
                    .as_str(),
            );
        }
    }
    Ok(result)
}

fn physical_ocl_dependencies<'a>(
    files: &'a [ContentFile],
    selected: &[&str],
) -> Result<Vec<&'a str>, BoxError> {
    let mut result = Vec::new();
    for name in selected {
        let object = super::super::definition(files, "Object", name)?;
        for module in super::super::blocks(&object.lines, 0, "Behavior")? {
            if module[0].tokens.get(1).is_none_or(|family| {
                !matches!(
                    family.as_str(),
                    "SlowDeathBehavior"
                        | "JetSlowDeathBehavior"
                        | "HelicopterSlowDeathBehavior"
                        | "NeutronMissileSlowDeathBehavior"
                        | "FireSpreadUpdate"
                )
            }) {
                continue;
            }
            for line in module.iter().filter(|line| {
                line.depth == Some(1)
                    && line
                        .tokens
                        .first()
                        .is_some_and(|key| key == "OCL" || key.starts_with("OCL"))
            }) {
                let start = if line.tokens[0] == "OCL" { 2 } else { 1 };
                for name in &line.tokens[start..] {
                    if !files
                        .iter()
                        .flat_map(|file| &file.declarations)
                        .any(|entry| entry.kind == "ObjectCreationList" && &entry.name == name)
                    {
                        continue;
                    }
                    let list = super::super::definition(files, "ObjectCreationList", name)?;
                    for nugget in super::super::blocks(&list.lines, 0, "CreateObject")? {
                        for line in nugget.iter().filter(|line| {
                            line.tokens
                                .first()
                                .is_some_and(|key| key == "ObjectNames" || key == "PutInContainer")
                        }) {
                            for name in &line.tokens[1..] {
                                if let Some(object) = files
                                    .iter()
                                    .flat_map(|file| &file.declarations)
                                    .find(|entry| entry.kind == "Object" && &entry.name == name)
                                    && !result.contains(&object.name.as_str())
                                {
                                    result.push(object.name.as_str());
                                }
                            }
                        }
                    }
                    if !super::super::blocks(&list.lines, 0, "CreateDebris")?.is_empty()
                        && !result.contains(&"GenericDebris")
                    {
                        result.push(
                            super::super::definition(files, "Object", "GenericDebris")?
                                .name
                                .as_str(),
                        );
                    }
                }
            }
        }
    }
    Ok(result)
}

pub fn effective(
    assets: &VirtualAssets,
    selected: &[&str],
) -> Result<(Vec<ContentFile>, BTreeMap<String, TemplateMetadata>), BoxError> {
    let baseline = for_templates(assets, true, selected)?;
    let overrides = overrides(assets)?;
    if overrides.is_empty() {
        for file in &baseline {
            if file
                .declarations
                .iter()
                .any(|declaration| matches!(declaration.kind.as_str(), "Object" | "ObjectReskin"))
                && assets.map_ini_asset(&file.path)?.is_some()
            {
                return Err(
                    "Map-local object content requires original ordered override provenance".into(),
                );
            }
        }
    }
    let metadata = module_metadata::load(&baseline, &overrides, selected)?;
    let mut files = for_templates(assets, false, selected)?;
    super::super::resolve_reskins(&mut files)?;
    module_metadata::reconcile(&mut files, &baseline, &overrides, &metadata)?;
    Ok((files, metadata))
}

#[cfg(test)]
mod tests;
