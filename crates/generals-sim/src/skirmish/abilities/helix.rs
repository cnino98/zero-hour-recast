//! `HelixContain` and the Helix's persistent napalm ability, SH 2bfaea60.
use crate::skirmish::{Entity, Skirmish, special_ability::PowerType};

#[derive(serde::Serialize, serde::Deserialize)]
pub(in crate::skirmish) struct State {
    pub(in crate::skirmish) passenger_bonus: bool,
}

impl State {
    pub(in crate::skirmish) const fn new() -> Self {
        Self {
            passenger_bonus: false,
        }
    }
}

impl Entity {
    pub(in crate::skirmish) const fn garrison_weapon_bonus(&self) -> bool {
        self.garrisoned() || self.helix.passenger_bonus
    }
}

impl Skirmish {
    fn helix_power(&self, id: usize) -> Option<&str> {
        self.entities.get(id)?;
        let ordinal = self.first_special_ability(id, PowerType::SpecialHelixNapalmBomb)?;
        self.catalog[self.entities[id].type_index]
            .behavior
            .special_abilities[ordinal]
            .power
            .as_ref()
            .map(|power| power.name.as_str())
    }

    pub fn helix_bomb_ready_frame(&mut self, id: usize) -> Option<u64> {
        let power = self.helix_power(id)?.to_owned();
        self.special_power_ready_frame(id, &power).map(u64::from)
    }

    pub fn helix_bomb_ready(&mut self, id: usize) -> bool {
        let eligible = self.entities.get(id).is_some_and(|actor| {
            actor.complete() && !self.object_disabled(id) && actor.contained_by().is_none()
        });
        if !eligible {
            return false;
        }
        let Some(power) = self.helix_power(id).map(str::to_owned) else {
            return false;
        };
        self.special_power_ready(id, &power)
    }

    pub fn helix_bomb_percent(&mut self, id: usize) -> Option<f32> {
        let power = self.helix_power(id)?.to_owned();
        Some(self.special_power_percent(id, &power))
    }

    /// Orders the authored persistent napalm ability at a world position.
    /// # Errors
    /// Rejects unavailable or recharging powers and off-map positions.
    pub fn helix_bomb(&mut self, id: usize, target: [f32; 2]) -> Result<(), &'static str> {
        self.ready_actor(id)?;
        if !self.helix_bomb_ready(id) || self.cell_at(target).is_none() {
            return Err("Helix napalm bomb is unavailable");
        }
        let Some(power) = self.helix_power(id).map(str::to_owned) else {
            return Err("Helix napalm ability is unavailable");
        };
        let position = [target[0], target[1], self.ground_height(target)];
        if !self.special_power_at_location(id, &power, position, false) {
            return Err("Helix napalm ability rejected the command");
        }
        Ok(())
    }

    pub(in crate::skirmish) fn deploy_helix_passengers(&mut self, carrier: usize) -> bool {
        if !self.catalog[self.entities[carrier].type_index].is_helix_container() {
            return false;
        }
        // HelixContain::redeployOccupants places every real passenger eight
        // units above the host. Its portable object is outside this list.
        let position = self.object_position(carrier);
        for index in 0..self.entities[carrier].containment.passengers.len() {
            let id = self.entities[carrier].containment.passengers[index];
            self.entities[id].position = [position[0], position[1]];
            self.entities[id].containment.height = position[2] + 8.0;
        }
        true
    }
}

#[cfg(test)]
pub(in crate::skirmish) mod tests;
