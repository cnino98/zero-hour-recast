//! `AIAttackAreaState` and its retained attack-then-idle submachine.
// AIAttackAreaState::ENEMY_SCAN_RATE and its unrestricted closest-enemy query.
const ENEMY_SCAN_RATE: u32 = crate::skirmish::LOGIC_FRAMES_PER_SECOND;
const ENEMY_SEARCH_RANGE: f32 = 9999.9;

use crate::skirmish::{AiArea, Order, Skirmish, UnitAiUpdate, startup};

#[derive(serde::Serialize, serde::Deserialize)]
pub(in crate::skirmish) struct State {
    area: AiArea,
    next_scan: u64,
    target: Option<usize>,
}

impl Skirmish {
    pub(in crate::skirmish) fn attack_area(
        &mut self,
        id: usize,
        points: &[[f32; 2]],
    ) -> Result<(), &'static str> {
        let actor = self.active_actor(id)?;
        if matches!(
            self.catalog[actor.type_index].ai.update,
            UnitAiUpdate::Absent
        ) {
            return Ok(());
        }
        if points.len() < 3 || points.iter().flatten().any(|value| !value.is_finite()) {
            return Err("Attack area polygon is malformed");
        }
        self.native_attack_area_from(id, points.to_vec(), 1);
        Ok(())
    }

    pub(in crate::skirmish) fn native_attack_area_from(
        &mut self,
        id: usize,
        points: Vec<[f32; 2]>,
        source: i32,
    ) {
        if self.native_subclass_command(
            id,
            crate::skirmish::ai_dispatch::stored_command::Command {
                source,
                kind: crate::skirmish::ai_dispatch::stored_command::Kind::AttackArea(
                    points.clone(),
                ),
            },
        ) || !self.native_ai_command_allowed(id)
            || self.catalog[self.entities[id].type_index].speed <= 0.0
            || self.attack_kind(id, "PROJECTILE")
        {
            return;
        }
        self.clear_ai_goal(id);
        self.set_last_command_source(id, source);
        self.set_order(id, Order::AttackArea);
        let next_scan =
            self.tick + u64::from(startup::random_between(&mut self.random, ENEMY_SCAN_RATE));
        self.entities[id].ai.command.attack_area = Some(State {
            area: AiArea {
                name: String::new(),
                points,
            },
            next_scan,
            target: None,
        });
        self.entities[id].ai.attack_context.source = match source {
            crate::skirmish::ai_goals::COMMAND_FROM_PLAYER => {
                crate::skirmish::builder_disarm::Source::Player
            }
            1 => crate::skirmish::builder_disarm::Source::Script,
            _ => crate::skirmish::builder_disarm::Source::Ai,
        };
    }

    pub(in crate::skirmish) fn update_attack_area(&mut self, id: usize) {
        let Some(mut state) = self.entities[id].ai.command.attack_area.take() else {
            return;
        };
        if self.tick >= state.next_scan {
            let projectile = self.catalog[self.entities[id].type_index]
                .kind_of
                .iter()
                .any(|kind| kind == "PROJECTILE");
            if self.native_actor_out_of_ammo(id) && !projectile {
                self.set_order(id, Order::Idle);
                return;
            }
            state.next_scan = self.tick + u64::from(ENEMY_SCAN_RATE);
            state.target = self.prioritized_target(id, ENEMY_SEARCH_RANGE, |target| {
                self.enemy(id, target)
                    && self.building_target_allowed(id, target)
                    && crate::skirmish::opponent::map::inside(
                        &state.area,
                        self.entities[target].position,
                    )
            });
            if state.target.is_none() {
                self.set_order(id, Order::Idle);
                return;
            }
        }
        if let Some(target) = state.target
            && !self.update_attack(id, target)
        {
            state.target = None;
        }
        self.entities[id].ai.command.attack_area = Some(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skirmish::{Kind, OpponentDifficulty, WeaponTemplateSet};

    #[test]
    fn attack_area_rejects_unarmed_structures_for_humans_but_accepts_them_for_computers() {
        for computer in [false, true] {
            let mut game = crate::skirmish::tests::game();
            game.slots[0].difficulty = computer.then_some(OpponentDifficulty::Easy);
            let tank = game.type_for(0, Kind::Tank).unwrap();
            let structure = game.type_for(1, Kind::CommandCenter).unwrap();
            game.catalog[structure].weapon_set_rules.replacements = vec![WeaponTemplateSet {
                flags: 0,
                weapons: [None; 3],
                share_lock: false,
            }];
            let actor = game.spawn(tank, 0, [400.0, 300.0], true);
            let target = game.spawn(structure, 1, [440.0, 300.0], true);
            game.update_ground_contacts();
            game.update_visibility();
            assert!(game.attack_kind(target, "STRUCTURE"));
            assert!(!game.object_can_attack(target));
            assert!(
                game.enemy(actor, target),
                "ordinary weapon eligibility must pass"
            );
            game.attack_area(
                actor,
                &[
                    [425.0, 280.0],
                    [460.0, 280.0],
                    [460.0, 340.0],
                    [425.0, 340.0],
                ],
            )
            .unwrap();
            game.entities[actor]
                .ai
                .command
                .attack_area
                .as_mut()
                .unwrap()
                .next_scan = game.tick;
            game.update_attack_area(actor);
            let retained = game.entities[actor].ai.command.attack_area.as_ref();
            if computer {
                assert_eq!(retained.and_then(|state| state.target), Some(target));
            } else {
                assert!(retained.is_none());
                assert!(matches!(game.entities[actor].ai.order, Order::Idle));
            }
        }
    }
}
