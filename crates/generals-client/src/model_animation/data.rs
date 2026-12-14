//! `W3DModelDraw` condition parsing and `SparseMatchFinder` selection, EA GPL-3.0+.
use super::{Animations, State};
mod selection;
use crate::skirmish_data::{blocks, definition, field, optional_state_model, scalar};
use generals_assets::{
    content::{self, ContentLine},
    virtual_assets::VirtualAssets,
    w3d::{Model, animation::Clip},
};
use generals_sim::skirmish::ModelFlags;
use generals_sim::skirmish::UnitType;
pub(super) use selection::Selection;
use std::sync::Mutex;
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
};

#[cfg(test)]
mod bridge_tests {
    use super::*;
    #[cfg(local_validation)]
    use generals_assets::map::MapData;
    use generals_assets::virtual_assets::Asset;

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/model_animation/data/bridge_tests/installed_items.rs"
    ));

    #[test]
    fn empty_default_draw_uses_its_real_module_contract_for_every_template() {
        for (name, body, accepted) in [
            (
                "GenericBridge",
                "Draw = W3DDefaultDraw Tag\nEnd",
                Some(true),
            ),
            (
                "GenericBridge",
                "Draw = W3DDefaultDraw Tag\nModel = Test\nEnd",
                None,
            ),
            ("GenericBridge", "Draw = W3DModelDraw Tag\nEnd", Some(false)),
            (
                "GenericBridge",
                "Draw = W3DDefaultDraw A\nEnd\nDraw = W3DDefaultDraw B\nEnd",
                None,
            ),
            ("Other", "Draw = W3DDefaultDraw Tag\nEnd", Some(true)),
        ] {
            let file = content::scan(Asset {
                path: "bridge.ini".into(),
                origin: "original empty draw contract".into(),
                bytes: format!("Object {name}\n{body}\nEnd\n").into_bytes(),
            })
            .unwrap();
            let draws = blocks(&file.declarations[0].lines, 0, "Draw").unwrap();
            if let Some(accepted) = accepted {
                assert_eq!(external_draw(name, &draws).unwrap(), accepted);
                if !accepted {
                    assert!(parse(draws[0]).is_err());
                }
            } else {
                assert!(external_draw(name, &draws).is_err());
            }
        }
    }
}
#[cfg(test)]
mod null_animation_tests {
    use super::*;
    use generals_assets::AssetError;
    #[cfg(local_validation)]
    use generals_assets::virtual_assets::Asset;

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/model_animation/data/null_animation_tests/installed_items.rs"
    ));

    #[test]
    fn animation_file_absence_is_distinct_from_io_and_malformed_payloads() {
        use generals_assets::virtual_assets::Layer;
        use std::{
            fs,
            time::{SystemTime, UNIX_EPOCH},
        };

        let root = std::env::temp_dir().join("generals-client-tests");
        fs::create_dir_all(&root).unwrap();
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = root.join(format!("{}-{unique}", std::process::id()));
        fs::create_dir(&path).unwrap();
        fs::create_dir_all(path.join("art/w3d")).unwrap();
        let assets = VirtualAssets::from_layers(vec![Layer::Loose(path.clone())]);
        assert!(load_motion(&assets, "absent.absent").unwrap().is_none());
        fs::write(path.join("art/w3d/bad.w3d"), [0_u8; 3]).unwrap();
        let malformed = load_motion(&assets, "bad.bad");
        assert!(malformed.is_err());
        assert!(assets.read("art/w3d/bad.w3d").is_ok());
        fs::remove_dir_all(&path).unwrap();
        let Err(io) = load_motion(&assets, "absent.absent") else {
            panic!("removed source directory must remain an I/O error");
        };
        assert!(matches!(
            io.downcast_ref::<AssetError>(),
            Some(AssetError::Io(_))
        ));
    }
}
#[cfg(test)]
mod prototype_tests {
    use super::*;
    use generals_assets::virtual_assets::{Asset, Layer};

    fn draw(source: &str) -> Draw {
        let file = content::scan(Asset {
            path: "prototype.ini".into(),
            origin: "prototype reuse regression".into(),
            bytes: format!("Object Item\nDraw=W3DModelDraw Tag\n{source}\nEnd\nEnd\n").into_bytes(),
        })
        .unwrap();
        let modules = blocks(&file.declarations[0].lines, 0, "Draw").unwrap();
        parse(modules[0]).unwrap()
    }

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/model_animation/data/prototype_tests/installed_items.rs"
    ));

    #[test]
    fn missing_and_malformed_model_attempts_never_enter_the_variant_registry() {
        let root = std::env::temp_dir().join(format!(
            "animation-prototypes-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("art/w3d")).unwrap();
        let assets = VirtualAssets::from_layers(vec![Layer::Loose(root.clone())]);
        let mut draw = draw("DefaultConditionState\nModel=Absent\nEnd");
        let mut models = Vec::new();
        let mut clips = BTreeMap::new();
        let mut variants = ModelVariants::new();
        load_state(
            &assets,
            &mut draw.states[0],
            &mut models,
            &mut clips,
            &mut variants,
        )
        .unwrap();
        assert!(draw.states[0].model.is_none());
        assert!(variants.is_empty());
        std::fs::write(root.join("art/w3d/absent.w3d"), [0_u8; 3]).unwrap();
        assert!(
            load_state(
                &assets,
                &mut draw.states[0],
                &mut models,
                &mut clips,
                &mut variants
            )
            .is_err()
        );
        assert!(variants.is_empty() && models.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }
}
#[cfg(all(test, local_validation))]
mod tree_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/model_animation/data/tree_tests.rs"
    ));
}

// The model index also participates in native render-object reuse. Turret names
// must remain distinct even when the immutable geometry is otherwise equal.
pub(super) type ModelVariants = BTreeMap<(String, Vec<Vec<String>>, [String; 4]), usize>;

// Cloning is required by the original DefaultConditionState inheritance.
#[derive(Clone)]
pub(super) struct Motion {
    pub name: String,
    pub distance: f32,
    pub idle: bool,
}

pub(super) struct Draw {
    pub minimum_lod: usize,
    pub states: Vec<State>,
    // Conditions/ignored flags are immutable after parse; world state replacement rebuilds this.
    pub selection: Mutex<Selection>,
    pub ignored: BTreeSet<String>,
    pub recoil: super::muzzle::Rules,
    pub requires_power: bool,
    pub receives_dynamic_lights: bool,
    pub attach_bone: Option<String>,
    pub attach_offset: [f32; 3],
    pub upgrade_show: Vec<String>,
    pub supply: BTreeMap<usize, std::sync::Arc<crate::world::supply_presentation::SupplyDraw>>,
    pub treads: Option<super::treads::Rules>,
    pub police: bool,
    pub truck_wheels: Option<super::combat_bike::Rules>,
    pub track: Option<String>,
}

impl Draw {
    pub fn select(&self, conditions: &BTreeSet<String>) -> usize {
        self.select_compact(&ModelFlags::from_set(conditions))
    }

    pub fn select_compact(&self, conditions: &ModelFlags) -> usize {
        self.selection.lock().expect("model selection lock").select(
            &self.states,
            &self.ignored,
            conditions,
        )
    }

    fn rebuild_selection(&mut self) {
        *self.selection.get_mut().expect("model selection lock") =
            Selection::compile(&self.states, &self.ignored);
    }
}

pub fn load(
    assets: &VirtualAssets,
    models: &mut Vec<Model>,
    types: &[UnitType],
) -> Result<Animations, Box<dyn Error>> {
    let selected: Vec<_> = types.iter().map(|unit| unit.name.as_str()).collect();
    let (files, _) = crate::skirmish_data::source_files::effective(assets, &selected)?;
    let mut draws = Vec::new();
    let mut trees = BTreeMap::new();
    let mut clips = BTreeMap::new();
    let mut checked_pairs = 0;
    let mut changing_pairs = 0;
    for (type_index, stats) in types.iter().enumerate() {
        let object = definition(&files, "Object", &stats.name)?;
        let blocks = blocks(&object.lines, 0, "Draw")?;
        if load_actor_tree(assets, object, &blocks, type_index, &mut trees)? {
            // SH W3DTreeDraw has no ordinary draw. Its destructor transfers to the buffer.
            draws.push(Vec::new());
            continue;
        }
        if external_draw(&stats.name, &blocks)? {
            if blocks[0][0].tokens[1] == "W3DLaserDraw" && stats.laser_update.is_none() {
                return Err(
                    format!("{} laser draw has no LaserUpdate consumer", stats.name).into(),
                );
            }
            draws.push(Vec::new());
            continue;
        }
        if blocks.is_empty() {
            return Err(format!("{} has no effective primary draw", stats.name).into());
        }
        let mut modules = Vec::new();
        for (module, lines) in blocks.iter().enumerate() {
            if module > 0
                && lines[0]
                    .tokens
                    .get(1)
                    .is_none_or(|name| !matches!(name.as_str(), "W3DModelDraw" | "W3DSupplyDraw"))
            {
                continue;
            }
            let mut draw =
                parse(lines).map_err(|error| format!("{} draw {module}: {error}", stats.name))?;
            draw.truck_wheels = truck_wheels(&files, object, lines, stats)?;
            draw.upgrade_show = stats
                .behavior
                .sub_object_upgrades
                .iter()
                .flat_map(|rules| rules.show.iter().cloned())
                .collect();
            let (checked, changing) =
                preload_draw(assets, &mut draw, models, &mut clips).map_err(|error| {
                    format!("{} draw {module} animation state: {error}", stats.name)
                })?;
            load_supply_draw(&mut draw, lines, stats, models)?;
            checked_pairs += checked;
            changing_pairs += changing;
            if let Some(bone) = &draw.attach_bone {
                draw.attach_offset = modules
                    .iter()
                    .find_map(|prior: &Draw| {
                        models
                            .get(prior.states[prior.select(&BTreeSet::new())].model?)
                            .and_then(|model| model.bone_position(bone))
                    })
                    .unwrap_or([0.0; 3]);
            }
            modules.push(draw);
        }
        draws.push(modules);
    }
    let thresholds = damage_thresholds(assets)?;
    eprintln!(
        "Original animation preload: {} model draw modules, {} animation clips; {checked_pairs} model/clip pairs checked, {changing_pairs} change pose between start and midpoint",
        draws.iter().map(Vec::len).sum::<usize>(),
        clips.len()
    );
    let mut animations = Animations::new(draws, clips, thresholds);
    animations.tree_draws = trees;
    animations.prepare_logical_bones(&files, models, types)?;
    animations.bind_weapon_templates(types);
    for (index, unit) in types.iter().enumerate() {
        let object = definition(&files, "Object", &unit.name)?;
        if let Some(rules) = super::thrust::Rules::load(&files, object)? {
            animations.thrust.insert(index, rules);
        }
    }
    Ok(animations)
}

fn load_actor_tree(
    assets: &VirtualAssets,
    object: &content::Declaration,
    draws: &[&[ContentLine]],
    type_index: usize,
    trees: &mut BTreeMap<usize, (std::sync::Arc<crate::world::tree_buffer::data::Data>, f32)>,
) -> Result<bool, Box<dyn Error>> {
    if !draws.first().is_some_and(|draw| {
        draw[0]
            .tokens
            .get(1)
            .is_some_and(|family| family == "W3DTreeDraw")
    }) {
        return Ok(false);
    }
    if draws.len() != 1 {
        return Err(format!(
            "{}: additional actor tree draw modules unsupported",
            object.name
        )
        .into());
    }
    let model = crate::skirmish_data::normal_draw_model(assets, draws[0])?;
    let tree = crate::world::tree_buffer::data::Data::load(assets, draws[0], &model)?;
    let scale = field(&object.lines, 0, "Scale")
        .map(scalar)
        .transpose()?
        .map(crate::skirmish_data::source_real)
        .transpose()?
        .unwrap_or(1.0);
    trees.insert(type_index, (std::sync::Arc::new(tree), scale));
    Ok(true)
}

fn load_supply_draw(
    draw: &mut Draw,
    lines: &[ContentLine],
    stats: &UnitType,
    models: &[Model],
) -> Result<(), Box<dyn Error>> {
    if lines[0]
        .tokens
        .get(1)
        .is_some_and(|name| name == "W3DSupplyDraw")
    {
        let warehouse = stats
            .supply
            .warehouse
            .as_ref()
            .ok_or("supply draw without warehouse module")?;
        let prefix = field(lines, 1, "SupplyBonePrefix")
            .map(scalar)
            .transpose()?;
        for model in draw.states.iter().filter_map(|state| state.render_model) {
            draw.supply.insert(
                model,
                std::sync::Arc::new(crate::world::supply_presentation::SupplyDraw::new(
                    &models[model],
                    prefix,
                    warehouse.starting_boxes,
                    warehouse.delete_when_empty,
                )?),
            );
        }
    }
    Ok(())
}

fn truck_wheels(
    files: &[content::ContentFile],
    object: &content::Declaration,
    draw: &[ContentLine],
    stats: &UnitType,
) -> Result<Option<super::combat_bike::Rules>, Box<dyn Error>> {
    use super::combat_bike::Rules;
    let family = draw[0].tokens[1].as_str();
    if stats.combat_bike.is_some()
        || stats
            .live_physics
            .as_ref()
            .is_some_and(|rules| rules.truck_suspension)
    {
        return Rules::load(files, object, draw).map(Some);
    }
    if matches!(family, "W3DTruckDraw" | "W3DOverlordTruckDraw")
        && stats.kind_of.iter().any(|kind| kind == "VEHICLE")
    {
        return Rules::load_wheels(draw).map(Some);
    }
    Ok(None)
}

fn external_draw(name: &str, draws: &[&[ContentLine]]) -> Result<bool, Box<dyn Error>> {
    if draws.first().is_some_and(|draw| {
        draw[0]
            .tokens
            .get(1)
            .is_some_and(|module| module == "W3DLaserDraw")
    }) {
        // W3DLaserDraw is a DrawModule, not W3DModelDraw. Its LaserUpdate
        // endpoints and beam geometry are consumed by laser_beam.
        if draws.len() != 1 {
            return Err("multiple draws on a native laser template are unsupported".into());
        }
        return Ok(true);
    }
    if draws.first().is_some_and(|draw| {
        draw[0]
            .tokens
            .get(1)
            .is_some_and(|module| module == "W3DDefaultDraw")
    }) {
        // W3DDefaultDraw has no render object outside LOAD_TEST_ASSETS.
        if draws.len() != 1 || draws[0].len() != 2 {
            return Err("W3DDefaultDraw requires its original single empty module".into());
        }
        return Ok(true);
    }
    // CreateDebris supplies this draw's model, outside condition-state RNG.
    Ok(name == "GenericDebris"
        && draws.len() == 1
        && draws[0][0]
            .tokens
            .get(1)
            .is_some_and(|module| module == "W3DDebrisDraw"))
}

#[cfg(test)]
#[cfg(local_validation)]
fn source_files(assets: &VirtualAssets) -> Result<Vec<content::ContentFile>, Box<dyn Error>> {
    let mut files = [
        "factionbuilding",
        "civilianbuilding",
        "civilianprop",
        "natureprop",
        "techbuildings",
        "civilianunit",
        "system",
        "hulk",
        "weaponobjects",
        "americaair",
        "americamiscunit",
        "chinaair",
        "chinamiscunit",
        "glaair",
        "glamiscunit",
        "gc_chem_glasystem",
        "americainfantry",
        "americavehicle",
        "chinainfantry",
        "chinavehicle",
        "glainfantry",
        "glavehicle",
    ]
    .into_iter()
    .map(|name| content::scan(assets.read(&format!("data/ini/object/{name}.ini"))?))
    .collect::<Result<Vec<_>, generals_assets::AssetError>>()?;
    for path in [
        "data/ini/crate.ini",
        "data/ini/gamedata.ini",
        "data/ini/default/object.ini",
    ] {
        files.push(content::scan(assets.read(path)?)?);
    }
    crate::skirmish_data::resolve_reskins(&mut files)?;
    Ok(files)
}

fn preload_draw(
    assets: &VirtualAssets,
    draw: &mut Draw,
    models: &mut Vec<Model>,
    clips: &mut BTreeMap<String, Clip>,
) -> Result<(usize, usize), Box<dyn Error>> {
    // W3DModelDraw validates every authored condition state before playback.
    // A client flag whitelist cannot determine the authoritative public-bone cache.
    let mut variants = ModelVariants::new();
    let mut checked_pairs = 0;
    let mut changing_pairs = 0;
    for state in &mut draw.states {
        let (checked, changing) = load_state(assets, state, models, clips, &mut variants)?;
        checked_pairs += checked;
        changing_pairs += changing;
    }
    super::render_objects::bind(assets, draw, models)?;
    Ok((checked_pairs, changing_pairs))
}

impl Animations {
    fn bind_weapon_templates(&mut self, types: &[UnitType]) {
        self.animate_when_disabled = types
            .iter()
            .map(|unit| {
                unit.kind_of
                    .iter()
                    .any(|kind| kind == "PRODUCED_AT_HELIPAD")
            })
            .collect();
        self.weapon_contexts = types
            .iter()
            .map(|unit| {
                (0..unit.weapon_template_count())
                    .map(|index| {
                        let (slot, flags) = unit.weapon_context(index);
                        let uses_launch_door =
                            unit.battle_plan.is_some() || unit.behavior.nuclear_launcher.is_some();
                        (slot, flags | (u16::from(uses_launch_door) << 3))
                    })
                    .collect()
            })
            .collect();
        self.weapon_clips = types
            .iter()
            .map(|unit| {
                (0..unit.weapon_template_count())
                    .map(|index| {
                        unit.weapon_template(index)
                            .map_or(0, |weapon| weapon.clip_size)
                    })
                    .collect()
            })
            .collect();
    }

    pub fn load_world(
        &mut self,
        assets: &VirtualAssets,
        models: &mut Vec<Model>,
        objects: &crate::playtest_view::WorldObjects,
    ) -> Result<(), Box<dyn Error>> {
        let definitions = crate::content::world_data::object_definitions(assets)?;
        for object in &objects.0 {
            let Some(source) = &object.animation else {
                continue;
            };
            if self.world_draws.contains_key(&object.model_index) {
                continue;
            }
            let definition = definitions
                .get(&source.template)
                .ok_or("world animation template missing")?;
            let modules = blocks(&definition.lines, 0, "Draw")?;
            let lines = modules
                .into_iter()
                .find(|lines| lines[0].tokens.get(2) == Some(&source.module))
                .ok_or("world animation module missing")?;
            let mut draw = parse(lines)?;
            let selected = draw.select(&source.conditions);
            let mut state = draw.states.remove(selected);
            let mut variants = ModelVariants::new();
            load_state(assets, &mut state, models, &mut self.clips, &mut variants)?;
            draw.states = vec![state];
            draw.rebuild_selection();
            self.world_draws.insert(object.model_index, draw);
        }
        Ok(())
    }
}

/// Noncatalog map draws have fixed authored environment conditions. Catalog
/// actors use the ordinary player path with live simulation conditions instead.
pub fn world_animation(
    lines: &[ContentLine],
    conditions: &BTreeSet<String>,
) -> Result<bool, Box<dyn Error>> {
    let draw = parse(lines)?;
    Ok(!draw.states[draw.select(conditions)].motions.is_empty())
}

pub fn condition_state(
    lines: &[ContentLine],
    conditions: &BTreeSet<String>,
) -> Result<Vec<ContentLine>, Box<dyn Error>> {
    let draw = parse(lines)?;
    Ok(state_lines(&draw.states[draw.select(conditions)]))
}

fn state_lines(state: &State) -> Vec<ContentLine> {
    state
        .fields
        .iter()
        .enumerate()
        .map(|(index, tokens)| ContentLine {
            line: u32::try_from(index).expect("bounded state lines"),
            tokens: tokens.clone(),
            raw: String::new(),
            assigned: true,
            depth: Some(2),
        })
        .collect()
}

fn damage_thresholds(assets: &VirtualAssets) -> Result<[f32; 2], Box<dyn Error>> {
    let global = content::scan(assets.read("data/ini/gamedata.ini")?)?;
    let lines = &global
        .declarations
        .iter()
        .find(|item| item.kind == "GameData")
        .ok_or("missing GameData")?
        .lines;
    let thresholds = ["UnitDamagedThreshold", "UnitReallyDamagedThreshold"].map(|name| {
        field(lines, 0, name)
            .ok_or_else(|| format!("missing {name}"))
            .and_then(|line| scalar(line).map_err(|error| error.to_string()))
            .and_then(|value| value.parse::<f32>().map_err(|error| error.to_string()))
    });
    let [damaged, really_damaged] = thresholds;
    let thresholds = [damaged?, really_damaged?];
    if thresholds
        .iter()
        .any(|value| !value.is_finite() || !(0.0..=1.0).contains(value))
        || thresholds[0] < thresholds[1]
    {
        return Err("invalid source damage thresholds".into());
    }
    Ok(thresholds)
}

pub(super) fn load_state(
    assets: &VirtualAssets,
    state: &mut State,
    models: &mut Vec<Model>,
    clips: &mut BTreeMap<String, Clip>,
    variants: &mut ModelVariants,
) -> Result<(usize, usize), Box<dyn Error>> {
    if state.name.is_empty() || state.name.eq_ignore_ascii_case("NONE") {
        return Ok((0, 0));
    }
    let key = (
        state.name.to_ascii_lowercase(),
        state
            .fields
            .iter()
            .filter(|line| {
                line.first().is_some_and(|field| {
                    matches!(field.as_str(), "HideSubObject" | "ShowSubObject")
                })
            })
            .cloned()
            .collect(),
        super::render_objects::turret_names(state),
    );
    let existing = variants.get(&key).copied();
    let loaded = if existing.is_some() {
        None
    } else {
        optional_state_model(assets, &state.name, &state_lines(state))
            .map_err(|error| format!("{} model: {error}", state.name))?
    };
    let model = existing.map(|index| &models[index]).or(loaded.as_ref());
    let (checked_pairs, changing) = validate_motions(assets, state, model, clips)?;
    state.hlod = model.as_ref().is_some_and(|model| model.hlod);
    state.model = existing.map_or_else(
        || {
            loaded.map(|model| {
                let index = models.len();
                models.push(model);
                variants.insert(key, index);
                index
            })
        },
        Some,
    );
    state.render_model = state.model;
    Ok((checked_pairs, changing))
}

fn validate_motions(
    assets: &VirtualAssets,
    state: &State,
    model: Option<&Model>,
    clips: &mut BTreeMap<String, Clip>,
) -> Result<(usize, usize), Box<dyn Error>> {
    let mut checked = BTreeSet::new();
    let mut checked_pairs = 0;
    let mut changing = 0;
    for motion in &state.motions {
        if !checked.insert(motion.name.as_str()) {
            continue;
        }
        if !clips.contains_key(&motion.name) {
            let Some(clip) = Clip::load_asset(assets, &motion.name, clips)? else {
                continue;
            };
            clips.insert(motion.name.clone(), clip);
        }
        let clip = &clips[&motion.name];
        let Some(model) = model else {
            continue;
        };
        checked_pairs += 1;
        let context = |error| {
            format!(
                "model {} with clip {} (declared hierarchy {}): {error}",
                state.name, clip.name, clip.hierarchy
            )
        };
        let first = model.pose(clip, 0.0).map_err(context)?;
        let middle = model
            .pose(clip, f32::from(clip.frame_count - 1) * 0.5)
            .map_err(context)?;
        if first.iter().zip(&middle).any(|(left, right)| {
            left.visible != right.visible
                || left
                    .positions
                    .iter()
                    .flatten()
                    .zip(right.positions.iter().flatten())
                    .any(|(left, right)| left.to_bits() != right.to_bits())
        }) {
            changing += 1;
        }
    }
    Ok((checked_pairs, changing))
}

#[cfg(test)]
fn load_motion(assets: &VirtualAssets, name: &str) -> Result<Option<Clip>, Box<dyn Error>> {
    Clip::load_asset(assets, name, &mut BTreeMap::new())
}

pub(super) fn parse(lines: &[ContentLine]) -> Result<Draw, Box<dyn Error>> {
    let mut states: Vec<State> = Vec::new();
    let mut default: Option<State> = None;
    for (index, line) in lines.iter().enumerate() {
        if line.depth != Some(1) {
            continue;
        }
        let Some(kind) = line.tokens.first() else {
            continue;
        };
        if kind == "AliasConditionState" {
            let previous = states
                .iter_mut()
                .rev()
                .find(|state| state.transition.is_none())
                .ok_or("alias without previous state")?;
            previous.conditions.push(flags(&line.tokens[1..]));
            continue;
        }
        if !matches!(
            kind.as_str(),
            "DefaultConditionState" | "ConditionState" | "TransitionState"
        ) {
            continue;
        }
        let end = lines[index + 1..]
            .iter()
            .position(|line| {
                line.depth == Some(1)
                    && line
                        .tokens
                        .first()
                        .is_some_and(|key| key.eq_ignore_ascii_case("End"))
            })
            .ok_or("unclosed draw state")?;
        let body = &lines[index + 1..index + 1 + end];
        let mut state = default.clone().unwrap_or_else(State::empty);
        state.conditions = vec![flags(&line.tokens[1..])];
        state.transition = None;
        if kind == "TransitionState" {
            // Native PARSE_TRANSITION consumes two keys without checking trailing tokens.
            let [_, from, to, ..] = line.tokens.as_slice() else {
                return Err(format!("TransitionState needs two keys at line {}", line.line).into());
            };
            if from.eq_ignore_ascii_case(to) {
                return Err(
                    format!("TransitionState repeats its key at line {}", line.line).into(),
                );
            }
            state.transition = Some((from.to_ascii_lowercase(), to.to_ascii_lowercase()));
            state.key.clear();
            state.finish_key.clear();
        }
        parse_fields(&mut state, body)?;
        if kind == "DefaultConditionState" {
            if !states.is_empty() || default.is_some() {
                return Err("invalid default state order".into());
            }
            default = Some(state.clone());
        }
        states.push(state);
    }
    if states.is_empty() {
        return Err("draw has no states".into());
    }
    let ignored = field(lines, 1, "IgnoreConditionStates")
        .map_or_else(BTreeSet::new, |line| flags(&line.tokens[1..]));
    Ok(Draw {
        minimum_lod: minimum_lod(lines)?,
        police: lines[0]
            .tokens
            .get(1)
            .is_some_and(|name| name == "W3DPoliceCarDraw"),
        truck_wheels: None,
        treads: super::treads::Rules::load(lines)?,
        track: field(lines, 1, "TrackMarks")
            .map(scalar)
            .transpose()?
            .map(str::to_ascii_lowercase),
        supply: BTreeMap::new(),
        upgrade_show: Vec::new(),
        attach_bone: field(lines, 1, "AttachToBoneInAnotherModule")
            .map(scalar)
            .transpose()?
            .map(str::to_owned),
        attach_offset: [0.0; 3],
        receives_dynamic_lights: receives_dynamic_lights(lines)?,
        requires_power: field(lines, 1, "AnimationsRequirePower")
            .map(scalar)
            .transpose()?
            .is_none_or(|value| !value.eq_ignore_ascii_case("No")),
        selection: Mutex::new(Selection::compile(&states, &ignored)),
        states,
        ignored,
        recoil: super::muzzle::Rules::parse(lines)?,
    })
}

fn minimum_lod(lines: &[ContentLine]) -> Result<usize, Box<dyn Error>> {
    field(lines, 1, "MinLODRequired")
        .map(scalar)
        .transpose()?
        .map_or(Ok(0), |name| match name.to_ascii_lowercase().as_str() {
            "low" => Ok(0),
            "medium" => Ok(1),
            "high" => Ok(2),
            "veryhigh" => Ok(3),
            "custom" => Ok(4),
            _ => Err(format!("invalid draw MinLODRequired {name}").into()),
        })
}

fn receives_dynamic_lights(lines: &[ContentLine]) -> Result<bool, Box<dyn Error>> {
    field(lines, 1, "ReceivesDynamicLights")
        .map(scalar)
        .transpose()?
        .map_or(Ok(true), |value| {
            match value.to_ascii_uppercase().as_str() {
                "YES" => Ok(true),
                "NO" => Ok(false),
                _ => Err("invalid ReceivesDynamicLights".into()),
            }
        })
}

fn flags(tokens: &[String]) -> BTreeSet<String> {
    tokens
        .iter()
        .filter(|token| !token.eq_ignore_ascii_case("NONE"))
        .map(|token| token.to_ascii_uppercase())
        .collect()
}

fn parse_fields(state: &mut State, lines: &[ContentLine]) -> Result<(), Box<dyn Error>> {
    let mut replaced_animations = false;
    for line in lines {
        let Some(key) = line.tokens.first() else {
            continue;
        };
        match key.as_str() {
            "Model" => state.name = scalar(line)?.to_ascii_lowercase(),
            "Animation" | "IdleAnimation" => {
                if !replaced_animations {
                    state.motions.clear();
                    replaced_animations = true;
                }
                read_motion(state, line)?;
            }
            "AnimationMode" => state.mode = scalar(line)?.to_ascii_uppercase(),
            "TransitionKey" => state.key = scalar(line)?.to_ascii_lowercase(),
            "WaitForStateToFinishIfPossible" => {
                state.finish_key = scalar(line)?.to_ascii_lowercase();
            }
            "Flags" => state.flags = flags(&line.tokens[1..]),
            "AnimationSpeedFactorRange" => {
                let [_, low, high] = line.tokens.as_slice() else {
                    return Err("invalid animation speed range".into());
                };
                state.speed = [low.parse()?, high.parse()?];
                if state
                    .speed
                    .iter()
                    .any(|speed| !speed.is_finite() || *speed <= 0.0)
                    || state.speed[0] > state.speed[1]
                {
                    return Err("invalid animation speed factors".into());
                }
            }
            _ => {}
        }
        if matches!(key.as_str(), "HideSubObject" | "ShowSubObject")
            && line
                .tokens
                .get(1)
                .is_some_and(|name| name.eq_ignore_ascii_case("NONE"))
        {
            state
                .fields
                .retain(|tokens| !matches!(tokens[0].as_str(), "HideSubObject" | "ShowSubObject"));
        } else {
            state.fields.push(line.tokens.clone());
        }
    }
    if !matches!(
        state.mode.as_str(),
        "ONCE" | "LOOP" | "ONCE_BACKWARDS" | "LOOP_BACKWARDS" | "LOOP_PINGPONG" | "MANUAL"
    ) {
        return Err(format!("unsupported animation mode {}", state.mode).into());
    }
    Ok(())
}

fn read_motion(state: &mut State, line: &ContentLine) -> Result<(), Box<dyn Error>> {
    let name = line
        .tokens
        .get(1)
        .ok_or("animation name missing")?
        .to_ascii_lowercase();
    if name == "none" {
        return Ok(());
    }
    let distance = line
        .tokens
        .get(2)
        .map_or(Ok(0.0), |value| value.parse::<f32>())?;
    let repeats = line
        .tokens
        .get(3)
        .map_or(Ok(1), |value| value.parse::<i32>())?
        .max(1);
    if repeats > 1024 || !distance.is_finite() || distance < 0.0 {
        return Err("invalid animation weight/distance".into());
    }
    for _ in 0..repeats {
        state.motions.push(Motion {
            name: name.clone(),
            distance,
            idle: line.tokens[0] == "IdleAnimation",
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[cfg(local_validation)]
    use super::Animations;
    #[cfg(local_validation)]
    use super::BTreeMap;
    #[cfg(local_validation)]
    use super::VirtualAssets;
    use super::blocks;
    #[cfg(local_validation)]
    use super::definition;
    use super::flags;
    use super::parse;
    #[cfg(local_validation)]
    use super::preload_draw;
    #[cfg(local_validation)]
    use super::source_files;
    use generals_assets::{content, virtual_assets::Asset};

    #[test]
    fn default_draw_is_a_real_empty_draw_for_any_authored_template() {
        let file = content::scan(Asset {
            path: "fixture.ini".into(),
            origin: "test".into(),
            bytes: b"Object Invisible\nDraw=W3DDefaultDraw Tag\nEnd\nEnd\n".to_vec(),
        })
        .unwrap();
        let draws = blocks(&file.declarations[0].lines, 0, "Draw").unwrap();
        assert!(super::external_draw("Invisible", &draws).unwrap());
        let file = content::scan(Asset {
            path: "fixture.ini".into(),
            origin: "test".into(),
            bytes: b"Object Invalid\nDraw=W3DDefaultDraw Tag\nModel=Unexpected\nEnd\nEnd\n"
                .to_vec(),
        })
        .unwrap();
        let draws = blocks(&file.declarations[0].lines, 0, "Draw").unwrap();
        assert!(super::external_draw("Invalid", &draws).is_err());
    }

    #[test]
    fn transition_uses_first_two_keys_in_the_installed_command_center_declaration() {
        let file = content::scan(Asset {
            path: "fixture.ini".into(), origin: "test".into(),
            bytes: b"Object AmericaCommandCenter\nDraw=W3DModelDraw Tag\nDefaultConditionState\nModel=BASE\nEnd\nTransitionState=UP_SNOW NIGHT DOWN_DEFAULT\nAnimation=BASE.DOWN\nEnd\nEnd\nEnd\n".to_vec(),
        }).unwrap();
        let draw = parse(&file.declarations[0].lines).unwrap();
        assert_eq!(
            draw.states[1].transition.as_ref(),
            Some(&("up_snow".into(), "night".into()))
        );
        assert_eq!(draw.states[1].name, "base");
        assert_eq!(draw.states[1].motions[0].name, "base.down");
    }

    #[test]
    fn transition_rejects_missing_or_identical_keys() {
        for header in ["ONLY_ONE", "SAME same"] {
            let file = content::scan(Asset {
                path: "fixture.ini".into(), origin: "test".into(),
                bytes: format!("Object Item\nDraw=W3DModelDraw Tag\nDefaultConditionState\nModel=BASE\nEnd\nTransitionState={header}\nEnd\nEnd\nEnd\n").into_bytes(),
            }).unwrap();
            let Err(error) = parse(&file.declarations[0].lines) else {
                panic!("invalid transition accepted");
            };
            assert!(error.to_string().contains("TransitionState"));
        }
    }

    #[test]
    fn default_animation_is_replaced_while_model_and_alias_are_inherited() {
        let file = content::scan(Asset { path: "fixture.ini".into(), origin: "test".into(), bytes: b"Object Infantry\nDraw=W3DModelDraw Tag\nDefaultConditionState\nModel=BODY\nIdleAnimation=RIG.IDLE 0 9\nAnimationMode=ONCE\nEnd\nConditionState=MOVING\nAnimation=RIG.RUN 30\nAnimationMode=LOOP\nEnd\nAliasConditionState=MOVING CARRYING\nEnd\nEnd\n".to_vec() }).unwrap();
        let draw = parse(&file.declarations[0].lines).unwrap();
        assert_eq!(draw.states[0].motions.len(), 9);
        let moving = &draw.states[1];
        assert_eq!(moving.name, "body");
        assert_eq!(moving.motions.len(), 1);
        assert_eq!(moving.motions[0].name, "rig.run");
        assert_eq!(moving.conditions.len(), 2);
        assert_eq!(
            draw.select(&flags(&["MOVING".into(), "CARRYING".into()])),
            1
        );
        assert_eq!(draw.select(&flags(&["CARRYING".into()])), 1);
    }

    #[test]
    fn condition_none_does_not_create_default_inheritance() {
        let file = content::scan(Asset { path: "fixture.ini".into(), origin: "test".into(), bytes: b"Object Building\nDraw=W3DModelDraw Tag\nConditionState=NONE\nModel=BASE\nAnimation=BASE.LOOP\nEnd\nConditionState=DAMAGED\nModel=BROKEN\nEnd\nEnd\nEnd\n".to_vec() }).unwrap();
        let draw = parse(&file.declarations[0].lines).unwrap();
        assert!(draw.states[1].motions.is_empty());
        assert_eq!(draw.states[1].name, "broken");
        assert_eq!(draw.select(&flags(&["UNRELATED".into()])), 0);
    }

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/model_animation/data/tests/installed_items.rs"
    ));
}
