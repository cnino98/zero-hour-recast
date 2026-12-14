//! `ScriptEngine` attack sets and `AI::findClosestEnemy` priority/distance ordering.
use super::{AiCall, State};
use crate::skirmish::{Skirmish, movement::distance_squared};
use std::{cmp::Ordering, collections::BTreeMap};

#[derive(serde::Serialize, serde::Deserialize)]
pub(in crate::skirmish) struct AttackPriority {
    name: String,
    default: i32,
    types: BTreeMap<String, i32>,
}

pub(super) fn action(game: &mut Skirmish, state: &State, call: &AiCall) -> Option<()> {
    let parameters = &call.parameters;
    let name = &parameters.first()?.text;
    match call.name.as_str() {
        "SET_DEFAULT_ATTACK_PRIORITY" => {
            let value = parameters.get(1)?.integer;
            let index = definition(game, name);
            game.attack_priorities[index].default = value;
        }
        "SET_ATTACK_PRIORITY_THING" => {
            let target = &parameters.get(1)?.text;
            let priority = parameters.get(2)?.integer;
            let names = state
                .object_lists
                .get(target)
                .map_or_else(|| vec![target.clone()], Clone::clone);
            for target in names {
                if game.catalog.iter().any(|unit| unit.name == target) {
                    let index = definition(game, name);
                    game.attack_priorities[index].types.insert(target, priority);
                }
            }
        }
        _ => return None,
    }
    Some(())
}

fn definition(game: &mut Skirmish, name: &str) -> usize {
    if let Some(index) = find(game, name) {
        return index;
    }
    let index = game.attack_priorities.len();
    game.attack_priorities.push(AttackPriority {
        name: name.to_owned(),
        default: 1,
        types: BTreeMap::new(),
    });
    index
}

pub(super) fn find(game: &Skirmish, name: &str) -> Option<usize> {
    game.attack_priorities
        .iter()
        .position(|set| set.name == name)
}

impl Skirmish {
    pub(in crate::skirmish) fn prioritized_target(
        &self,
        id: usize,
        range: f32,
        eligible: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        let origin = self.entities[id].position;
        let info = self.entities[id]
            .ai
            .attack_priority
            .and_then(|index| self.attack_priorities.get(index));
        if info.is_none_or(|info| info.name.is_empty()) {
            let mut best = None;
            let mut closest = range * range;
            let mut accepted_ring = None;
            // FASTER_GCO finishes the first accepting outward ring. Its strict
            // squared-distance predicate retains the first equal-distance COI.
            for (ring, target) in self.partition.outward_range_rings(origin, range) {
                if accepted_ring.is_some_and(|accepted| ring > accepted) {
                    break;
                }
                if target == id {
                    continue;
                }
                let squared = self.priority_distance_squared(id, target);
                if squared < closest && eligible(target) {
                    closest = squared;
                    best = Some(target);
                    accepted_ring = Some(ring);
                }
            }
            return best;
        }
        let info = info.expect("named native attack priority");
        let mut candidates: Vec<_> = self
            .partition
            .outward_range_rings(origin, range)
            .into_iter()
            .filter(|(_, target)| *target != id)
            .map(|(_, target)| (target, self.priority_distance_squared(id, target)))
            .filter(|(target, squared)| *squared < range * range && eligible(*target))
            .collect();
        // SimpleObjectIterator prepends, then stable near-to-far merge-sorts.
        candidates.reverse();
        candidates.sort_by(|left, right| left.1.total_cmp(&right.1));
        let modifier = self.opponent_rules.as_ref()?.attack_priority_distance;
        let mut best = None;
        let mut effective = 0.0_f64;
        let mut actual = 0;
        for (target, squared) in candidates {
            let distance = squared.sqrt();
            let mut priority = info
                .types
                .get(&self.catalog[self.entities[target].type_index].name)
                .copied()
                .unwrap_or(info.default);
            if priority == 0 {
                continue;
            }
            for &rider in self.passengers(target) {
                priority = priority.max(
                    info.types
                        .get(&self.catalog[self.entities[rider].type_index].name)
                        .copied()
                        .unwrap_or(info.default),
                );
            }
            // The source truncates the positive distance ratio to Int. f64
            // retains both that integer and the i32 subtraction exactly here.
            let adjusted =
                (f64::from(priority) - f64::from((distance / modifier).trunc())).max(1.0);
            if adjusted.total_cmp(&effective) == Ordering::Greater
                || (adjusted.total_cmp(&effective) == Ordering::Equal && priority > actual)
            {
                best = Some(target);
                effective = adjusted;
                actual = priority;
            }
        }
        best
    }
}

impl Skirmish {
    // PartitionManager::distCalcProc_BoundaryAndBoundary_2D computes the
    // shrunken squared distance before the priority consumer takes its sqrt.
    fn priority_distance_squared(&self, source: usize, target: usize) -> f32 {
        let squared = distance_squared(
            self.entities[source].position,
            self.entities[target].position,
        );
        let radius = self.object_radius(source) + self.object_radius(target);
        if radius > 0.0 {
            let distance = squared.sqrt() - radius;
            if distance <= 0.0 {
                0.0
            } else {
                distance * distance
            }
        } else {
            squared
        }
    }

    pub(in crate::skirmish) fn native_default_attack_priority(&self, info: Option<usize>) -> bool {
        info.is_none_or(|index| self.attack_priorities[index].name.is_empty())
    }

    pub(in crate::skirmish) fn native_attack_priority(
        &self,
        info: Option<usize>,
        target: usize,
    ) -> i32 {
        let info = &self.attack_priorities[info.expect("native attack priority pointer")];
        info.types
            .get(&self.catalog[self.entities[target].type_index].name)
            .copied()
            .unwrap_or(info.default)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skirmish::Kind;
    use std::sync::Arc;

    #[test]
    fn nearest_target_ties_follow_live_coi_order_and_named_iterator_prepend() {
        let mut game = crate::skirmish::tests::game();
        let tank = game.type_for(1, Kind::Tank).unwrap();
        let actor = game.spawn(tank, 1, [400.0, 500.0], true);
        let older = game.spawn(tank, 0, [440.0, 500.0], true);
        let newer = game.spawn(tank, 0, [440.0, 500.0], true);
        game.update_ground_contacts();
        assert_eq!(
            game.prioritized_target(actor, 100.0, |target| [newer, older].contains(&target)),
            Some(older)
        );
        // Native dirty processing removes/reinserts COIs when the real transform changes.
        game.set_object_position(newer, [440.0, 501.0, 0.0]);
        game.update_ground_contacts();
        game.set_object_position(newer, [440.0, 500.0, 0.0]);
        game.update_ground_contacts();
        assert_eq!(
            game.prioritized_target(actor, 100.0, |target| [older, newer].contains(&target)),
            Some(newer)
        );
        // No source object may be acquired at exactly maxDist after both5-unit radii.
        assert!(
            game.prioritized_target(actor, 30.0, |target| {
                assert!(
                    ![older, newer].contains(&target),
                    "source distance gate must precede filters"
                );
                false
            })
            .is_none()
        );
        let priority = definition(&mut game, "EqualPriority");
        game.entities[actor].ai.attack_priority = Some(priority);
        game.opponent_rules = Some(Arc::new(super::super::tests::rules(Vec::new())));
        assert_eq!(
            game.prioritized_target(actor, 100.0, |target| [newer, older].contains(&target)),
            Some(older)
        );
        assert!(
            game.prioritized_target(actor, 30.0, |target| {
                assert!(
                    ![older, newer].contains(&target),
                    "source distance gate must precede filters"
                );
                false
            })
            .is_none()
        );
    }
}
