//! Original `W3DModelDraw` state/animation playback (EA GPL-3.0-or-later).
//! Reference revision: `SuperHackers` 2bfaea60.
use crate::world_data::SOURCE_TO_RENDER;
#[cfg(all(test, local_validation))]
mod aircraft_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/model_animation/aircraft_tests.rs"
    ));
}
#[cfg(local_validation)]
mod artillery;
pub mod attachments;
#[cfg(test)]
mod cache_tests;
#[cfg(local_validation)]
mod cache_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/model_animation/cache_verification.rs"
    ));
}
#[cfg(all(test, local_validation))]
mod civilian_props_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/model_animation/civilian_props_tests.rs"
    ));
}
mod clock;
mod combat_bike;
mod data;
#[cfg(test)]
mod logical_models_tests;
pub mod saved;
pub use data::condition_state;
#[cfg(local_validation)]
mod defenses;
mod detectors;
#[cfg(all(test, local_validation))]
mod draw_order_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/model_animation/draw_order_tests.rs"
    ));
}
mod drones;
mod effects;
pub mod garrison;
#[cfg(all(test, local_validation))]
mod helix_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/model_animation/helix_tests.rs"
    ));
}
#[cfg(local_validation)]
mod income;
#[cfg(local_validation)]
mod infiltrators;
#[cfg(all(test, local_validation))]
mod laser_snapshot_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/model_animation/laser_snapshot_tests.rs"
    ));
}
#[cfg(all(test, local_validation))]
pub use laser_snapshot_tests::cached_gattling as laser_snapshot_fixture;
mod lod;
mod logical_bones;
#[cfg(all(test, local_validation))]
mod mob_capture_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/model_animation/mob_capture_tests.rs"
    ));
}
mod muzzle;
#[cfg(local_validation)]
pub mod native_clock;
#[cfg(local_validation)]
mod performance {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/model_animation/performance.rs"
    ));
}
mod playback;
#[cfg(local_validation)]
mod point_defense;
mod police;
#[cfg(all(test, local_validation))]
mod render_object_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/model_animation/render_object_tests.rs"
    ));
}
mod render_objects;
#[cfg(local_validation)]
mod salvage;
pub mod state_particles;
#[cfg(local_validation)]
mod strategy;
pub mod thrust;
mod tracks;
#[cfg(local_validation)]
mod tractor;
pub use tracks::{TerrainTracks, load_tracks, update_tracks};
pub mod draw_visibility;
pub mod treads;
mod turret;
#[cfg(local_validation)]
mod verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/model_animation/verification.rs"
    ));
}
use crate::{
    light_environment::DrawPose,
    model_render,
    playtest::Match,
    playtest_view::{Geometry, UnitVisual},
};
use bevy::prelude::*;
use clock::FrameTime;
pub use clock::{Clock, update_clock};
pub use data::load;
pub use data::world_animation;
use data::{Draw, Motion};
use generals_assets::w3d::{BoneControl, MeshPose, Model, animation::Clip};
use generals_sim::skirmish::ModelFlags;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Clone)]
struct State {
    conditions: Vec<BTreeSet<String>>,
    name: String,
    model: Option<usize>,
    render_model: Option<usize>,
    hlod: bool,
    motions: Vec<Motion>,
    mode: String,
    flags: BTreeSet<String>,
    speed: [f32; 2],
    key: String,
    finish_key: String,
    transition: Option<(String, String)>,
    fields: Vec<Vec<String>>,
}

impl State {
    fn empty() -> Self {
        Self {
            conditions: Vec::new(),
            name: String::new(),
            model: None,
            render_model: None,
            hlod: false,
            motions: Vec::new(),
            mode: "ONCE".into(),
            flags: BTreeSet::new(),
            speed: [1.0; 2],
            key: String::new(),
            finish_key: String::new(),
            transition: None,
            fields: Vec::new(),
        }
    }
}

#[derive(Resource)]
pub struct Animations {
    pub(crate) tree_draws: BTreeMap<usize, (std::sync::Arc<crate::tree_buffer::data::Data>, f32)>,
    logical_bones: Vec<Vec<generals_sim::skirmish::model_bones::Draw>>,
    draws: Vec<Vec<Draw>>,
    lod: lod::Profile,
    weapon_contexts: Vec<Vec<(usize, u16)>>,
    weapon_clips: Vec<Vec<u32>>,
    animate_when_disabled: Vec<bool>,
    world_draws: BTreeMap<usize, Draw>,
    pub(crate) thrust: BTreeMap<usize, thrust::Rules>,
    police_lights: BTreeMap<(u32, usize, u64, usize), u64>,
    clips: BTreeMap<String, Clip>,
    models: Vec<Model>,
    rigid_meshes: Vec<Vec<bool>>,
    random: playback::Random,
    seed: u32,
    generation: Option<u32>,
    damage_thresholds: [f32; 2],
}

impl Animations {
    // InitRandom seeds the shared, non-authoritative client stream on restart.
    fn reset_random(&mut self, generation: u32) {
        if self.generation != Some(generation) {
            self.random = playback::Random::new(self.seed);
            self.generation = Some(generation);
        }
    }

    pub fn effect_random(&mut self, generation: u32) -> f32 {
        self.reset_random(generation);
        self.random.real(0.0, 1.0)
    }

    pub fn effect_real(&mut self, generation: u32, low: f32, high: f32) -> f32 {
        self.reset_random(generation);
        self.random.real(low, high)
    }

    pub fn effect_integer(&mut self, generation: u32, bounds: [u32; 2]) -> u32 {
        self.reset_random(generation);
        if bounds[0] >= bounds[1] {
            return bounds[1];
        }
        let length = u64::from(bounds[1] - bounds[0]) + 1;
        u32::try_from(
            self.random
                .index(usize::try_from(length).expect("native integer range")),
        )
        .expect("native integer result")
            + bounds[0]
    }

    pub fn effect_scorch(&mut self, generation: u32) -> i32 {
        self.reset_random(generation);
        i32::try_from(self.random.index(4)).expect("four native scorch choices")
    }

    #[cfg(test)]
    pub(crate) fn effect_fixture(seed: u32) -> Self {
        let mut animations = Self::new(Vec::new(), BTreeMap::new(), [0.5, 0.25]);
        animations.retain_models(Vec::new(), seed);
        animations
    }

    /// `handleWeaponFireFX` asks the current draw module's animated bone.
    /// A missing FX bone leaves the caller's original object-position fallback.
    pub fn weapon_fire_position(
        &self,
        unit: &generals_sim::skirmish::Entity,
        slot: usize,
        barrel: usize,
        players: &Players,
    ) -> Result<Option<[f32; 3]>, generals_assets::w3d::Error> {
        for (module, player) in players.0.iter().enumerate() {
            let Some(draw) = self.draws[player.draw_type(unit.type_index)].get(module) else {
                continue;
            };
            let Some(state) = draw.states.get(player.state) else {
                continue;
            };
            let Some(model) = state.model.and_then(|index| self.models.get(index)) else {
                continue;
            };
            let Some(bone) = muzzle::fire_bone(&state.fields, model, slot, barrel) else {
                continue;
            };
            let clip = player
                .animation(draw)
                .and_then(|(_, motion)| self.clips.get(&motion.name));
            let mut controls = turret::controls(
                &state.fields,
                unit.ai.turret.angle,
                unit.ai.turret.pitch,
                unit.ai.secondary_turret.as_ref(),
            );
            player.muzzle.controls(&mut controls);
            if let Some(position) =
                model.controlled_bone_position(&bone, clip, player.frame, &controls)?
            {
                return Ok(Some(std::array::from_fn(|axis| {
                    position[axis] + draw.attach_offset[axis]
                })));
            }
        }
        Ok(None)
    }

    pub fn named_bone_position(
        &self,
        unit: &generals_sim::skirmish::Entity,
        players: &Players,
        bone: &str,
    ) -> Result<Option<[f32; 3]>, generals_assets::w3d::Error> {
        for (module, player) in players.0.iter().enumerate() {
            let Some(draw) = self.draws[player.draw_type(unit.type_index)].get(module) else {
                continue;
            };
            let Some(state) = draw.states.get(player.state) else {
                continue;
            };
            let Some(model) = state.model.and_then(|index| self.models.get(index)) else {
                continue;
            };
            let clip = player
                .animation(draw)
                .and_then(|(_, motion)| self.clips.get(&motion.name));
            let mut controls = turret::controls(
                &state.fields,
                unit.ai.turret.angle,
                unit.ai.turret.pitch,
                unit.ai.secondary_turret.as_ref(),
            );
            player.muzzle.controls(&mut controls);
            if let Some(position) =
                model.controlled_bone_position(bone, clip, player.frame, &controls)?
            {
                return Ok(Some(std::array::from_fn(|axis| {
                    position[axis] + draw.attach_offset[axis]
                })));
            }
        }
        Ok(None)
    }

    pub(crate) fn debris_pose(
        &self,
        model: usize,
        clip: Option<&Clip>,
        frame: f32,
    ) -> Result<Vec<MeshPose>, generals_assets::w3d::Error> {
        self.models[model].controlled_pose(clip, frame, &[])
    }

    #[cfg(any(test, local_validation))]
    pub fn mesh_name(&self, model: usize, mesh: usize) -> Option<&str> {
        Some(&self.models.get(model)?.meshes.get(mesh)?.name)
    }

    fn new(
        draws: Vec<Vec<Draw>>,
        clips: BTreeMap<String, Clip>,
        damage_thresholds: [f32; 2],
    ) -> Self {
        Self {
            tree_draws: BTreeMap::new(),
            logical_bones: Vec::new(),
            draws,
            lod: lod::Profile::all(),
            weapon_contexts: Vec::new(),
            weapon_clips: Vec::new(),
            animate_when_disabled: Vec::new(),
            world_draws: BTreeMap::new(),
            thrust: BTreeMap::new(),
            police_lights: BTreeMap::new(),
            clips,
            models: Vec::new(),
            rigid_meshes: Vec::new(),
            random: playback::Random::new(0),
            seed: 0,
            generation: None,
            damage_thresholds,
        }
    }
    /// Logical condition poses keep their original Model/index, while compatible
    /// states draw the retained render object selected by `W3DModelDraw`.
    pub(crate) fn logical_only_models(&self) -> BTreeSet<usize> {
        let mut logical: BTreeSet<_> = self
            .draws
            .iter()
            .flatten()
            .flat_map(|draw| &draw.states)
            .filter_map(|state| state.model)
            .collect();
        for draw in self.draws.iter().flatten().chain(self.world_draws.values()) {
            for state in &draw.states {
                if let Some(model) = state.render_model {
                    logical.remove(&model);
                }
            }
        }
        // Animated world objects use state.model directly, unlike unit draws.
        for draw in self.world_draws.values() {
            for state in &draw.states {
                if let Some(model) = state.model {
                    logical.remove(&model);
                }
            }
        }
        logical
    }

    pub fn retain_models(&mut self, models: Vec<Model>, seed: u32) {
        self.rigid_meshes = models
            .iter()
            .map(|model| {
                model
                    .meshes
                    .iter()
                    .map(model_render::can_instance_rigid)
                    .collect()
            })
            .collect();
        self.models = models;
        self.random = playback::Random::new(seed);
        self.seed = seed;
    }

    pub fn shadow_model(&self, model: usize) -> &Model {
        &self.models[model]
    }

    pub fn decal_model(&self, players: &Players, type_index: usize) -> Option<(usize, [f32; 2])> {
        let player = players.0.first()?;
        let state = self
            .draws
            .get(player.draw_type(type_index))?
            .first()?
            .states
            .get(player.state)?;
        let index = state.model?;
        let bounds = &self.models.get(index)?.bounds;
        Some((
            index,
            [bounds.max[0] - bounds.min[0], bounds.max[1] - bounds.min[1]],
        ))
    }

    pub fn firing_model<'a>(
        &self,
        models: &'a [Model],
        type_index: usize,
        damage: Option<&str>,
        slot: usize,
    ) -> Option<&'a Model> {
        models.get(self.firing_state(type_index, damage, slot)?.model?)
    }

    pub fn receives_dynamic_lights(&self, type_index: usize) -> bool {
        self.draws[type_index]
            .iter()
            .all(|draw| draw.receives_dynamic_lights)
    }

    /// A draw without a model has no pristine launch bones.
    pub fn firing_model_absent(
        &self,
        type_index: usize,
        damage: Option<&str>,
        slot: usize,
    ) -> bool {
        self.draws.get(type_index).is_some_and(Vec::is_empty)
            || self
                .firing_state(type_index, damage, slot)
                .is_some_and(|state| state.model.is_none())
    }

    pub fn firing_fields(
        &self,
        type_index: usize,
        damage: Option<&str>,
        slot: usize,
    ) -> Option<&[Vec<String>]> {
        Some(&self.firing_state(type_index, damage, slot)?.fields)
    }

    pub fn logical_bone_position(
        &self,
        models: &[Model],
        type_index: usize,
        damage: Option<&str>,
        bone: &str,
    ) -> Option<[f32; 3]> {
        // Drawable::getPristineBonePositions visits draw modules in order.
        // Object::getSingleLogicalBonePosition uses index 0 (literal name),
        // so ExitStart01 must not substitute for an absent ExitStart.
        let flags = damage.into_iter().map(String::from).collect();
        let name = bone.to_ascii_lowercase();
        self.draws.get(type_index)?.iter().find_map(|draw| {
            let model = models.get(draw.states[draw.select(&flags)].model?)?;
            let index = *model.public_bone_indices(bone).get(&name)?;
            model.bone_position(&model.bone_names[index])
        })
    }

    pub fn garrison_model<'a>(
        &self,
        models: &'a [Model],
        type_index: usize,
        damage: Option<&str>,
    ) -> Option<&'a Model> {
        let draw = self.draws.get(type_index)?.first()?;
        let mut flags = BTreeSet::from(["GARRISONED".into()]);
        if let Some(damage) = damage {
            flags.insert(damage.into());
        }
        models.get(draw.states[draw.select(&flags)].model?)
    }

    fn firing_state(
        &self,
        type_index: usize,
        damage: Option<&str>,
        index: usize,
    ) -> Option<&State> {
        let (slot, conditions) = self
            .weapon_contexts
            .get(type_index)
            .and_then(|contexts| contexts.get(index))
            .copied()
            .unwrap_or_else(|| {
                if index < 3 {
                    (index, 0)
                } else {
                    ((index - 3) / 2, if index % 2 == 1 { 2 } else { 4 })
                }
            });
        let mut flags = BTreeSet::from(match slot {
            0 => ["FIRING_A".into(), "USING_WEAPON_A".into()],
            1 => ["FIRING_B".into(), "USING_WEAPON_B".into()],
            _ => ["FIRING_C".into(), "USING_WEAPON_C".into()],
        });
        for (mask, name) in [
            (1, "WEAPONSET_PLAYER_UPGRADE"),
            (2, "WEAPONSET_CRATEUPGRADE_ONE"),
            (4, "WEAPONSET_CRATEUPGRADE_TWO"),
            (8, "DOOR_1_WAITING_TO_CLOSE"),
        ] {
            if conditions & mask != 0 {
                flags.insert(name.into());
            }
        }
        for (index, name) in generals_sim::skirmish::combat_bike::RIDER_MODELS
            .into_iter()
            .enumerate()
        {
            if conditions & (1 << (6 + index)) != 0 {
                flags.insert(name.into());
            }
        }
        if let Some(damage) = damage {
            flags.insert(damage.into());
        }
        let draws = self.draws.get(type_index)?;
        draws
            .iter()
            .find_map(|draw| {
                let state = &draw.states[draw.select(&flags)];
                state
                    .fields
                    .iter()
                    .any(|line| {
                        line.first().is_some_and(|key| {
                            key == "WeaponFireFXBone" || key == "WeaponLaunchBone"
                        }) && line
                            .get(1)
                            .is_some_and(|name| name == ["PRIMARY", "SECONDARY", "TERTIARY"][slot])
                    })
                    .then_some(state)
            })
            .or_else(|| draws.first().map(|draw| &draw.states[draw.select(&flags)]))
    }

    pub fn firing_offset(
        &self,
        type_index: usize,
        damage: Option<&str>,
        index: usize,
    ) -> Option<[f32; 3]> {
        let state = self.firing_state(type_index, damage, index)?;
        self.draws
            .get(type_index)?
            .iter()
            .find(|draw| {
                draw.states
                    .iter()
                    .any(|candidate| std::ptr::eq(candidate, state))
            })
            .map(|draw| draw.attach_offset)
    }

    fn advance(
        &mut self,
        player: &mut Player,
        unit: &generals_sim::skirmish::Entity,
        module: usize,
        flags: &ModelFlags,
        time: &FrameTime,
        paused: bool,
    ) {
        let draw = &self.draws[player.draw_type(unit.type_index)][module];
        let desired = draw.select_compact(flags);
        if !paused {
            playback::manual_frame(player, draw, &self.clips, unit.animation_frame());
        }
        if !paused || player.state == usize::MAX {
            playback::select(player, draw, &self.clips, desired, &mut self.random);
        }
        if !paused && unit.animation_duration() != player.duration {
            player.duration = unit.animation_duration();
            if let Some((_, frames, completion)) = player.duration {
                playback::set_duration(player, draw, &self.clips, frames, completion);
            }
        }
        let disabled = (unit.hacked() || unit.paralyzed() || unit.subdued())
            && !self
                .animate_when_disabled
                .get(unit.type_index)
                .copied()
                .unwrap_or(false);
        if paused
            || disabled
            || player.manual_animation
            || draw.requires_power && flags.contains("DISABLED")
        {
            player.tick = time.tick;
            player.last_sync_ms = time.milliseconds;
            player.position = unit.position;
        } else {
            playback::update(player, draw, &self.clips, unit.position, time);
        }
    }

    fn pose(
        &self,
        player: &mut Player,
        unit: &generals_sim::skirmish::Entity,
        module: usize,
        tick: u64,
        barrel: Option<(usize, usize)>,
    ) -> Option<Vec<MeshPose>> {
        let draw = &self.draws[player.draw_type(unit.type_index)][module];
        let state = &draw.states[player.state];
        let Some(model_index) = state.model else {
            player.current_bones.clear();
            return None;
        };
        let model = &self.models[model_index];
        let recoil_changed = player.muzzle.update(
            player.state,
            &state.fields,
            model,
            &draw.recoil,
            tick,
            barrel,
        );
        let projectile_clips = if draw.recoil.projectile_slots == 0 {
            [(0, 0); 3]
        } else {
            std::array::from_fn(|slot| {
                let maximum = self
                    .weapon_clips
                    .get(unit.type_index)
                    .and_then(|clips| clips.get(unit.weapon_index(slot)))
                    .copied()
                    .unwrap_or(0);
                (unit.weapon_rounds_remaining(slot), maximum)
            })
        };
        let projectile_changed =
            draw.recoil.projectile_slots != 0 && player.projectile_clips != projectile_clips;
        player.projectile_clips = projectile_clips;
        let overrides = if player.drawn_disguise.is_some() {
            &[]
        } else {
            unit.sub_object_overrides()
        };
        let upgrade_changed = player.sub_object_overrides.as_slice() != overrides;
        if upgrade_changed {
            overrides.clone_into(&mut player.sub_object_overrides);
        }
        player.transform_revision = unit.drawable_transform_revision();
        let secondary = unit.ai.secondary_turret.as_ref();
        let sample = player.sample(
            state,
            [
                unit.ai.turret.angle,
                unit.ai.turret.pitch,
                secondary.map_or(0.0, |turret| turret.angle),
                secondary.map_or(0.0, |turret| turret.pitch),
            ],
        );
        let wheels_changed = player.truck_wheels.take_change();
        // Playback and recoil have already run, including shared client RNG.
        // A new child set needs its initial posed mesh even if the pose is equal.
        if player.sampled == Some(sample)
            && !recoil_changed
            && !projectile_changed
            && !upgrade_changed
            && !wheels_changed
            && player.model == state.render_model
            && player.owner.is_some()
        {
            return None;
        }
        let mut controls = turret::controls(
            &state.fields,
            unit.ai.turret.angle,
            unit.ai.turret.pitch,
            unit.ai.secondary_turret.as_ref(),
        );
        player.muzzle.controls(&mut controls);
        if let Some(rules) = &draw.truck_wheels {
            player.truck_wheels.controls(rules, model, &mut controls);
        }
        let clip = player
            .animation(draw)
            .and_then(|(_, motion)| self.clips.get(&motion.name));
        match model.controlled_render_pose_and_bones(
            clip,
            player.frame,
            &controls,
            &self.rigid_meshes[model_index],
        ) {
            Ok((mut pose, bones)) => {
                player.current_bones = bones;
                for bone in &mut player.current_bones {
                    for (axis, offset) in bone.translation.iter_mut().zip(draw.attach_offset) {
                        *axis += offset;
                    }
                }
                Self::pose_visibility(player, draw, model, overrides, projectile_clips, &mut pose);
                player.sampled = Some(sample);
                Some(pose)
            }
            Err(error) => {
                error!("Original model animation: {error}");
                None
            }
        }
    }
    fn draw_frame(
        &self,
        player: &Player,
        game: &generals_sim::skirmish::Skirmish,
        actor: usize,
        module: usize,
        mut meshes: Option<Vec<MeshPose>>,
    ) -> Frame {
        let unit = &game.entities[actor];
        let draw = &self.draws[player.draw_type(unit.type_index)][module];
        let state = &draw.states[player.state];
        let supply = game.supply_index(actor).and_then(|source| {
            let data = draw.supply.get(&state.render_model?)?;
            let boxes = game.supplies[source].boxes;
            if let Some(pose) = &mut meshes {
                for (mesh, mesh_pose) in pose.iter_mut().enumerate() {
                    mesh_pose.visible &= data.visible(mesh, boxes);
                }
            }
            Some((source, boxes, Arc::clone(data)))
        });
        Frame {
            supply,
            meshes,
            height_offset: construction_height(
                state,
                &game.catalog[unit.type_index],
                unit.build_progress,
            ),
        }
    }

    fn pose_visibility(
        player: &Player,
        draw: &Draw,
        model: &Model,
        overrides: &[generals_sim::skirmish::SubObjectOverride],
        projectile_clips: [(u32, u32); 3],
        pose: &mut [MeshPose],
    ) {
        let state = &draw.states[player.state];
        render_objects::hide_subobjects(model, pose);
        render_objects::apply_subobject_overrides(model, pose, overrides);
        player.muzzle.apply(pose);
        for (name, visible) in muzzle::projectile_visibility(
            &state.fields,
            projectile_clips,
            draw.recoil.projectile_slots,
        ) {
            for (mesh, posed) in model.meshes.iter().zip(pose.iter_mut()) {
                if mesh
                    .name
                    .rsplit('.')
                    .next()
                    .is_some_and(|short| short.eq_ignore_ascii_case(&name))
                {
                    posed.visible = visible;
                }
            }
        }
        if draw.attach_bone.is_some() {
            for mesh in pose {
                if let Some(matrix) = &mut mesh.rigid_transform {
                    mesh.model_offset = draw.attach_offset;
                    for (axis, offset) in matrix[3].iter_mut().zip(draw.attach_offset) {
                        *axis += offset;
                    }
                }
                for position in &mut mesh.positions {
                    for (axis, offset) in position.iter_mut().zip(draw.attach_offset) {
                        *axis += offset;
                    }
                }
            }
        }
    }
}

// One previous pure geometry input, never a cache indexed by every float frame.
type PoseSample = (usize, Option<usize>, (usize, usize), u32, [u32; 4]);

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Player {
    drawn_disguise: Option<(usize, u32)>,
    owner: Option<usize>,
    state: usize,
    pending: Option<usize>,
    model: Option<usize>,
    choice: usize,
    // A missing HAnim changes the condition selection without changing playback.
    retained_animation: Option<(usize, usize)>,
    frame: f32,
    direction: f32,
    speed: f32,
    tick: u64,
    last_sync_ms: u32,
    restart_clock: bool,
    duration: Option<(u64, u32, bool)>,
    manual_frame: Option<(u64, i32)>,
    manual_animation: bool,
    pending_duration: Option<f32>,
    position: [f32; 2],
    muzzle: muzzle::Player,
    truck_wheels: combat_bike::Wheels,
    police_frame: Option<f32>,
    treads: treads::State,
    projectile_clips: [(u32, u32); 3],
    sub_object_overrides: Vec<generals_sim::skirmish::SubObjectOverride>,
    #[serde(skip)]
    sampled: Option<PoseSample>,
    #[serde(skip)]
    current_bones: Vec<BoneControl>,
    transform_revision: u64,
}

#[derive(Component)]
pub struct Players(pub Vec<Player>);

impl Players {
    pub fn shadow_models(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.0
            .iter()
            .enumerate()
            .filter_map(|(module, player)| Some((module, player.model?)))
    }

    pub(crate) fn draw_type(&self, original: usize) -> usize {
        self.0
            .first()
            .map_or(original, |player| player.draw_type(original))
    }

    pub(crate) fn current_bone(&self, name: &str) -> Option<(&BoneControl, u64)> {
        self.0.iter().find_map(|player| {
            player
                .current_bones
                .iter()
                .find(|bone| bone.name.eq_ignore_ascii_case(name))
                .map(|bone| (bone, player.transform_revision))
        })
    }
}

pub struct WorldDraw {
    pub template: String,
    pub module: String,
    pub conditions: BTreeSet<String>,
}

#[derive(Component)]
pub struct WorldPlayer {
    pub original_model: usize,
    pub source: Option<usize>,
    player: Player,
    generation: Option<u32>,
}

impl WorldPlayer {
    pub const fn shadow_model(&self) -> Option<usize> {
        self.player.model
    }

    pub const fn new(original_model: usize, source: Option<usize>) -> Self {
        Self {
            original_model,
            source,
            player: Player::new([0.0; 2], 0),
            generation: None,
        }
    }
}

impl Player {
    fn draw_type(&self, original: usize) -> usize {
        self.drawn_disguise
            .map_or(original, |(template, _)| template)
    }

    fn animation<'a>(&self, draw: &'a Draw) -> Option<(&'a State, &'a Motion)> {
        let (state, choice) = self.retained_animation.unwrap_or((self.state, self.choice));
        let state = draw.states.get(state)?;
        Some((state, state.model.and_then(|_| state.motions.get(choice))?))
    }

    fn sample(&self, state: &State, turret: [f32; 4]) -> PoseSample {
        (
            self.state,
            state.model,
            self.retained_animation.unwrap_or((self.state, self.choice)),
            self.frame.to_bits(),
            turret.map(f32::to_bits),
        )
    }

    pub const fn new(position: [f32; 2], tick: u64) -> Self {
        Self {
            drawn_disguise: None,
            owner: None,
            state: usize::MAX,
            pending: None,
            model: None,
            choice: 0,
            retained_animation: None,
            frame: 0.0,
            direction: 1.0,
            speed: 1.0,
            tick,
            last_sync_ms: 0,
            restart_clock: false,
            duration: None,
            manual_frame: None,
            manual_animation: false,
            pending_duration: None,
            position,
            muzzle: muzzle::Player::new(),
            truck_wheels: combat_bike::Wheels::new(),
            police_frame: None,
            treads: treads::State::new(),
            projectile_clips: [(0, 0); 3],
            sub_object_overrides: Vec::new(),
            sampled: None,
            current_bones: Vec::new(),
            transform_revision: 0,
        }
    }
}

#[derive(Component)]
pub struct AnimatedPart {
    pub module: usize,
    pub model: usize,
    pub binding: Arc<model_render::PartBinding>,
}

pub struct Frame {
    pub supply: Option<(usize, u32, Arc<crate::supply_presentation::SupplyDraw>)>,
    pub meshes: Option<Vec<MeshPose>>,
    /// Source world units, converted only when writing the render Transform.
    pub height_offset: f32,
}

#[cfg(any(test, local_validation))]
pub struct DrawInspection {
    #[cfg(local_validation)]
    pub module: usize,
    pub model: usize,
    pub clip: String,
    #[cfg(local_validation)]
    pub mode: String,
    pub frame: f32,
    pub complete: bool,
    /// Bounds of visible posed geometry in the renderer's local coordinates.
    pub bounds: Option<[[f32; 3]; 2]>,
}

impl Animations {
    #[cfg(any(test, local_validation))]
    pub fn inspect(
        &self,
        players: &Players,
        type_index: usize,
    ) -> Result<Vec<DrawInspection>, generals_assets::w3d::Error> {
        let mut result = Vec::new();
        for (module, player) in players.0.iter().enumerate() {
            let Some(draw) = self.draws[player.draw_type(type_index)].get(module) else {
                continue;
            };
            let Some(state) = draw.states.get(player.state) else {
                continue;
            };
            let Some(model) = state.model else {
                continue;
            };
            let Some(animation) = player.animation(draw) else {
                continue;
            };
            let motion = animation.1;
            let Some(clip) = self.clips.get(&motion.name) else {
                continue;
            };
            let pose = self.models[model].pose(clip, player.frame)?;
            let mut bounds: Option<[[f32; 3]; 2]> = None;
            for point in pose
                .iter()
                .filter(|mesh| mesh.visible)
                .flat_map(|mesh| &mesh.positions)
            {
                let point = [
                    point[0] * SOURCE_TO_RENDER,
                    point[2] * SOURCE_TO_RENDER,
                    -point[1] * SOURCE_TO_RENDER,
                ];
                let bounds = bounds.get_or_insert([point; 2]);
                for axis in 0..3 {
                    bounds[0][axis] = bounds[0][axis].min(point[axis]);
                    bounds[1][axis] = bounds[1][axis].max(point[axis]);
                }
            }
            result.push(DrawInspection {
                #[cfg(local_validation)]
                module,
                model: state.render_model.unwrap_or(model),
                clip: motion.name.clone(),
                #[cfg(local_validation)]
                mode: animation.0.mode.clone(),
                frame: player.frame,
                complete: playback::complete(player, draw, &self.clips),
                bounds,
            });
        }
        Ok(result)
    }
}

type AnimatedVisual = (
    Entity,
    &'static UnitVisual,
    &'static mut Players,
    Option<&'static Children>,
    Option<&'static mut crate::light_environment::DrawPose>,
    &'static mut Transform,
);

type AnimatedMesh = (
    &'static AnimatedPart,
    &'static Mesh3d,
    &'static ChildOf,
    &'static mut Visibility,
    &'static mut Transform,
    Option<&'static mut crate::sorted_view::submission::ModelSubmission>,
    Option<&'static mut crate::light_environment::Bounds>,
    Option<&'static mut model_render::RigidMesh>,
);

fn update_truck_chassis(
    animations: &mut Animations,
    players: &mut Players,
    battle: &Match,
    id: usize,
    clock: &Clock,
    transform: &mut Transform,
    pose: Option<&mut DrawPose>,
) {
    let game = &battle.simulation;
    let unit = &game.entities[id];
    if unit.disabled_held() {
        return;
    }
    let Some(motion) = game.wheel_draw_motion(id) else {
        return;
    };
    let draw_type = players.draw_type(unit.type_index);
    let Some((module, rules)) =
        animations.draws[draw_type]
            .iter()
            .enumerate()
            .find_map(|(module, draw)| {
                (!players.0[module].omitted()).then_some(())?;
                draw.truck_wheels.as_ref().map(|rules| (module, rules))
            })
    else {
        return;
    };
    let suspension = animations.draws[unit.type_index]
        .iter()
        .find_map(|draw| draw.truck_wheels.as_ref())
        .expect("original truck suspension");
    let wheels = &mut players.0[module].truck_wheels;
    if clock.frame_milliseconds() != 0 && !battle.paused {
        wheels.update_chassis(rules, suspension, &motion, clock, &mut animations.random);
    }
    if let Some(pose) = pose {
        wheels.apply_chassis(clock.logic_frame_phase(), transform, pose);
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct AnimationResources<'w> {
    animations: ResMut<'w, Animations>,
    clock: Res<'w, Clock>,
    geometry: Res<'w, Geometry>,
    detail: Option<Res<'w, crate::graphics_settings::GameLod>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    timings: Option<Res<'w, crate::render_performance::Timings>>,
}

type DrawCamera = (&'static Transform, &'static Projection, &'static Camera);
type DrawCameraFilter = (
    With<crate::playtest_view::WorldCamera>,
    Without<AnimatedPart>,
    Without<UnitVisual>,
);

#[derive(bevy::ecs::system::SystemParam)]
pub struct DrawableResources<'w, 's> {
    particles: Option<ResMut<'w, crate::particles::Particles>>,
    terrain: Option<Res<'w, crate::terrain::Terrain>>,
    visibility: Option<Res<'w, draw_visibility::DrawVisibility>>,
    camera: Query<'w, 's, DrawCamera, DrawCameraFilter>,
}

/// Native draw-module construction installs its empty-condition model before
/// `GameClient` asks for any player's first fog snapshot.
pub fn initialize(
    mut commands: Commands,
    battle: Res<Match>,
    mut animations: ResMut<Animations>,
    geometry: (
        Res<Geometry>,
        Option<Res<crate::graphics_settings::GameLod>>,
    ),
    mut meshes: ResMut<Assets<Mesh>>,
    mut visuals: Query<AnimatedVisual, Without<AnimatedPart>>,
    parts: Query<&AnimatedPart>,
) {
    let battle = battle.into_inner();
    let (geometry, detail) = geometry;
    let geometry = geometry.into_inner();
    if !battle.started {
        return;
    }
    let animations = animations.as_mut();
    animations.lod = lod::Profile::from_detail(detail.as_deref());
    animations.reset_random(battle.generation);
    let mut order: Vec<_> = visuals
        .iter()
        .filter(|(_, visual, players, _, _, _)| {
            visual.generation == battle.generation
                && (players.0.is_empty()
                    || players.0.iter().any(|player| player.state == usize::MAX))
        })
        .map(|(entity, visual, _, _, _, _)| {
            (
                battle.simulation.entities[visual.index].drawable_birth(),
                entity,
            )
        })
        .collect();
    // Constructors run in creation order, independently of the later prepended
    // drawable update list. Each viewer shares this one client RNG stream.
    order.sort_unstable_by_key(|&(birth, _)| birth);
    for (_, entity) in order {
        let (_, visual, mut players, children, _, _) =
            visuals.get_mut(entity).expect("new drawable");
        let game = &battle.simulation;
        let actor = &game.entities[visual.index];
        let draw_type = animations.bind_unit_draws(
            &mut commands,
            children,
            &parts,
            &mut players,
            actor,
            game.tick,
        );
        let (owner, color) = draw_owner(battle, visual.index, geometry);
        for (module, player) in players.0.iter_mut().enumerate() {
            if player.state != usize::MAX {
                continue;
            }
            let draw = &animations.draws[draw_type][module];
            let initial = draw.select(&BTreeSet::new());
            playback::select(
                player,
                draw,
                &animations.clips,
                initial,
                &mut animations.random,
            );
            if draw.police {
                player.police_frame = Some(animations.random.real(0.0, 10.0));
            }
            let state = &animations.draws[draw_type][module].states[player.state];
            let model = state.render_model;
            player.model = model;
            player.owner = Some(owner);
            if let Some(model) = model {
                let pose = animations.pose(player, actor, module, game.tick, None);
                let frame = animations.draw_frame(player, game, visual.index, module, pose);
                geometry.spawn_module_parts(
                    &mut commands,
                    entity,
                    (module, model),
                    color,
                    &mut meshes,
                    &frame,
                );
            }
        }
    }
}

pub fn update(
    mut commands: Commands,
    battle: Res<Match>,
    mut resources: AnimationResources,
    mut visuals: Query<AnimatedVisual, Without<AnimatedPart>>,
    draw_parts: Query<&AnimatedPart>,
    mut parts: Query<AnimatedMesh>,
    mut draw: DrawableResources,
) {
    let timings = resources.timings.take();
    let _span = timings.as_deref().map(|timings| timings.span("animation"));
    let battle = battle.into_inner();
    if !battle.started {
        return;
    }
    resources.animations.lod = lod::Profile::from_detail(resources.detail.as_deref());
    let mut poses = BTreeMap::new();
    let mut posed_parts = Vec::new();
    let mut frame = begin_draw_frame(
        &mut resources,
        battle,
        draw.particles.as_deref_mut(),
        draw.visibility.as_deref(),
        &draw.camera,
        draw.terrain.as_deref(),
    );
    for (id, entity) in draw_order(battle, &visuals, frame.as_ref()) {
        let Some(entity) = entity else {
            if let (Some(frame), Some(particles)) = (&frame, draw.particles.as_deref_mut()) {
                frame.fire(particles, &mut resources.animations, id);
            }
            continue;
        };
        let (entity, visual, mut players, children, mut draw_pose, mut transform) =
            visuals.get_mut(entity).expect("ordered drawable");
        let unit = &battle.simulation.entities[visual.index];
        if !crate::playtest_view::drawable_present(&battle.simulation, visual.index) {
            continue;
        }
        let can_draw = tracked_building_visible(battle, id)
            || (!draw_visibility::hidden(draw.visibility.as_deref(), battle, id)
                && frame.as_ref().is_none_or(|frame| frame.in_view(id)));
        let draw_type = resources.animations.bind_unit_draws(
            &mut commands,
            children,
            &draw_parts,
            &mut players,
            unit,
            battle.simulation.tick,
        );
        if can_draw {
            update_truck_chassis(
                &mut resources.animations,
                &mut players,
                battle,
                id,
                &resources.clock,
                &mut transform,
                draw_pose.as_deref_mut(),
            );
        }
        let mut target = ModuleTarget::new(
            (entity, id, draw_type),
            battle,
            &resources.geometry,
            resources.animations.damage_thresholds,
            children,
        );
        let mut root_has_pose = false;
        for module in 0..players.0.len() {
            if players.0[module].omitted() {
                continue;
            }
            if can_draw {
                target.module = module;
                if let Some((model, frame)) = animate_visible_module(
                    &mut commands,
                    battle,
                    &mut resources,
                    &draw_parts,
                    &mut players.0[module],
                    &target,
                    draw.particles.as_deref_mut(),
                ) {
                    poses.insert((entity, module, model), frame);
                    root_has_pose = true;
                }
            }
            if let (Some(frame), Some(particles)) = (&mut frame, draw.particles.as_deref_mut()) {
                let module_draw = crate::particles::ModuleDraw {
                    key: (id, module),
                    players: &players,
                    pose: draw_pose.as_deref(),
                };
                frame.module(particles, &mut resources.animations, &module_draw);
            }
        }
        if root_has_pose {
            posed_parts.extend(children.into_iter().flatten().copied());
        }
        if let (Some(frame), Some(particles)) = (&frame, draw.particles.as_deref_mut()) {
            frame.fire(particles, &mut resources.animations, id);
        }
    }
    if let (Some(frame), Some(particles)) = (frame, draw.particles.as_deref_mut()) {
        frame.finish(particles);
    }
    apply_poses(&mut resources.meshes, &mut parts, &poses, &posed_parts);
}

struct ModuleTarget<'a> {
    entity: Entity,
    id: usize,
    module: usize,
    draw_type: usize,
    owner: usize,
    color: Option<usize>,
    flags: ModelFlags,
    children: Option<&'a Children>,
}

impl<'a> ModuleTarget<'a> {
    fn new(
        (entity, id, draw_type): (Entity, usize, usize),
        battle: &Match,
        geometry: &Geometry,
        damage_thresholds: [f32; 2],
        children: Option<&'a Children>,
    ) -> Self {
        let (owner, color) = draw_owner(battle, id, geometry);
        Self {
            entity,
            id,
            draw_type,
            module: 0,
            owner,
            color,
            children,
            flags: object_conditions(battle, &battle.simulation.entities[id], damage_thresholds),
        }
    }
}

fn animate_visible_module(
    commands: &mut Commands,
    battle: &Match,
    resources: &mut AnimationResources,
    parts: &Query<&AnimatedPart>,
    player: &mut Player,
    target: &ModuleTarget<'_>,
    particles: Option<&mut crate::particles::Particles>,
) -> Option<(usize, Frame)> {
    advance_police(
        &mut resources.animations,
        player,
        battle,
        (target.id, target.module, target.draw_type),
        resources.clock.logic_step(),
        particles,
    );
    let frame = resources.animations.animate_module(
        player,
        battle,
        (target.id, target.module),
        target.owner,
        &target.flags,
        &resources.clock.time(battle.simulation.tick),
    );
    let state = &resources.animations.draws[target.draw_type][target.module].states[player.state];
    if replace_draw_model(
        player,
        (target.module, state),
        target.owner,
        commands,
        target.children,
        parts,
    ) {
        if let Some(model) = state.render_model {
            resources.geometry.spawn_module_parts(
                commands,
                target.entity,
                (target.module, model),
                target.color,
                &mut resources.meshes,
                &frame,
            );
        }
        // Deferred old children keep their old model key, so they cannot
        // receive another draw module's new pose in this frame.
        None
    } else {
        state.render_model.map(|model| (model, frame))
    }
}

fn advance_police(
    animations: &mut Animations,
    player: &mut Player,
    battle: &Match,
    (id, module, draw_type): (usize, usize, usize),
    step: f32,
    particles: Option<&mut crate::particles::Particles>,
) {
    let color = police::advance(
        player,
        &animations.draws[draw_type][module],
        &animations.clips,
        step,
    );
    if let (Some(color), Some(particles)) = (color, particles) {
        police::update_light(
            &mut animations.police_lights,
            battle,
            id,
            module,
            color,
            particles,
        );
    }
}

fn draw_owner(battle: &Match, id: usize, geometry: &Geometry) -> (usize, Option<usize>) {
    let owner = battle
        .simulation
        .apparent_disguise_owner(id, battle.viewed_player());
    (owner, geometry.player_color(&battle.simulation, owner))
}

fn tracked_building_visible(battle: &Match, id: usize) -> bool {
    let game = &battle.simulation;
    game.player_observer_enabled()
        && game.catalog[game.entities[id].type_index].sight.immobile
        && (0..game.slots.len()).any(|owner| {
            matches!(
                game.visibility_status(owner, id),
                generals_sim::skirmish::visibility::Status::Clear
                    | generals_sim::skirmish::visibility::Status::Partial
            )
        })
}

fn replace_draw_model(
    player: &mut Player,
    (module, state): (usize, &State),
    owner: usize,
    commands: &mut Commands,
    children: Option<&Children>,
    parts: &Query<&AnimatedPart>,
) -> bool {
    if player.model == state.render_model && player.owner == Some(owner) {
        return false;
    }
    if let Some(model) = player.model {
        despawn_draw_parts(commands, children, parts, Some((module, model)));
    }
    player.model = state.render_model;
    player.owner = Some(owner);
    true
}

fn begin_draw_frame<'a>(
    resources: &mut AnimationResources,
    battle: &'a Match,
    particles: Option<&mut crate::particles::Particles>,
    visibility: Option<&'a draw_visibility::DrawVisibility>,
    camera: &Query<DrawCamera, DrawCameraFilter>,
    terrain: Option<&crate::terrain::Terrain>,
) -> Option<crate::particles::DrawFrame<'a>> {
    // SkirmishGameOptionsMenu::startGame and QuitMenu restart reseed both
    // logic and client streams through InitRandom(the selected game seed).
    resources.animations.reset_random(battle.generation);
    let particles = particles?;
    police::retire_lights(&mut resources.animations.police_lights, battle, particles);
    let committed = !battle.paused && resources.clock.frame_milliseconds() != 0;
    let (transform, projection, camera) = camera.single().ok()?;
    let region =
        crate::particles::drawable_region(transform, projection, camera, terrain?.draw_region());
    Some(crate::particles::DrawFrame::new(
        particles, battle, visibility, region, committed,
    ))
}

fn draw_order(
    battle: &Match,
    visuals: &Query<AnimatedVisual, Without<AnimatedPart>>,
    frame: Option<&crate::particles::DrawFrame<'_>>,
) -> Vec<(usize, Option<Entity>)> {
    let mut objects: BTreeMap<_, _> = visuals
        .iter()
        .filter(|(_, visual, _, _, _, _)| visual.generation == battle.generation)
        .map(|(entity, visual, _, _, _, _)| (visual.index, Some(entity)))
        .collect();
    if let Some(frame) = frame {
        for id in frame.extra_objects() {
            objects.entry(id).or_insert(None);
        }
    }
    let mut order: Vec<_> = objects.into_iter().collect();
    order.sort_unstable_by_key(|&(id, _)| {
        std::cmp::Reverse(battle.simulation.entities[id].drawable_birth())
    });
    order
}

fn despawn_draw_parts(
    commands: &mut Commands,
    children: Option<&Children>,
    parts: &Query<&AnimatedPart>,
    target: Option<(usize, usize)>,
) {
    for &child in children.into_iter().flatten() {
        if parts
            .get(child)
            .is_ok_and(|part| target.is_none_or(|target| (part.module, part.model) == target))
        {
            commands.entity(child).despawn();
        }
    }
}

impl Animations {
    fn animate_module(
        &mut self,
        player: &mut Player,
        battle: &Match,
        key: (usize, usize),
        draw_owner: usize,
        flags: &ModelFlags,
        time: &clock::FrameTime,
    ) -> Frame {
        if player.owner != Some(draw_owner) {
            player.sampled = None;
        }
        let (id, module) = key;
        let unit = &battle.simulation.entities[id];
        self.advance(player, unit, module, flags, time, battle.paused);
        let barrel = battle
            .simulation
            .presentation
            .shots
            .iter()
            .find(|shot| shot.source == id)
            .map(|shot| (shot.weapon_slot, shot.barrel));
        let pose = self.pose(player, unit, module, battle.simulation.tick, barrel);
        self.draw_frame(player, &battle.simulation, id, module, pose)
    }

    fn bind_unit_draws(
        &self,
        commands: &mut Commands,
        children: Option<&Children>,
        parts: &Query<&AnimatedPart>,
        players: &mut Players,
        unit: &generals_sim::skirmish::Entity,
        tick: u64,
    ) -> usize {
        let appearance = unit.disguised_appearance();
        let draw_type = appearance.map_or(unit.type_index, |appearance| appearance.type_index);
        let disguise = appearance.map(|_| (draw_type, unit.disguise_drawable_revision()));
        if players
            .0
            .first()
            .is_some_and(|player| player.drawn_disguise != disguise)
        {
            despawn_draw_parts(commands, children, parts, None);
            players.0.clear();
        }
        if players.0.is_empty() {
            players.0 = (0..self.draws[draw_type].len())
                .map(|module| {
                    let mut player =
                        self.lod
                            .construct(&self.draws[draw_type][module], unit.position, tick);
                    player.drawn_disguise = disguise;
                    player
                })
                .collect();
        }
        draw_type
    }
}

fn object_conditions(
    battle: &Match,
    unit: &generals_sim::skirmish::Entity,
    thresholds: [f32; 2],
) -> ModelFlags {
    let mut flags = battle.simulation.model_flag_mask(unit, thresholds);
    if unit.disguised_appearance().is_some() {
        flags.insert("DISGUISED");
    }
    flags
}

fn construction_height(
    state: &State,
    unit: &generals_sim::skirmish::UnitType,
    progress: f32,
) -> f32 {
    if state
        .flags
        .contains("ADJUST_HEIGHT_BY_CONSTRUCTION_PERCENT")
    {
        let height = unit.geometry_bounds.max_height;
        let constructed = height * progress;
        -height + constructed
    } else {
        0.0
    }
}

fn apply_poses(
    meshes: &mut Assets<Mesh>,
    parts: &mut Query<AnimatedMesh>,
    poses: &BTreeMap<(Entity, usize, usize), Frame>,
    posed_parts: &[Entity],
) {
    // Drawable children retain authored part order. Other actors and map props
    // cannot consume these root/model poses and need no mesh-query scan.
    for &entity in posed_parts {
        let Ok((part, mesh, parent, mut visibility, mut transform, submission, bounds, rigid)) =
            parts.get_mut(entity)
        else {
            continue;
        };
        let Some(frame) = poses.get(&(parent.parent(), part.module, part.model)) else {
            continue;
        };
        let view_height = frame.height_offset * SOURCE_TO_RENDER;
        if transform.translation.y.to_bits() != view_height.to_bits() {
            transform.translation.y = view_height;
        }
        if let Some(mut bounds) = bounds {
            bounds.native_height = frame.height_offset;
        }
        let Some(pose) = &frame.meshes else {
            continue;
        };
        if let Some(mut submission) = submission
            && let Some(mesh_pose) = pose.get(part.binding.mesh)
        {
            let bound = crate::sorted_view::submission::bound_transform(mesh_pose.bound_transform);
            if submission.bound_transform.to_cols_array().map(f32::to_bits)
                != bound.to_cols_array().map(f32::to_bits)
            {
                submission.bound_transform = bound;
            }
        }
        if let Some(matrix) = pose
            .get(part.binding.mesh)
            .and_then(|pose| pose.rigid_transform)
        {
            let Some(mut rigid) = rigid else {
                error!("Original rigid animation lacks shared local geometry");
                continue;
            };
            let current =
                model_render::RigidMesh::new(matrix, pose[part.binding.mesh].model_offset);
            if rigid.local != current.local {
                rigid.local = current.local;
            }
            if rigid.model_offset != current.model_offset {
                rigid.model_offset = current.model_offset;
            }
            visibility.set_if_neq(if pose[part.binding.mesh].visible {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
            continue;
        }
        let Some(current) = meshes.get(&mesh.0) else {
            continue;
        };
        let result =
            model_render::deformation_matches(current, &part.binding, pose).and_then(|unchanged| {
                // MeshClass::Render rejects hidden subobjects before skin upload.
                // Keep sampling the original pose, but leave its last uploaded
                // vertices until a visible pose compares against this Mesh.
                // Validation above still reports malformed hidden bindings.
                if unchanged || !pose[part.binding.mesh].visible {
                    Ok(pose[part.binding.mesh].visible)
                } else {
                    let mut mesh = meshes.get_mut(&mesh.0).expect("existing animated mesh");
                    model_render::deform(&mut mesh, &part.binding, pose)
                }
            });
        match result {
            Ok(visible) => {
                visibility.set_if_neq(if visible {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
            Err(error) => error!("Original animated mesh: {error}"),
        }
    }
}

type WorldVisual = (
    Entity,
    &'static mut WorldPlayer,
    Option<&'static Children>,
    &'static mut Visibility,
);

pub fn initialize_world(
    commands: Commands,
    battle: Res<Match>,
    resources: AnimationResources,
    visuals: Query<WorldVisual, Without<AnimatedPart>>,
    parts: Query<AnimatedMesh>,
) {
    update_world_players(commands, battle, resources, visuals, parts, true);
}

pub fn update_world(
    commands: Commands,
    battle: Res<Match>,
    resources: AnimationResources,
    visuals: Query<WorldVisual, Without<AnimatedPart>>,
    parts: Query<AnimatedMesh>,
) {
    update_world_players(commands, battle, resources, visuals, parts, false);
}

fn update_world_players(
    mut commands: Commands,
    battle: Res<Match>,
    resources: AnimationResources,
    mut visuals: Query<WorldVisual, Without<AnimatedPart>>,
    mut parts: Query<AnimatedMesh>,
    initializing: bool,
) {
    let AnimationResources {
        mut animations,
        clock,
        geometry,
        mut meshes,
        timings,
        detail,
    } = resources;
    let _span = timings
        .as_deref()
        .map(|timings| timings.span("world_animation"));
    let profile = lod::Profile::from_detail(detail.as_deref());
    let battle = battle.into_inner();
    let geometry = geometry.into_inner();
    if !battle.started {
        return;
    }
    let Animations {
        world_draws,
        clips,
        models,
        rigid_meshes,
        random,
        ..
    } = &mut *animations;
    let mut poses = BTreeMap::new();
    let mut posed_parts = Vec::new();
    for (entity, mut visual, children, mut visibility) in &mut visuals {
        let draw = &world_draws[&visual.original_model];
        if profile.bind_world(&mut visual, draw, battle.generation, battle.simulation.tick)
            && let Some(children) = children
        {
            for child in children {
                commands.entity(*child).despawn();
            }
        }
        if visual.player.omitted() {
            continue;
        }
        if initializing && visual.player.state != usize::MAX {
            continue;
        }
        let visible = visual.source.is_none_or(|index| {
            let supply = &battle.simulation.supplies[index];
            battle.simulation.entities[supply.object].exists()
        });
        if visual.source.is_some() {
            visibility.set_if_neq(if visible {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
        // W3DGhostObject owns noncatalog root visibility. Its frozen clone
        // remains visible while this original drawable is obscured.
        if *visibility == Visibility::Hidden && visual.player.state != usize::MAX {
            continue;
        }
        if !battle.paused || visual.player.state == usize::MAX {
            playback::select(&mut visual.player, draw, clips, 0, random);
        }
        let state = &draw.states[visual.player.state];
        if initializing || battle.paused {
            visual.player.last_sync_ms = clock.time(battle.simulation.tick).milliseconds;
        } else {
            playback::update(
                &mut visual.player,
                draw,
                clips,
                [0.0; 2],
                &clock.time(battle.simulation.tick),
            );
        }
        let pose = world_pose(&mut visual.player, draw, models, clips, rigid_meshes);
        let frame = Frame {
            supply: None,
            meshes: pose,
            height_offset: 0.0,
        };
        if visual.player.model != state.model {
            if let Some(children) = children {
                for child in children {
                    commands.entity(*child).despawn();
                }
            }
            visual.player.model = state.model;
            if let Some(model) = state.model {
                geometry.spawn_unit_parts(&mut commands, entity, model, None, &mut meshes, &frame);
            }
        } else if let Some(model) = state.model {
            poses.insert((entity, 0, model), frame);
            posed_parts.extend(children.into_iter().flatten().copied());
        }
    }
    apply_poses(&mut meshes, &mut parts, &poses, &posed_parts);
}

fn world_pose(
    player: &mut Player,
    draw: &Draw,
    models: &[Model],
    clips: &BTreeMap<String, Clip>,
    rigid_meshes: &[Vec<bool>],
) -> Option<Vec<MeshPose>> {
    let state = &draw.states[player.state];
    let sample = player.sample(state, [0.0; 4]);
    if player.sampled == Some(sample) && player.model == state.model {
        return None;
    }
    let model = state.model?;
    let clip = player
        .animation(draw)
        .and_then(|(_, motion)| clips.get(&motion.name));
    match models[model].controlled_render_pose_and_bones(
        clip,
        player.frame,
        &[],
        &rigid_meshes[model],
    ) {
        Ok((pose, _)) => {
            player.sampled = Some(sample);
            Some(pose)
        }
        Err(error) => {
            error!("Original world animation: {error}");
            None
        }
    }
}
