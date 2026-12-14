//! `ParticleSystemManager::xfer` stores live saveable systems in list order.
//! Model/track/wheel draw modules recreate their own unsaveable systems.
use super::{Emitter, Particles, fire, gps_scrambler, object_effects};
use crate::{
    effects::scorch::{Mark, Scorches},
    playtest::Match,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet, VecDeque};
mod validation;

#[derive(Serialize, Deserialize)]
pub struct Saved {
    emitters: Vec<Emitter>,
    next_id: u64,
    next_particle: u64,
    frame: Option<u64>,
    processed: Option<u64>,
    advanced: Option<u64>,
    phase: f32,
    velocity_scratch: [f32; 3],
    bone_systems: BTreeMap<(usize, usize), Vec<u64>>,
    bodies: BTreeMap<usize, Vec<u64>>,
    object_emitters: object_effects::Attachments,
    fires: fire::Saved,
    gps: gps_scrambler::Emitters,
    scorches: VecDeque<Mark>,
}

impl Saved {
    pub(crate) fn capture(particles: &Particles) -> Self {
        Self {
            emitters: particles
                .emitters
                .iter()
                .filter(|e| e.saveable && !e.lifecycle.destroyed)
                .cloned()
                .collect(),
            next_id: particles.next_id,
            next_particle: particles.next_particle,
            frame: particles.frame,
            processed: particles.processed,
            advanced: particles.advanced,
            phase: particles.phase,
            velocity_scratch: particles.velocity_scratch,
            bone_systems: particles.bone_systems.clone(),
            bodies: particles.bodies.systems.clone(),
            object_emitters: particles.object_emitters.clone(),
            fires: particles.fires.capture(),
            gps: particles.gps_scramblers.clone(),
            scorches: particles.scorches.saved(),
        }
    }

    pub(crate) fn validate(&self, particles: &Particles, battle: &Match) -> Result<(), String> {
        let objects = battle.simulation.entities.len();
        let mut ids = HashSet::with_capacity(self.emitters.len());
        if self.next_id == u64::MAX
            || self.next_particle == u64::MAX
            || !self.phase.is_finite()
            || !(0.0..=1.0).contains(&self.phase)
            || !self.velocity_scratch.iter().all(|value| value.is_finite())
            || !Scorches::validate_saved(&self.scorches)
            || self.bodies.keys().any(|&id| id >= objects)
            || self
                .bone_systems
                .keys()
                .chain(self.gps.keys())
                .any(|&(id, _)| id >= objects)
        {
            return Err("Invalid saved particle manager state".into());
        }
        for system in &self.emitters {
            if system.template >= particles.templates.len()
                || !ids.insert(system.id)
                || system.id >= self.next_id
                || !system.saveable
                || system.lifecycle.destroyed
                || !validation::emitter(system, objects)
                || system
                    .object_attachment
                    .as_ref()
                    .is_some_and(|(id, _)| *id >= objects)
                || system.particles.iter().any(|p| {
                    p.alpha_target > 8
                        || p.color_target > 8
                        || p.order >= self.next_particle
                        || !validation::particle(p)
                })
            {
                return Err("Invalid saved particle system or particle".into());
            }
        }
        Ok(())
    }

    pub(crate) fn restore(self, particles: &mut Particles, generation: u32) {
        particles.emitters = self.emitters;
        particles.emitter_indices = particles
            .emitters
            .iter()
            .enumerate()
            .map(|(slot, system)| (system.id, slot))
            .collect();
        particles.generation = generation;
        particles.next_id = self.next_id;
        particles.next_particle = self.next_particle;
        particles.frame = self.frame;
        particles.processed = self.processed;
        particles.advanced = self.advanced;
        particles.phase = self.phase;
        particles.velocity_scratch = self.velocity_scratch;
        particles.bone_systems = self.bone_systems;
        particles.bodies.systems = self.bodies;
        particles.object_emitters = self.object_emitters;
        particles.fires.restore(self.fires);
        particles.gps_scramblers = self.gps;
        particles.scorches.restore_saved(self.scorches);
    }
}

#[cfg(test)]
mod tests;
