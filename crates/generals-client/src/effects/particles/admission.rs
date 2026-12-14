//! `ParticleSys::createParticle` and `GameLODManager::isParticleSkipped`.
use super::{Particle, Particles};

pub(super) const AREA_EFFECT: u8 = 11;
const ALWAYS_RENDER: u8 = 13;

pub fn priority(name: &str) -> Result<u8, String> {
    [
        "NONE",
        "WEAPON_EXPLOSION",
        "SCORCHMARK",
        "DUST_TRAIL",
        "BUILDUP",
        "DEBRIS_TRAIL",
        "UNIT_DAMAGE_FX",
        "DEATH_EXPLOSION",
        "SEMI_CONSTANT",
        "CONSTANT",
        "WEAPON_TRAIL",
        "AREA_EFFECT",
        "CRITICAL",
        "ALWAYS_RENDER",
    ]
    .iter()
    .position(|value| value.eq_ignore_ascii_case(name))
    .map(|index| u8::try_from(index).expect("native particle priorities"))
    .ok_or_else(|| format!("invalid particle priority {name}"))
}

pub struct Admission {
    pub maximum: usize,
    field_maximum: usize,
    minimum: u8,
    skip_minimum: u8,
    skip_mask: u32,
    generations: u32,
    level: Option<usize>,
}

impl Admission {
    pub const fn new(maximum: usize, field_maximum: usize) -> Self {
        Self {
            maximum,
            field_maximum,
            minimum: 1,
            skip_minimum: 1,
            skip_mask: 0,
            generations: 0,
            level: None,
        }
    }
    pub(crate) fn level(&mut self, level: usize, minimum: u8, skip_minimum: u8, skip_mask: u32) {
        if self.level == Some(level) {
            return;
        }
        self.level = Some(level);
        self.generations = 0;
        self.minimum = minimum;
        self.skip_minimum = skip_minimum;
        self.skip_mask = skip_mask;
    }
    const fn allows(&mut self, priority: u8) -> bool {
        if priority < self.minimum {
            return false;
        }
        if priority < self.skip_minimum {
            self.generations = self.generations.wrapping_add(1);
            if self.generations & self.skip_mask != self.skip_mask {
                return false;
            }
        }
        true
    }
}

impl Particles {
    pub(super) fn admit(&mut self, index: usize, mut particle: Particle, priority: u8) -> bool {
        if !self.admission.allows(priority) {
            return false;
        }
        let emitter = &self.emitters[index];
        if !emitter.particles.is_empty()
            && priority == AREA_EFFECT
            && self.templates[emitter.template].drawing.ground_aligned
            && self.field_particle_count > self.admission.field_maximum
        {
            return false;
        }
        if priority != ALWAYS_RENDER {
            let count: usize = self
                .emitters
                .iter()
                .map(|emitter| emitter.particles.len())
                .sum();
            if count > self.admission.maximum {
                let mut remaining = count - self.admission.maximum;
                // Preserve the unsigned post-decrement in removeOldestParticles:
                // an exhausted request returns requested+1, so the caller still rejects.
                while remaining != 0 {
                    let oldest = self
                        .emitters
                        .iter()
                        .enumerate()
                        .flat_map(|(system, emitter)| {
                            emitter.particles.iter().enumerate().filter_map(
                                move |(index, particle)| {
                                    (particle.priority > 0 && particle.priority < priority)
                                        .then_some((
                                            (particle.priority, particle.order),
                                            system,
                                            index,
                                        ))
                                },
                            )
                        })
                        .min_by_key(|entry| entry.0);
                    let Some((_, system, index)) = oldest else {
                        break;
                    };
                    let removed = self.emitters[system].particles.remove(index);
                    if let Some(child) = removed.controlled
                        && let Some(index) = self.emitter_index(child)
                    {
                        self.emitters[index].control_particle = None;
                        self.destroy(child);
                    }
                    remaining -= 1;
                }
                return false;
            }
            if self.admission.maximum == 0 {
                return false;
            }
        }
        // The gate takes the master priority for slave births, but the
        // constructor enrolls each particle under its own system priority.
        particle.priority = self.templates[self.emitters[index].template].priority;
        particle.order = self.next_particle;
        self.next_particle = self.next_particle.wrapping_add(1);
        self.emitters[index].particles.push(particle);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::particles::{
        Pose,
        tests::{system, template},
    };

    #[test]
    fn skip_counter_counts_only_eligible_attempts_and_resets_only_on_level_change() {
        let mut state = Admission::new(2500, 30);
        state.level(0, 3, 11, 3);
        assert!(!state.allows(2));
        assert!(state.allows(13));
        assert!(!state.allows(3)); // counter 1
        state.level(0, 3, 11, 3);
        assert!(!state.allows(10)); // counter 2, unchanged level did not reset
        assert!(state.allows(10)); // counter 3
        state.level(1, 3, 11, 3);
        assert!(!state.allows(10)); // changed level resets
        assert!(state.allows(11));
        assert_eq!(state.generations, 1);
    }

    #[test]
    fn cap_allows_one_excess_then_evicts_lower_priority_and_rejects_the_new_particle() {
        let mut low = template("dust");
        low.priority = 3;
        let mut high = template("explosion");
        high.priority = 7;
        let mut particles = system(vec![low, high]);
        particles.admission.maximum = 1;
        let mut random = |low: f32, _: f32| low;
        let low = particles.create(0, Pose::at([0.0; 3]), None, &mut random);
        let high = particles.create(1, Pose::at([0.0; 3]), None, &mut random);
        particles.update_emitter(0, 0, &mut random, &|_| 0.0);
        particles.update_emitter(1, 0, &mut random, &|_| 0.0);
        assert_eq!(
            particles
                .emitters
                .iter()
                .map(|e| e.particles.len())
                .sum::<usize>(),
            2
        );
        // New high-priority info is generated, then native removal evicts dust.
        // Its unsigned post-decrement return differs from requested count, so no replacement.
        let candidate = particles.emitters[1].generate(
            &particles.templates[1],
            1.0,
            (0, 1),
            1,
            &mut particles.velocity_scratch,
            &mut random,
        );
        assert!(!particles.admit(1, candidate, 7));
        assert!(
            particles.emitters[particles.emitter_index(low).unwrap()]
                .particles
                .is_empty()
        );
        assert_eq!(
            particles.emitters[particles.emitter_index(high).unwrap()]
                .particles
                .len(),
            1
        );
    }

    #[test]
    fn always_render_gate_uses_master_priority_but_slave_enrolls_in_its_own_priority() {
        let mut master = template("master");
        master.priority = 13;
        master.slave = Some(1);
        let slave = template("slave");
        let mut particles = system(vec![master, slave]);
        particles.admission.maximum = 0;
        let mut random = |low: f32, _: f32| low;
        particles.create(0, Pose::at([0.0; 3]), None, &mut random);
        particles.logic(0, &mut random, &|_| 0.0);
        assert_eq!(
            particles
                .emitters
                .iter()
                .map(|e| e.particles.len())
                .sum::<usize>(),
            2
        );
        assert_eq!(particles.emitters[0].particles[0].priority, 1);
        assert_eq!(particles.emitters[1].particles[0].priority, 13);
    }
}
