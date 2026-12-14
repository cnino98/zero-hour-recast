//! SH UnitCrateCollide.cpp: factory creation precedes the default radius20 search.
use super::{Skirmish, object_sounds::Action, veterancy_crate::Restrictions};

#[derive(serde::Serialize)]
pub struct Rules {
    pub unit: String,
    pub count: u32,
    pub restrictions: Restrictions,
    pub allow_multi_pickup: bool,
    pub effect: String,
    pub sound: String,
}

impl Skirmish {
    pub(super) fn unit_crate_contact(&mut self, id: usize, ordinal: usize, target: usize) {
        let actor = &self.entities[id];
        let other = &self.entities[target];
        let rules = &self.catalog[actor.type_index].behavior.unit_crates[ordinal];
        let restriction = &rules.restrictions;
        let unit = &self.catalog[other.type_index];
        let building =
            restriction.building_pickup && unit.kind_of.iter().any(|kind| kind == "STRUCTURE");
        if other.owner == self.neutral_owner()
            || (other.ai.registration.is_none() && !building)
            || !restriction
                .required
                .iter()
                .all(|kind| unit.kind_of.contains(kind))
            || unit
                .kind_of
                .iter()
                .any(|kind| kind == "PARACHUTE" || restriction.forbidden.contains(kind))
            || other.is_effectively_dead()
            || (!building && self.height_above_ground(id) > 0.0)
            || (!rules.allow_multi_pickup
                && self.update_objects[actor.update_owner].destroy_requested)
            || (restriction.forbid_owner && actor.owner == other.owner)
            || (restriction.human_only && self.computer_player(other.owner))
            || restriction
                .science
                .as_ref()
                .is_some_and(|science| !self.players[other.owner].has_science(science))
        {
            return;
        }
        let Some(kind) = self.catalog.iter().position(|unit| unit.name == rules.unit) else {
            return;
        };
        let count = rules.count;
        let effect = rules.effect.clone();
        let sound = rules.sound.clone();
        let owner = other.owner;
        let team = self.team_membership.default_team(owner);
        for _ in 0..count {
            let child = self.new_object_on_team(kind, owner, Some(team));
            let origin = self.object_position(target);
            let position = self
                .find_default_position_around(origin, 20.0, None)
                .unwrap_or(origin);
            self.set_object_orientation(child, self.entities[target].facing);
            self.set_object_position(child, position);
        }
        self.object_sound(target, sound, Action::Play);
        self.object_fx(target, effect);
        self.destroy_maintenance_object(id);
    }
}

#[cfg(test)]
mod tests;
