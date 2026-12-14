//! Represented native model-condition flags shared by draw and containment.
//! `OpenContain::monitorConditionChanges` compares the full drawable flags,
//! including weapon transitions, even when they select the same model.
use crate::skirmish::{Entity, ModelConditions, ModelEnvironment, Skirmish, docking_flags};
use std::collections::BTreeSet;
mod mask;
pub use mask::ModelFlags;
#[cfg(test)]
mod reference;

impl ModelEnvironment {
    #[must_use]
    pub fn conditions(self, time: Option<i32>, weather: Option<i32>) -> BTreeSet<String> {
        [("NIGHT", self.night, time), ("SNOW", self.snow, weather)]
            .into_iter()
            .filter(|(_, initial, placed)| placed_flag(matches!(initial, Some(true)), *placed))
            .map(|(name, _, _)| name.to_owned())
            .collect()
    }
}

const fn placed_flag(initial: bool, value: Option<i32>) -> bool {
    match value {
        Some(1) => false,
        Some(2) => true,
        _ => initial,
    }
}

impl Skirmish {
    pub(in crate::skirmish) fn apply_map_model_environment(
        &mut self,
        id: usize,
        time: Option<i32>,
        weather: Option<i32>,
    ) {
        let conditions = &mut self.entities[id].drawable.model_conditions;
        for (flag, value) in [
            (ModelConditions::NIGHT, time),
            (ModelConditions::SNOW, weather),
        ] {
            conditions.set_flag(flag, placed_flag(conditions.has_flag(flag), value));
        }
    }

    #[must_use]
    pub fn model_flags(&self, unit: &Entity, thresholds: [f32; 2]) -> BTreeSet<String> {
        self.model_flag_mask(unit, thresholds).to_set()
    }

    #[must_use]
    pub fn model_flag_mask(&self, unit: &Entity, thresholds: [f32; 2]) -> ModelFlags {
        let physical_active_body = self.catalog[unit.type_index]
            .physical
            .as_ref()
            .is_some_and(|rules| rules.active_body);
        let mut flags = entity_flags(
            unit,
            physical_active_body,
            matches!(
                self.catalog[unit.type_index].body_kind,
                crate::skirmish::BodyKind::Inactive
            ),
            thresholds,
            self.tick,
        );
        for name in unit.radar.conditions() {
            flags.insert(name);
        }
        if unit.railroad_over_water()
            || unit
                .drawable
                .model_conditions
                .has_flag(crate::skirmish::ModelConditions::OVER_WATER)
        {
            flags.insert("OVER_WATER");
        }
        for name in unit.container_conditions() {
            flags.insert(name);
        }
        if let Some(name) = unit.combat_bike.rider_model {
            flags.insert(name);
        }
        if let Some(name) = unit.combat_bike.steering {
            flags.insert(name);
        }
        if unit.freefall_disabled() {
            flags.insert("FREEFALL");
        }
        if unit.helpers.special.cheering {
            flags.insert("SPECIAL_CHEERING");
        }
        for name in unit.aircraft_conditions() {
            flags.insert(name);
        }
        if let Some(name) = unit.nuclear_launcher_model_condition() {
            flags.insert(name);
        }
        if unit.spectre_afterburners() {
            flags.insert("JETAFTERBURNER");
        }
        if let Some(open) = unit
            .delivery_doors_open()
            .or_else(|| unit.spectre_doors_open())
        {
            flags.insert(if open {
                "DOOR_1_OPENING"
            } else {
                "DOOR_1_CLOSING"
            });
        }
        for name in crate::skirmish::parking::doors::condition_names(unit.production_door_flags) {
            flags.insert(name);
        }
        if unit.loaded()
            && self.catalog[unit.type_index]
                .contain
                .as_ref()
                .is_some_and(|rules| rules.garrison.is_some())
        {
            flags.insert("GARRISONED");
        }
        if self.players[unit.owner].power < 0
            && self.catalog[unit.type_index]
                .kind_of
                .iter()
                .any(|name| name == "POWERED")
        {
            flags.insert("DISABLED");
        }
        if unit
            .drawable
            .model_conditions
            .has_flag(crate::skirmish::ModelConditions::CAPTURED)
        {
            flags.insert("CAPTURED");
        }
        flags
    }
}

fn entity_flags(
    unit: &Entity,
    physical_active_body: bool,
    inactive_body: bool,
    thresholds: [f32; 2],
    tick: u64,
) -> ModelFlags {
    let ratio = if unit.max_health > 0.0 {
        unit.health / unit.max_health
    } else {
        1.0
    };
    let mut flags = ModelFlags::default();
    for (name, active) in [
        (
            "NIGHT",
            unit.drawable
                .model_conditions
                .has_flag(ModelConditions::NIGHT),
        ),
        (
            "SNOW",
            unit.drawable
                .model_conditions
                .has_flag(ModelConditions::SNOW),
        ),
        (
            "RUBBLE",
            unit.drawable.model_conditions.has_flag(1 << 5)
                || !inactive_body
                    && !unit.alive()
                    && !unit.post_collapse()
                    && !unit.crate_present()
                    && (!unit.corpse_present() || unit.helicopter_corpse())
                    && (!unit.physical_present() || physical_active_body),
        ),
        ("POST_COLLAPSE", unit.post_collapse()),
        ("DYING", unit.corpse_present()),
        ("DAMAGED", ratio <= thresholds[0] && ratio > thresholds[1]),
        ("REALLYDAMAGED", ratio <= thresholds[1] && ratio > 0.0),
        ("MOVING", unit.moving()),
        ("PREORDER", unit.drawable.model_conditions.preordered),
        (
            "PRONE",
            unit.drawable
                .model_conditions
                .has_flag(crate::skirmish::ModelConditions::PRONE),
        ),
        (
            "PANICKING",
            unit.drawable
                .model_conditions
                .has_flag(crate::skirmish::ModelConditions::PANICKING),
        ),
        (
            "RAPPELLING",
            unit.drawable
                .model_conditions
                .has_flag(crate::skirmish::ModelConditions::RAPPELLING),
        ),
        ("AFLAME", unit.aflame()),
        ("SECOND_LIFE", unit.battle_bus_grounded()),
        ("STUNNED_FLAILING", unit.physics_flailing()),
        (
            "STUNNED",
            unit.physics_stunned() && !unit.physics_flailing(),
        ),
        ("SMOLDERING", unit.smoldering()),
        ("TURRET_ROTATE", unit.ai.turret.rotating),
        ("ATTACKING", unit.attacking()),
        ("FRONTCRUSHED", unit.damage_state.front_crushed),
        ("BACKCRUSHED", unit.damage_state.back_crushed),
        ("CARRYING", unit.cargo > 0),
    ] {
        if active {
            flags.insert(name);
        }
    }
    append_docking_conditions(unit, &mut flags);
    append_construction_conditions(unit, &mut flags);
    append_death_conditions(unit, &mut flags);
    for name in [
        unit.continuous_fire_condition(),
        unit.death_condition(),
        unit.drone_condition(),
        unit.battle_plan_condition(),
    ]
    .into_iter()
    .flatten()
    {
        flags.insert(name);
    }
    for name in unit.upgrade_conditions(tick) {
        flags.insert(name);
    }
    append_weapon_conditions(unit, &mut flags);
    append_ability_conditions(unit, &mut flags);
    flags
}

fn append_ability_conditions(unit: &Entity, flags: &mut ModelFlags) {
    for (name, bit) in [
        ("FIRING_A", 36),
        ("PACKING", 73),
        ("UNPACKING", 74),
        ("DEPLOYED", 75),
        ("RAISING_FLAG", 87),
    ] {
        if unit.drawable.model_conditions.has_flag(1 << bit) {
            flags.insert(name);
        }
    }
}

fn append_docking_conditions(unit: &Entity, flags: &mut ModelFlags) {
    for (name, bit) in [
        ("DOCKING", docking_flags::DOCKING),
        ("DOCKING_BEGINNING", docking_flags::BEGINNING),
        ("DOCKING_ACTIVE", docking_flags::ACTIVE),
        ("DOCKING_ENDING", docking_flags::ENDING),
    ] {
        if unit.docking_flags & bit != 0 {
            flags.insert(name);
        }
    }
}

fn append_construction_conditions(unit: &Entity, flags: &mut ModelFlags) {
    for (name, active) in [
        ("ACTIVELY_CONSTRUCTING", unit.actively_constructing()),
        ("AWAITING_CONSTRUCTION", unit.awaiting_construction()),
        ("PARTIALLY_CONSTRUCTED", unit.partially_constructed()),
        ("SOLD", unit.sold_model()),
        (
            "ACTIVELY_BEING_CONSTRUCTED",
            unit.actively_being_constructed(),
        ),
    ] {
        if active {
            flags.insert(name);
        }
    }
}

fn append_death_conditions(unit: &Entity, flags: &mut ModelFlags) {
    for (name, flag) in [
        ("TOPPLED", crate::skirmish::ModelConditions::TOPPLED),
        ("BURNED", crate::skirmish::ModelConditions::BURNED),
        ("PARACHUTING", crate::skirmish::ModelConditions::PARACHUTING),
        ("FREEFALL", crate::skirmish::ModelConditions::FREEFALL),
        (
            "EXPLODED_FLAILING",
            crate::skirmish::ModelConditions::EXPLODED_FLAILING,
        ),
        (
            "EXPLODED_BOUNCING",
            crate::skirmish::ModelConditions::EXPLODED_BOUNCING,
        ),
    ] {
        if unit.drawable.model_conditions.has_flag(flag) {
            flags.insert(name);
        }
    }
}

fn append_weapon_conditions(unit: &Entity, flags: &mut ModelFlags) {
    match unit.armor_salvage_level() {
        1 => {
            flags.insert("ARMORSET_CRATEUPGRADE_ONE");
        }
        2 => {
            flags.insert("ARMORSET_CRATEUPGRADE_TWO");
        }
        _ => {}
    }
    if unit.weapon_set_upgraded() {
        flags.insert("WEAPONSET_PLAYER_UPGRADE");
    }
    if unit.salvage_level() != 0 {
        flags.insert(if unit.salvage_level() == 1 {
            "WEAPONSET_CRATEUPGRADE_ONE"
        } else {
            "WEAPONSET_CRATEUPGRADE_TWO"
        });
    }

    for (slot, condition) in unit.weapon_set.status.condition.iter().enumerate() {
        if let Some(condition) = condition {
            flags.insert(condition);
            flags.insert(["USING_WEAPON_A", "USING_WEAPON_B", "USING_WEAPON_C"][slot]);
        }
    }
}

#[cfg(test)]
mod environment_tests {
    use super::*;

    #[test]
    fn actual_neutral_placement_applies_day_and_snow_after_drawable_bind() {
        let mut game = crate::skirmish::tests::game();
        game.layout.model_environment = ModelEnvironment {
            night: Some(true),
            snow: Some(false),
        };
        let kind = game.type_for(0, crate::skirmish::Kind::Builder).unwrap();
        let index = game.layout.neutral_objects.len();
        game.layout
            .neutral_objects
            .push(crate::skirmish::NeutralObject {
                time: Some(1),
                weather: Some(2),
                enabled: None,
                powered: None,
                unsellable: None,
                initial_health: None,
                attitude: None,
                recruitable: None,
                selectable: None,
                script_name: None,
                script_targetable: false,
                indestructible: false,
                original_team: "team".into(),
                name: game.catalog[kind].name.clone(),
                position: [200.0, 200.0, 0.0],
                angle: 0.0,
            });
        let id = game.spawn_neutral_object(index, false).unwrap();
        let flags = game.model_flags(&game.entities[id], [0.5, 0.1]);
        assert!(!flags.contains("NIGHT") && flags.contains("SNOW"));
        let fresh = game.spawn(kind, 0, [400.0, 400.0], true);
        let flags = game.model_flags(&game.entities[fresh], [0.5, 0.1]);
        assert!(flags.contains("NIGHT") && !flags.contains("SNOW"));
    }

    #[test]
    fn drawable_bind_and_instance_environment_are_mutable_flags_not_persistent_overrides() {
        let mut game = crate::skirmish::tests::game();
        game.layout.model_environment = ModelEnvironment {
            night: Some(true),
            snow: Some(true),
        };
        let kind = game.type_for(0, crate::skirmish::Kind::Builder).unwrap();
        let id = game.spawn(kind, 0, [200.0, 200.0], true);
        let flags = game.model_flags(&game.entities[id], [0.5, 0.1]);
        assert!(flags.contains("NIGHT") && flags.contains("SNOW"));
        game.apply_map_model_environment(id, Some(1), Some(0));
        let flags = game.model_flags(&game.entities[id], [0.5, 0.1]);
        assert!(!flags.contains("NIGHT") && flags.contains("SNOW"));
        game.apply_map_model_environment(id, Some(99), Some(1));
        assert!(
            game.model_flags(&game.entities[id], [0.5, 0.1])
                .is_disjoint(&["NIGHT".into(), "SNOW".into()].into())
        );
        // A later native Drawable::setTimeOfDay assignment wins over initial DAY.
        game.entities[id]
            .drawable
            .model_conditions
            .set_flag(ModelConditions::NIGHT, true);
        assert!(
            game.model_flags(&game.entities[id], [0.5, 0.1])
                .contains("NIGHT")
        );
        game.layout.model_environment = ModelEnvironment {
            night: None,
            snow: None,
        };
        let fresh = game.spawn(kind, 0, [400.0, 400.0], true);
        let flags = game.model_flags(&game.entities[fresh], [0.5, 0.1]);
        assert!(!flags.contains("NIGHT") && !flags.contains("SNOW"));
        game.apply_map_model_environment(fresh, Some(2), Some(2));
        let flags = game.model_flags(&game.entities[fresh], [0.5, 0.1]);
        assert!(flags.contains("NIGHT") && flags.contains("SNOW"));
    }
}
