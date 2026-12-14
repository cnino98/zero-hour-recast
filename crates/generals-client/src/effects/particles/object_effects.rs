//! Original `SpecialAbilityUpdate` disable shower and `PropagandaTowerBehavior` FX.
use super::{
    Particles, Pose, Template,
    effects::{Nugget, parse_list, rng},
};
use generals_assets::content::ContentFile;
use generals_sim::{
    collision_geometry::{Geometry, Shape},
    skirmish::{
        Skirmish, UnitType,
        hacker_disable::{Effect, Event},
        visibility::Status,
    },
};
use num_traits::ToPrimitive;
use std::{collections::BTreeSet, error::Error};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Attachments(BTreeSet<usize>);

impl Attachments {
    pub(super) const fn new() -> Self {
        Self(BTreeSet::new())
    }
    pub(super) fn clear(&mut self) {
        self.0.clear();
    }
}

pub(super) fn load(
    files: &[ContentFile],
    types: &[UnitType],
    templates: &[Template],
    lists: &mut Vec<Vec<Nugget>>,
) -> Result<Vec<[Option<usize>; 2]>, Box<dyn Error>> {
    types
        .iter()
        .map(|unit| {
            let mut result = [None; 2];
            if let Some(rules) = &unit.behavior.propaganda {
                for (slot, name) in result.iter_mut().zip(&rules.pulse) {
                    if !name.eq_ignore_ascii_case("NONE") {
                        let list = parse_list(
                            files,
                            {
                                let fx = crate::skirmish_data::fx_definition(files, name)?
                                    .ok_or_else(|| format!("missing FXList {name}"))?;
                                &fx.lines
                            },
                            templates,
                            lists,
                            true,
                        )?;
                        *slot = Some(lists.len());
                        lists.push(list);
                    }
                }
            }
            Ok(result)
        })
        .collect()
}

impl Particles {
    pub fn emp_sparks(
        &mut self,
        battle: &crate::playtest::Match,
        index: usize,
        animations: &mut crate::model_animation::Animations,
    ) {
        self.begin(battle.generation, battle.simulation.tick);
        let sparks = &battle.simulation.presentation.emp_sparks[index];
        let Some(template) = self
            .templates
            .iter()
            .position(|entry| entry.name == sparks.name)
        else {
            return;
        };
        let geometry = battle.simulation.body_geometry(sparks.target);
        let generation = battle.generation;
        for _ in 0..sparks.count {
            // CRC=0: native particle construction and offsets use client RNG,
            // after the pulse's gameplay callbacks have completed.
            let id = self.create(
                template,
                Pose::at([0.0; 3]),
                None,
                &mut super::random(animations, generation),
            );
            let mut offset = footprint(geometry, &mut super::random(animations, generation));
            offset[2] = animations
                .effect_integer(generation, [3, sparks.height.trunc().to_u32().unwrap_or(0)])
                .to_f32()
                .expect("EMP offset converts to Real");
            let squared = offset.map(|component| component * component);
            let length = ((squared[0] + squared[1]) + squared[2]).sqrt();
            if length > sparks.height {
                offset[2] = (offset[2] * (1.0 / length)) * sparks.height;
            }
            let emitter = self
                .emitters
                .iter_mut()
                .find(|emitter| emitter.id == id)
                .expect("created EMP spark");
            emitter.object_attachment = Some((sparks.target, Pose::at(offset)));
            emitter.remaining = sparks
                .lifetime
                .to_f32()
                .expect("EMP lifetime converts to Real");
            emitter.delay = animations
                .effect_integer(generation, [1, 100])
                .to_f32()
                .expect("EMP delay converts to Real");
        }
    }

    pub fn neutron_scorch(&mut self, battle: &crate::playtest::Match, index: usize) {
        self.begin(battle.generation, battle.simulation.tick);
        let scorch = &battle.simulation.presentation.neutron_scorches[index];
        self.scorches.add(scorch.position, scorch.radius, 0);
    }

    pub(crate) fn ability_feedback(
        &mut self,
        battle: &crate::playtest::Match,
        event: &generals_sim::skirmish::special_ability::FeedbackEvent,
        animations: &mut crate::model_animation::Animations,
    ) {
        use generals_sim::skirmish::special_ability::FeedbackEffect;
        let FeedbackEffect::DisableParticles {
            name,
            lifetime,
            geometry,
        } = &event.effect
        else {
            return;
        };
        self.begin(battle.generation, battle.simulation.tick);
        let Some(template) = self.templates.iter().position(|entry| entry.name == *name) else {
            return;
        };
        let mut random = super::random(animations, battle.generation);
        // Native construction draws precede the footprint offset draws.
        let id = self.create(template, Pose::at([0.0; 3]), None, &mut random);
        let offset = footprint(geometry, &mut random);
        let emitter = self
            .emitters
            .iter_mut()
            .find(|emitter| emitter.id == id)
            .expect("created disable shower");
        emitter.object_attachment = Some((event.target, Pose::at(offset)));
        emitter.remaining = lifetime.to_f32().expect("UnsignedInt converts to Real");
    }

    pub fn attach_particle(
        &mut self,
        battle: &crate::playtest::Match,
        index: usize,
        animations: &mut crate::model_animation::Animations,
    ) {
        self.begin(battle.generation, battle.simulation.tick);
        self.attach_particle_event(
            &battle.simulation.presentation.attached_particles[index],
            &mut super::random(animations, battle.generation),
        );
    }

    fn attach_particle_event(
        &mut self,
        event: &generals_sim::skirmish::helicopter_death::ParticleAttachment,
        random: &mut impl crate::effects::particles::Random,
    ) {
        let Some(template) = self
            .templates
            .iter()
            .position(|entry| entry.name == event.name)
        else {
            return;
        };
        let local = Pose::at(event.point);
        let id = self.create(template, local.clone(), None, random);
        self.emitters
            .iter_mut()
            .find(|emitter| emitter.id == id)
            .expect("created attached system")
            .object_attachment = Some((event.object, local));
    }

    pub(super) fn object_effects(
        &mut self,
        game: &Skirmish,
        viewer: usize,
        random: &mut impl FnMut(rng::Request) -> rng::Value,
    ) {
        self.attach_created_objects(game, random);
        for (target, lifetime) in disabled_pulses(&game.presentation.disable_events, game.tick) {
            // SH decouples this shower from logic CRC/RNG. Constructor wind
            // draws precede GeometryInfo's client-random footprint draws.
            let Some(template) = self
                .templates
                .iter()
                .position(|template| template.name == "DisabledEffectBinaryShower0")
            else {
                continue;
            };
            self.create(
                template,
                Pose::at([0.0; 3]),
                None,
                &mut rng::ParticleRandom(random),
            );
            let rules = &game.catalog[game.entities[target].type_index];
            let offset = footprint(&rules.geometry, &mut rng::ParticleRandom(random));
            let emitter = self.emitters.last_mut().expect("created disable shower");
            emitter.object_attachment = Some((target, Pose::at(offset)));
            emitter.remaining =
                f32::from(u16::try_from(lifetime).expect("validated disable FX lifetime"));
        }
        for event in &game.presentation.propaganda_events {
            let unit = &game.entities[event.source];
            if matches!(
                game.visibility_status(viewer, event.source),
                Status::Clear | Status::Partial
            ) && let Some(index) = self.propaganda[unit.type_index][usize::from(event.upgraded)]
            {
                self.fire(
                    index,
                    &object_pose(game, event.source, [0.0; 3]),
                    &[],
                    &|point| game.ground_height(point),
                    0.0,
                    random,
                );
            }
        }
        let mut destroyed = Vec::new();
        for emitter in &mut self.emitters {
            let Some((id, local)) = emitter.object_attachment.as_ref() else {
                continue;
            };
            let id = *id;
            if emitter.delay > 0.0 {
                continue;
            }
            if game.entities[id].exists() {
                if emitter.previous.is_some() {
                    emitter.previous = Some(emitter.transform.position);
                }
                emitter.transform =
                    super::model_states::compose(&object_pose(game, id, [0.0; 3]), local);
                let position = game.object_position(id);
                emitter.wind_origin = Some(std::array::from_fn(|axis| {
                    position[axis] + local.position[axis]
                }));
                emitter.shrouded = !matches!(
                    game.visibility_status(viewer, id),
                    Status::Clear | Status::Partial
                );
            } else {
                emitter.transform = local.clone();
                emitter.wind_origin = Some(local.position);
                emitter.object_attachment = None;
                destroyed.push(emitter.id);
            }
        }
        for id in destroyed {
            self.destroy(id);
        }
    }

    fn attach_created_objects(
        &mut self,
        game: &Skirmish,
        random: &mut impl FnMut(rng::Request) -> rng::Value,
    ) {
        for (id, actor) in game.entities.iter().enumerate() {
            if actor.masked() {
                continue;
            }
            let attachment = actor.physical_particle().map(|name| (name, [0.0; 3]));
            let Some((name, point)) = attachment
                .filter(|(name, _)| !name.is_empty() && !name.eq_ignore_ascii_case("NONE"))
            else {
                continue;
            };
            if self.object_emitters.0.insert(id) {
                // Native findTemplate/createParticleSystem returns null for a
                // missing original template. It does not retry the callback.
                if let Some(template) = self
                    .templates
                    .iter()
                    .position(|template| template.name == name)
                {
                    let local = Pose::at(point);
                    self.create(
                        template,
                        local.clone(),
                        None,
                        &mut rng::ParticleRandom(random),
                    );
                    self.emitters
                        .last_mut()
                        .expect("created attached particle system")
                        .object_attachment = Some((id, local));
                }
            }
        }
    }
}

// The event buffer retains the previous frame for audio requests initiated
// between logic updates. Disable particles are produced inside logic, once on
// their own frame; replaying the retained event duplicates both FX and RNG draws.
fn disabled_pulses(events: &[Event], frame: u64) -> impl Iterator<Item = (usize, u32)> + '_ {
    events.iter().filter_map(move |event| {
        if event.frame == frame
            && let Effect::Disabled { target, lifetime } = event.effect
        {
            Some((target, lifetime))
        } else {
            None
        }
    })
}

fn object_pose(game: &Skirmish, id: usize, offset: [f32; 3]) -> Pose {
    let (position, basis) = game.object_transform(id);
    let mut pose = Pose {
        position,
        axes: std::array::from_fn(|column| std::array::from_fn(|row| basis[row][column])),
    };
    let shifted = pose.rotate(offset);
    for (point, shift) in pose.position.iter_mut().zip(shifted) {
        *point += shift;
    }
    pose
}

fn footprint(geometry: &Geometry, random: &mut impl crate::effects::particles::Random) -> [f32; 3] {
    if matches!(geometry.shape, Shape::Box) {
        return [
            random.real(-geometry.major, geometry.major),
            random.real(-geometry.minor, geometry.minor),
            0.0,
        ];
    }
    let radius_squared = geometry.major * geometry.major;
    loop {
        let x = random.real(-geometry.major, geometry.major);
        let y = random.real(-geometry.major, geometry.major);
        let squared = [x * x, y * y];
        if squared[0] + squared[1] <= radius_squared {
            return [x, y, 0.0];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retained_audio_events_do_not_duplicate_disable_showers_or_random_draws() {
        let events = [
            Event {
                object: 3,
                frame: 40,
                effect: Effect::Disabled {
                    target: 8,
                    lifetime: 60,
                },
            },
            Event {
                object: 4,
                frame: 41,
                effect: Effect::DisabledEdge { target: 9 },
            },
            Event {
                object: 4,
                frame: 41,
                effect: Effect::Disabled {
                    target: 9,
                    lifetime: 120,
                },
            },
            Event {
                object: 5,
                frame: 41,
                effect: Effect::Reenabled { target: 10 },
            },
        ];
        let mut master = super::super::tests::template("DisabledEffectBinaryShower0");
        master.slave = Some(1);
        let slave = super::super::tests::template("DisabledEffectBinaryShower1");
        let mut particles = super::super::tests::system(vec![master, slave]);
        let mut creations = Vec::new();
        for frame in 40..=42 {
            for pulse in disabled_pulses(&events, frame) {
                creations.push((frame, pulse));
                particles.create(0, Pose::at([0.0; 3]), None, &mut |_, high| high);
            }
        }
        assert_eq!(creations, [(40, (8, 60)), (41, (9, 120))]);
        assert_eq!(particles.next_id, 4);
        assert_eq!(
            particles
                .emitters
                .iter()
                .filter(|emitter| !emitter.master)
                .count(),
            2
        );
    }

    #[test]
    fn circular_footprint_rejects_corners_and_preserves_client_draw_order() {
        let mut values = [10.0, 10.0, 6.0, 8.0].into_iter();
        let geometry = Geometry {
            shape: Shape::Cylinder,
            major: 10.0,
            minor: 1.0,
            height: 5.0,
            is_small: false,
        };
        let offset = footprint(&geometry, &mut |low: f32, high: f32| {
            assert_eq!(
                [low.to_bits(), high.to_bits()],
                [(-10.0_f32).to_bits(), 10.0_f32.to_bits()]
            );
            values.next().unwrap()
        });
        assert_eq!(
            offset.map(f32::to_bits),
            [6.0, 8.0, 0.0_f32].map(f32::to_bits)
        );
        assert!(values.next().is_none());
    }

    #[test]
    fn box_footprint_samples_distinct_authored_radii_without_rejection() {
        let geometry = Geometry {
            shape: Shape::Box,
            major: 12.0,
            minor: 4.0,
            height: 5.0,
            is_small: false,
        };
        let mut calls = Vec::new();
        let offset = footprint(&geometry, &mut |low: f32, high: f32| {
            calls.push([low, high]);
            high
        });
        assert_eq!(
            offset.map(f32::to_bits),
            [12.0, 4.0, 0.0_f32].map(f32::to_bits)
        );
        assert_eq!(
            calls
                .iter()
                .map(|range| range.map(f32::to_bits))
                .collect::<Vec<_>>(),
            vec![
                [-12.0, 12.0_f32].map(f32::to_bits),
                [-4.0, 4.0_f32].map(f32::to_bits)
            ]
        );
    }
}

#[cfg(all(test, local_validation))]
mod attachment_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/particles/object_effects/attachment_tests.rs"
    ));
}
