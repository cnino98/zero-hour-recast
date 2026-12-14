//! Authored normal/conditional models and geometry-dependent object bindings.
use super::{
    ContentLine, Declaration, Error, Model, UnitType, VirtualAssets, blocks, field, fire, parking,
    scalar, spawn, text,
};

pub(super) fn bind_authored_model(
    object: &Declaration,
    model: &Model,
    stats: &mut UnitType,
    name: &str,
) -> Result<(), Box<dyn Error>> {
    stats.parking = parking::load(object)?;
    if let Some(rules) = &mut stats.death_lifecycle {
        for death in &mut rules.slow {
            if let generals_sim::skirmish::death_lifecycle::Derived::Helicopter(rule) =
                &mut death.derived
            {
                rule.blade_point = model.bone_position(&rule.blade_bone);
                if !rule.particle_bone.is_empty() {
                    rule.particle_point =
                        model.bone_position(&rule.particle_bone).unwrap_or([0.0; 3]);
                }
            }
        }
    }
    spawn::bind(object, model, stats).map_err(|error| format!("{name} spawn points: {error}"))?;
    crate::content::supply_data::load(object, model, stats)
        .map_err(|error| format!("{name} supply data: {error}"))?;
    if !blocks(&object.lines, 0, "Behavior")?.iter().any(|module| {
        module[0]
            .tokens
            .get(1)
            .is_some_and(|family| family == "HelixContain")
    }) && (!stats.behavior.attachments.is_empty()
        || (blocks(&object.lines, 0, "Behavior")?.iter().any(|module| {
            module[0]
                .tokens
                .get(1)
                .is_some_and(|family| family == "OverlordContain")
        }) && stats
            .contain
            .as_ref()
            .is_some_and(|rules| !rules.payload_templates.is_empty())))
    {
        stats.attachment_point = model
            .bone_position("FIREPOINT01")
            .ok_or("attachment carrier lacks FIREPOINT01")?;
    }
    Ok(())
}

pub fn normal_model(assets: &VirtualAssets, object: &Declaration) -> Result<Model, Box<dyn Error>> {
    // The normal state also supplies the placement preview and neutral map model.
    let draws = blocks(&object.lines, 0, "Draw")?;
    let draw = draws.first().ok_or("object has no Draw module")?;
    let debris = object.name == "GenericDebris"
        && draw[0]
            .tokens
            .get(1)
            .is_some_and(|name| name == "W3DDebrisDraw");
    let default_draw = draw[0]
        .tokens
        .get(1)
        .is_some_and(|name| name == "W3DDefaultDraw");
    if default_draw && draw.len() != 2 {
        return Err("W3DDefaultDraw requires its original empty draw module".into());
    }
    let laser = draw[0]
        .tokens
        .get(1)
        .is_some_and(|family| family == "W3DLaserDraw");
    if default_draw
        || laser
        || fire::OBJECTS.contains(&object.name.as_str())
        || (draw[0]
            .tokens
            .get(1)
            .is_some_and(|family| family == "W3DModelDraw")
            && field(normal_state(draw)?, 2, "Model")
                .map(scalar)
                .transpose()?
                .is_some_and(|name| name.eq_ignore_ascii_case("NONE")))
        || object.name == "GLAInfantryAngryMobNexus"
        || debris
    {
        if draws.len() != 1
            || (!debris
                && !default_draw
                && !laser
                && !text(normal_state(draw)?, 2, "Model")?.eq_ignore_ascii_case("NONE"))
        {
            return Err("fire object must retain original invisible draw".into());
        }
        return Ok(absent_drawable_model());
    }
    let model = normal_draw_model(assets, draw)?;
    if model.emitter.is_some() {
        crate::effects::w3d_emitter::validate_object(object)?;
    }
    Ok(model)
}

const fn absent_drawable_model() -> Model {
    Model {
        hlod: false,
        emitter: None,
        shadow_lod: None,
        scene_sphere: None,
        scene_bounds: generals_assets::w3d::Bounds {
            min: [0.0; 3],
            max: [0.0; 3],
        },
        meshes: Vec::new(),
        bone_names: Vec::new(),
        hierarchy: None,
        bounds: generals_assets::w3d::Bounds {
            min: [0.0; 3],
            max: [0.0; 3],
        },
    }
}

pub fn normal_draw_model(
    assets: &VirtualAssets,
    draw: &[ContentLine],
) -> Result<Model, Box<dyn Error>> {
    let tree = draw[0]
        .tokens
        .get(1)
        .is_some_and(|module| module == "W3DTreeDraw");
    let direct = tree
        || draw[0]
            .tokens
            .get(1)
            .is_some_and(|module| module == "W3DPropDraw");
    let state = if direct { draw } else { normal_state(draw)? };
    let name = if direct {
        text(draw, 1, "ModelName")?
    } else {
        text(state, 2, "Model")?
    };
    let mut model = if direct {
        state_model(assets, name, state)?
    } else {
        let Some(model) = optional_state_model(assets, name, state)? else {
            return Ok(absent_drawable_model());
        };
        model
    };
    if let Some(definition) = &model.emitter {
        crate::effects::w3d_emitter::validate_draw(draw, definition)?;
    }
    hide_idle_effects(&mut model, state);
    if tree {
        let texture = text(draw, 1, "TextureName")?;
        for mesh in &mut model.meshes {
            if let Some(materials) = &mut mesh.materials {
                for entry in &mut materials.textures {
                    texture.clone_into(&mut entry.name);
                }
            }
        }
    }
    Ok(model)
}

pub fn conditional_draw_model(
    assets: &VirtualAssets,
    draw: &[ContentLine],
    conditions: &std::collections::BTreeSet<String>,
) -> Result<Model, Box<dyn Error>> {
    let state = crate::model_animation::condition_state(draw, conditions)?;
    let name = field(&state, 2, "Model")
        .map(scalar)
        .transpose()?
        .unwrap_or("");
    if name.is_empty() || name.eq_ignore_ascii_case("NONE") {
        return Ok(Model::null());
    }
    let Some(mut model) = optional_state_model(assets, name, &state)? else {
        return Ok(absent_drawable_model());
    };
    if let Some(definition) = &model.emitter {
        crate::effects::w3d_emitter::validate_draw(draw, definition)?;
    }
    hide_idle_effects(&mut model, &state);
    Ok(model)
}

pub fn optional_state_model(
    assets: &VirtualAssets,
    name: &str,
    state: &[ContentLine],
) -> Result<Option<Model>, Box<dyn Error>> {
    match state_model(assets, name, state) {
        Ok(model) => Ok(Some(model)),
        Err(error)
            if matches!(error.downcast_ref::<generals_assets::AssetError>(),
            Some(generals_assets::AssetError::Missing(path)) if path == &format!("art/w3d/{}.w3d", name.to_ascii_lowercase())) =>
        {
            // W3DModelDraw::setModelState keeps a null render object if the
            // authored prototype is absent. Its owning object keeps updating.
            eprintln!("Original draw model unavailable: {name}");
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

pub fn state_model(
    assets: &VirtualAssets,
    name: &str,
    state: &[ContentLine],
) -> Result<Model, Box<dyn Error>> {
    if name.eq_ignore_ascii_case("None") {
        return Err("primary normal model is invisible".into());
    }
    // WW3DAssetManager::Find_Prototype always supplies the built-in NULL object.
    if name.eq_ignore_ascii_case("NULL") {
        return Ok(Model::null());
    }
    let mut model = Model::load(assets, name)?;
    if let Some(definition) = &model.emitter {
        crate::effects::w3d_emitter::validate(definition)?;
    }
    for (name, hidden) in subobject_visibility(state) {
        model.set_subobject_hidden(name, hidden);
    }
    for mesh in &mut model.meshes {
        if mesh.name.contains("HEADLIGHT") {
            mesh.attributes |= 0x1000;
        }
    }
    Ok(model)
}

pub(super) fn subobject_visibility(state: &[ContentLine]) -> Vec<(&str, bool)> {
    let mut entries: Vec<(&str, bool)> = Vec::new();
    // W3DModelDraw::parseShowHideSubObject updates duplicate names in place;
    // first insertion order controls later parent/child visibility overrides.
    for line in state {
        let Some(key) = line.tokens.first() else {
            continue;
        };
        if !matches!(key.as_str(), "HideSubObject" | "ShowSubObject") {
            continue;
        }
        if line
            .tokens
            .get(1)
            .is_some_and(|name| name.eq_ignore_ascii_case("NONE"))
        {
            entries.clear();
            continue;
        }
        for name in &line.tokens[1..] {
            let hidden = key == "HideSubObject";
            if let Some(entry) = entries
                .iter_mut()
                .find(|entry| entry.0.eq_ignore_ascii_case(name))
            {
                entry.1 = hidden;
            } else {
                entries.push((name, hidden));
            }
        }
    }
    entries
}

// W3DModelDraw::validateWeaponBarrelInfo/hideAllMuzzleFlashes and
// hideAllHeadlights at the pinned SuperHackers revision. Placement and neutral
// models hide flashes at load; animated units retain them for per-shot visibility.
pub(super) fn hide_idle_effects(model: &mut Model, state: &[ContentLine]) {
    let mut hidden = Vec::new();
    for slot in ["PRIMARY", "SECONDARY", "TERTIARY"] {
        let names = [
            "WeaponFireFXBone",
            "WeaponRecoilBone",
            "WeaponMuzzleFlash",
            "WeaponLaunchBone",
        ]
        .map(|key| {
            state
                .iter()
                .rev()
                .find(|line| {
                    line.depth == Some(2)
                        && line.tokens.first().is_some_and(|value| value == key)
                        && line
                            .tokens
                            .get(1)
                            .is_some_and(|value| value.eq_ignore_ascii_case(slot))
                })
                .and_then(|line| line.tokens.get(2))
        });
        let public = names.map(|name| name.map(|name| model.public_bone_indices(name)));
        let find_bone = |role: usize, name: &str, numbered: bool| {
            let index = *public[role].as_ref()?.get(&name.to_ascii_lowercase())?;
            (index != 0 || (!numbered && role == 3)).then(|| &model.bone_names[index])
        };
        let mut numbered = false;
        for index in 1..=99 {
            let bones: [Option<&String>; 4] = std::array::from_fn(|role| {
                names[role].and_then(|name| find_bone(role, &format!("{name}{index:02}"), true))
            });
            if bones.iter().all(Option::is_none) {
                break;
            }
            numbered = true;
            if let Some(bone) = bones[2] {
                hidden.push(bone.as_str());
            }
        }
        if !numbered && let Some(bone) = names[2].and_then(|name| find_bone(2, name, false)) {
            hidden.push(bone.as_str());
        }
    }
    for bone in hidden {
        if let Some(mesh) = model
            .meshes
            .iter_mut()
            .find(|mesh| mesh.bone_name.as_deref() == Some(bone))
        {
            mesh.attributes |= 0x1000;
        }
    }
    for mesh in &mut model.meshes {
        if mesh.name.contains("HEADLIGHT") {
            mesh.attributes |= 0x1000;
        }
    }
}

pub(super) fn normal_state(draw: &[ContentLine]) -> Result<&[ContentLine], Box<dyn Error>> {
    if let Some(default) = blocks(draw, 1, "DefaultConditionState")?.first() {
        return Ok(*default);
    }
    blocks(draw, 1, "ConditionState")?
        .into_iter()
        .find(|state| {
            // W3DModelDraw's PARSE_NORMAL sees a bare header as an empty
            // ModelConditionFlags mask, the same normal state as NONE.
            let conditions = &state[0].tokens[1..];
            conditions.is_empty()
                || matches!(conditions, [value] if value.eq_ignore_ascii_case("NONE"))
        })
        .ok_or_else(|| "primary Draw has no normal condition state".into())
}
