//! SH UnitCrateCollide.cpp: factory creation precedes the default radius20 search.
use crate::skirmish::{Skirmish, object_sounds::Action, veterancy_crate::Restrictions};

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
    pub(in crate::skirmish) fn unit_crate_contact(
        &mut self,
        id: usize,
        ordinal: usize,
        target: usize,
    ) {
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
mod tests {
    use super::*;
    use crate::skirmish::{
        BodyKind, Faction, Kind,
        tests::{fixture_type, game, register_behavior},
    };

    #[test]
    fn reward_creates_two_real_default_team_objects_and_consumes_once_without_charging() {
        let mut game = game();
        game.catalog[6].name = "AmericaTankCrusader".into();
        let mut item = fixture_type(Faction::Civilian, Kind::Crate);
        item.name = "CrusaderCrate".into();
        item.body_kind = BodyKind::Inactive;
        item.initial_health = 0.0;
        item.max_health = 0.0;
        item.behavior.unit_crates.push(Rules {
            unit: game.catalog[6].name.clone(),
            count: 2,
            restrictions: Restrictions {
                required: vec!["VEHICLE".into()],
                forbidden: vec!["PROJECTILE".into()],
                forbid_owner: false,
                building_pickup: false,
                human_only: false,
                science: None,
            },
            allow_multi_pickup: false,
            effect: String::new(),
            sound: "CrateFreeUnit".into(),
        });
        register_behavior(&mut item, "UnitCrateCollide", 0x10);
        let kind = game.catalog.len();
        game.catalog.push(item);
        let collector = game.spawn(6, 0, [300.0, 200.0], true);
        let crate_id = game.spawn(kind, game.neutral_owner(), [300.0, 200.0], true);
        assert!(game.entities[crate_id].crate_present());
        let before = game.entities.len();
        let cash = game.players[0].cash;
        game.object_collide(crate_id, Some(collector));
        assert_eq!(game.entities.len(), before + 2);
        assert_eq!(game.players[0].cash, cash);
        for id in before..game.entities.len() {
            assert_eq!(game.entities[id].owner, 0);
            assert_eq!(game.entities[id].type_index, 6);
            assert_eq!(game.entities[id].producer, None);
            assert_eq!(
                game.team_membership.team_of(id),
                Some(game.team_membership.default_team(0))
            );
            assert!(game.entities[id].position.into_iter().all(f32::is_finite));
        }
        assert!(
            game.presentation
                .object_sounds
                .iter()
                .any(|event| event.name == "CrateFreeUnit" && event.object == collector)
        );
        game.object_collide(crate_id, Some(collector));
        assert_eq!(game.entities.len(), before + 2);
        game.process_update_destruction();
        assert!(!game.entities[crate_id].exists());
        assert!(!game.entities[crate_id].crate_present());
    }
}
