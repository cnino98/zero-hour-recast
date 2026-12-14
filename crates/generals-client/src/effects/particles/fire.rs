//! Invisible fire drawables and native dynamic firestorm particle ownership.
use super::{Particles, Pose, Template};
use crate::skirmish_data::{blocks, definition};
use generals_assets::virtual_assets::VirtualAssets;
use generals_sim::skirmish::{Skirmish, UnitType};
use std::{collections::BTreeMap, error::Error};
mod instances;
mod projectiles;

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/particles/fire/installed_tests.rs"
));

#[cfg(test)]
mod tests {
    use super::*;

    use crate::effects::particles::tests::template;

    #[test]
    fn required_fire_templates_resolve_in_authored_order_and_missing_names_fail() {
        let pending = Pending {
            projectiles: BTreeMap::new(),
            module_names: vec!["Storm".into()],
            bindings: BTreeMap::from([(
                4,
                (vec!["Flame".into(), "Ring".into()], vec!["Storm".into()]),
            )]),
        };
        let templates = [template("Ring"), template("Storm"), template("Flame")];
        let resolved = pending.resolve(&templates).unwrap();
        assert_eq!(resolved.bindings[&4].draw, [2, 0]);
        assert_eq!(resolved.module_templates["Storm"], 1);
        let missing = Pending {
            projectiles: BTreeMap::new(),
            module_names: Vec::new(),
            bindings: BTreeMap::from([(4, (vec!["Absent".into()], Vec::new()))]),
        };
        assert!(missing.resolve(&templates).is_err());
    }

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/particles/fire/tests/installed_tests.rs"
    ));
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) enum Attachment {
    Object(usize),
    Projectile(u64),
}

pub(super) struct Pending {
    bindings: BTreeMap<usize, (Vec<String>, Vec<String>)>,
    projectiles: projectiles::Bindings,
    module_names: Vec<String>,
}

pub(super) struct Bindings {
    pub(super) draw: Vec<usize>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Active {
    draw: Option<Vec<u64>>,
}

pub(super) struct Fires {
    pub(super) bindings: BTreeMap<usize, Bindings>,
    active: BTreeMap<usize, Active>,
    projectile_bindings: BTreeMap<(usize, usize, bool), Vec<usize>>,
    projectiles: BTreeMap<u64, bool>,
    instances: instances::Instances,
    module_templates: BTreeMap<String, usize>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Saved {
    active: BTreeMap<usize, Active>,
    projectiles: BTreeMap<u64, bool>,
    instances: instances::Instances,
}

impl Fires {
    pub(super) fn capture(&self) -> Saved {
        Saved {
            active: self.active.clone(),
            projectiles: self.projectiles.clone(),
            instances: self.instances.clone(),
        }
    }
    pub(super) fn restore(&mut self, state: Saved) {
        self.active = state.active;
        self.projectiles = state.projectiles;
        self.instances = state.instances;
    }
}

impl Fires {
    pub(super) const fn empty() -> Self {
        Self {
            bindings: BTreeMap::new(),
            active: BTreeMap::new(),
            projectile_bindings: BTreeMap::new(),
            projectiles: BTreeMap::new(),
            instances: instances::Instances::empty(),
            module_templates: BTreeMap::new(),
        }
    }

    pub(super) fn reset(&mut self) {
        self.active.clear();
        self.projectiles.clear();
        self.instances.reset();
    }
}

impl Pending {
    pub(super) fn load(assets: &VirtualAssets, types: &[UnitType]) -> Result<Self, Box<dyn Error>> {
        let selected: Vec<_> = types.iter().map(|unit| unit.name.as_str()).collect();
        let (files, _) = crate::skirmish_data::source_files::effective(assets, &selected)?;
        let mut bindings = BTreeMap::new();
        for (index, unit) in types
            .iter()
            .enumerate()
            .filter(|(_, unit)| unit.fire.is_some())
        {
            let object = definition(&files, "Object", &unit.name)?;
            let mut names = Vec::new();
            for draw in blocks(&object.lines, 0, "Draw")? {
                let parsed = crate::model_animation::state_particles::particle_draw(draw)?;
                if parsed.states.len() != 1
                    || parsed.bones[0]
                        .iter()
                        .any(|bone| !bone.eq_ignore_ascii_case("none"))
                {
                    return Err(format!(
                        "{}: fire drawable requires its original single none-bone state",
                        unit.name
                    )
                    .into());
                }
                names.extend(parsed.states.into_iter().flatten());
            }
            let storm = unit
                .fire
                .as_ref()
                .and_then(|rules| rules.storm.as_ref())
                .map_or_else(Vec::new, |storm| storm.particles.clone());
            bindings.insert(index, (names, storm));
        }
        Ok(Self {
            bindings,
            projectiles: projectiles::load(assets, types)?,
            module_names: types
                .iter()
                .flat_map(|unit| &unit.behavior.firestorms)
                .flat_map(|rules| rules.particles.iter().flatten().cloned())
                .collect(),
        })
    }

    pub(super) fn names(&self) -> impl Iterator<Item = &str> {
        self.bindings
            .values()
            .flat_map(|(draw, storm)| draw.iter().chain(storm).map(String::as_str))
            .chain(self.projectiles.values().flatten().map(String::as_str))
            .chain(self.module_names.iter().map(String::as_str))
    }

    pub(super) fn resolve(self, templates: &[Template]) -> Result<Fires, Box<dyn Error>> {
        let mut result = Fires::empty();
        let resolve = |names: Vec<String>| -> Result<Vec<usize>, Box<dyn Error>> {
            names
                .into_iter()
                .map(|name| {
                    templates
                        .iter()
                        .position(|template| template.name == name)
                        .ok_or_else(|| {
                            format!("missing original fire ParticleSystem {name}").into()
                        })
                })
                .collect()
        };
        for name in self.module_names {
            let template = templates
                .iter()
                .position(|template| template.name == name)
                .ok_or_else(|| format!("missing original firestorm ParticleSystem {name}"))?;
            result.module_templates.insert(name, template);
        }
        for (kind, (draw, storm)) in self.bindings {
            resolve(storm)?;
            result.bindings.insert(
                kind,
                Bindings {
                    draw: resolve(draw)?,
                },
            );
        }
        for (weapon, names) in self.projectiles {
            result.projectile_bindings.insert(weapon, resolve(names)?);
        }
        Ok(result)
    }
}

impl Particles {
    pub(super) fn fire_object_draws(&self, game: &Skirmish) -> Vec<usize> {
        game.entities
            .iter()
            .enumerate()
            .filter_map(|(id, actor)| {
                // sync_fire_object rejects these before RNG or creation. Avoid
                // carrying retained history into the drawable merge and sort.
                if actor.masked() || !actor.has_drawable() {
                    return None;
                }
                self.fires
                    .bindings
                    .get(&actor.type_index)
                    .is_some_and(|binding| !binding.draw.is_empty())
                    .then_some(id)
            })
            .collect()
    }

    pub(super) fn sync_fire_object(
        &mut self,
        game: &Skirmish,
        id: usize,
        region: [[f32; 2]; 2],
        hidden: bool,
        random: &mut impl crate::effects::particles::Random,
    ) {
        let Some(actor) = game.entities.get(id) else {
            return;
        };
        let Some(bindings) = self.fires.bindings.get(&actor.type_index) else {
            return;
        };
        if bindings.draw.is_empty()
            || actor.masked()
            || !actor.has_drawable()
            || self
                .fires
                .active
                .get(&id)
                .is_some_and(|state| state.draw.is_some())
            || hidden
            || !super::model_states::view::contains(region, actor.position)
        {
            return;
        }
        let templates = bindings.draw.clone();
        let mut systems = Vec::new();
        for template in templates {
            let system = self.create(template, object_pose(game, id), None, random);
            self.emitters
                .last_mut()
                .expect("fire drawable system")
                .fire_attachment = Some(Attachment::Object(id));
            systems.push(system);
        }
        self.fires.active.entry(id).or_insert_with(active).draw = Some(systems);
    }

    pub(super) fn prepare_fire_drawables(
        &mut self,
        game: &Skirmish,
        hidden: &impl Fn(usize) -> bool,
    ) {
        self.retire_fire_drawables(game);
        for emitter in &mut self.emitters {
            if let Some(Attachment::Object(id)) = emitter.fire_attachment
                && !emitter.lifecycle.destroyed
            {
                emitter.transform = object_pose(game, id);
                emitter.shrouded = hidden(id);
            }
        }
    }

    fn retire_fire_drawables(&mut self, game: &Skirmish) {
        let removed: Vec<_> = self
            .fires
            .active
            .keys()
            .copied()
            .filter(|&id| {
                game.entities
                    .get(id)
                    .is_none_or(|actor| actor.masked() || !actor.has_drawable())
            })
            .collect();
        for id in removed {
            let state = self.fires.active.remove(&id).expect("active fire object");
            for emitter in &mut self.emitters {
                if state
                    .draw
                    .as_ref()
                    .is_some_and(|systems| systems.contains(&emitter.id))
                {
                    emitter.lifecycle.destroyed = true;
                    emitter.wind_origin = Some([0.0; 3]);
                }
            }
            // FirestormDynamicGeometry's destructor does not destroy its free systems.
        }
    }
}

const fn active() -> Active {
    Active { draw: None }
}

fn object_pose(game: &Skirmish, id: usize) -> Pose {
    let (sine, cosine) = game.entities[id].facing.sin_cos();
    Pose {
        position: game.object_position(id),
        axes: [[cosine, sine, 0.0], [-sine, cosine, 0.0], [0.0, 0.0, 1.0]],
    }
}
