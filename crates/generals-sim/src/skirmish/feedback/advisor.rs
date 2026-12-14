//! Source `Object::onDie`, `Player::onStructureConstructionComplete` and rank EVA flags.
use crate::skirmish::Skirmish;

#[derive(Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    BuildingLost,
    UnitLost,
    GeneralLevelUp,
    SuperweaponDetected(u8),
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Event {
    pub frame: u64,
    pub owner: usize,
    pub kind: Kind,
}

impl Skirmish {
    pub(in crate::skirmish) fn advisor_event(&mut self, owner: usize, kind: Kind) {
        self.presentation.advisor_events.push(Event {
            frame: self.tick,
            owner,
            kind,
        });
    }

    pub(in crate::skirmish) fn advisor_on_die(&mut self, object: usize, source: Option<usize>) {
        if source == Some(object) {
            return;
        }
        let actor = &self.entities[object];
        let kinds = &self.catalog[actor.type_index].kind_of;
        let is = |kind| kinds.iter().any(|value| value == kind);
        let kind = if is("STRUCTURE") && is("MP_COUNT_FOR_VICTORY") {
            Kind::BuildingLost
        } else if is("INFANTRY") || is("VEHICLE") {
            Kind::UnitLost
        } else {
            return;
        };
        self.advisor_event(actor.owner, kind);
    }

    pub(in crate::skirmish) fn advisor_structure_completed(&mut self, object: usize) {
        let actor = &self.entities[object];
        let owner = actor.owner;
        let powers = &self.catalog[actor.type_index].special_powers;
        let families: Vec<_> = powers
            .iter()
            .filter_map(|power| match power.power_type.as_str() {
                "SPECIAL_PARTICLE_UPLINK_CANNON"
                | "SUPW_SPECIAL_PARTICLE_UPLINK_CANNON"
                | "LAZR_SPECIAL_PARTICLE_UPLINK_CANNON" => Some(0),
                "SPECIAL_NEUTRON_MISSILE"
                | "NUKE_SPECIAL_NEUTRON_MISSILE"
                | "SUPW_SPECIAL_NEUTRON_MISSILE" => Some(1),
                "SPECIAL_SCUD_STORM" => Some(2),
                _ => None,
            })
            .collect();
        for kind in families {
            self.advisor_event(owner, Kind::SuperweaponDetected(kind));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_death_callbacks_report_owned_combat_losses_and_skip_self_inflicted_or_props() {
        let mut game = crate::skirmish::tests::game();
        game.catalog[0].kind_of.push("MP_COUNT_FOR_VICTORY".into());
        let building = game.spawn(0, 0, [100.0, 100.0], true);
        let infantry = game.spawn(5, 1, [200.0, 100.0], true);
        game.kill_object(building, crate::skirmish::DeathType::Normal);
        game.kill_object(infantry, crate::skirmish::DeathType::Normal);
        assert!(
            game.presentation
                .advisor_events
                .iter()
                .any(|event| event.owner == 0 && event.kind == Kind::BuildingLost)
        );
        assert!(
            game.presentation
                .advisor_events
                .iter()
                .any(|event| event.owner == 1 && event.kind == Kind::UnitLost)
        );
        let count = game.presentation.advisor_events.len();
        game.advisor_on_die(infantry, Some(infantry));
        game.catalog[0]
            .kind_of
            .retain(|kind| kind != "MP_COUNT_FOR_VICTORY");
        game.advisor_on_die(building, None);
        assert_eq!(game.presentation.advisor_events.len(), count);
    }
    #[test]
    fn low_power_query_includes_zero_consumption_sabotage_until_exact_expiration_frame() {
        let mut game = crate::skirmish::tests::game();
        let player = &mut game.players[0];
        player.energy.native = [0, 0];
        player.energy.sabotaged_until = 10;
        assert!(!player.has_sufficient_power(9));
        assert!(player.has_sufficient_power(10));
        player.energy.native = [5, 6];
        assert!(!player.has_sufficient_power(10));
        player.energy.native = [6, 6];
        assert!(player.has_sufficient_power(10));
    }
}
