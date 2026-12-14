use super::{AiArea, OpponentRules, State};
use crate::skirmish::{Skirmish, ai_goals::COMMAND_FROM_SCRIPT, movement::distance_squared};

#[cfg(test)]
mod lifecycle_tests;

pub(super) fn area<'a>(rules: &'a OpponentRules, state: &State, name: &str) -> Option<&'a AiArea> {
    // ScriptEngine::getQualifiedTriggerAreaByName uses the multiplayer start index.
    let qualified = match name {
        "[Skirmish]MyInnerPerimeter" => format!("InnerPerimeter{}", state.start + 1),
        "[Skirmish]MyOuterPerimeter" => format!("OuterPerimeter{}", state.start + 1),
        "[Skirmish]EnemyInnerPerimeter" => format!("InnerPerimeter{}", state.enemy_start + 1),
        "[Skirmish]EnemyOuterPerimeter" => format!("OuterPerimeter{}", state.enemy_start + 1),
        _ => name.to_owned(),
    };
    rules.map.areas.iter().find(|area| area.name == qualified)
}
pub(in crate::skirmish) fn inside(area: &AiArea, point: [f32; 2]) -> bool {
    // PolygonTrigger::pointInTrigger tests the object's integer XY location.
    let point = [point[0].trunc(), point[1].trunc()];
    let mut result = false;
    for (index, &left) in area.points.iter().enumerate() {
        let right = area.points[(index + 1) % area.points.len()];
        if (left[1] - right[1]).abs() < f32::EPSILON
            || (left[1] < point[1] && right[1] < point[1])
            || (left[1] >= point[1] && right[1] >= point[1])
            || (left[0] < point[0] && right[0] < point[0])
        {
            continue;
        }
        let product = (right[0] - left[0]) * (point[1] - left[1]);
        if left[0] + product / (right[1] - left[1]) >= point[0] {
            result = !result;
        }
    }
    result
}

pub(in crate::skirmish) fn bounds(area: &AiArea) -> ([f32; 2], f32) {
    let mut low = [8_388_592.0_f32; 2];
    let mut high = [-8_388_592.0_f32; 2];
    for point in &area.points {
        for axis in 0..2 {
            low[axis] = low[axis].min(point[axis]);
            high[axis] = high[axis].max(point[axis]);
        }
    }
    let sum_x = low[0] + high[0];
    let sum_y = low[1] + high[1];
    let center = [sum_x / 2.0, sum_y / 2.0];
    let half_width = (high[0] - low[0]) / 2.0;
    // PolygonTrigger::updateBounds uses a sum for halfHeight, including in the
    // pinned fixed source. Preserve that arithmetic instead of fixing the name.
    let half_height = center[1];
    let height_squared = half_height * half_height;
    (center, (height_squared + half_width * half_width).sqrt())
}

#[derive(serde::Serialize, serde::Deserialize)]
struct TriggerObservation {
    position: [f32; 2],
    exists: bool,
    entered_frame: u64,
    areas: Vec<TriggerInfo>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct TriggerInfo {
    area: usize,
    inside: bool,
    entered: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(in crate::skirmish) struct TriggerState {
    objects: Vec<Option<TriggerObservation>>,
    pub(in crate::skirmish) changed_at: u64,
    pub(super) object_count_changed_at: u64,
    pub(super) entered_teams: std::collections::BTreeSet<usize>,
}

impl TriggerState {
    pub(in crate::skirmish) const fn new() -> Self {
        Self {
            objects: Vec::new(),
            changed_at: 0,
            object_count_changed_at: 0,
            entered_teams: std::collections::BTreeSet::new(),
        }
    }

    pub(super) fn inside(&self, id: usize, area: usize) -> bool {
        self.objects
            .get(id)
            .and_then(Option::as_ref)
            .is_some_and(|object| {
                object
                    .areas
                    .iter()
                    .any(|info| info.area == area && info.inside)
            })
    }

    pub(super) fn entered(&self, id: usize, area: usize, now: u64) -> bool {
        self.objects
            .get(id)
            .and_then(Option::as_ref)
            .is_some_and(|object| {
                (object.entered_frame == now || object.entered_frame == now.wrapping_sub(1))
                    && object
                        .areas
                        .iter()
                        .any(|info| info.area == area && info.entered)
            })
    }
}

impl Skirmish {
    // ScriptEngine::notifyOfObjectCreationOrDestruction stores the frame, so
    // repeated lifecycle events in one frame deliberately share the same stamp.
    pub(in crate::skirmish) const fn notify_script_object_count_changed(&mut self) {
        self.trigger_state.object_count_changed_at = self.tick;
    }

    // Object.cpp2630: exact integer-coordinate event history, including the
    // pinned old-position exit test and updateTriggerAreaFlags index behavior.
    pub(in crate::skirmish) fn observe_guard_triggers(&mut self, id: usize) {
        let Some(rules) = &self.opponent_rules else {
            return;
        };
        if self.attack_kind(id, "PROJECTILE") || self.attack_kind(id, "INERT") {
            return;
        }
        let actor = &self.entities[id];
        let position = actor.position.map(|value| {
            let integer = value.trunc();
            if integer == 0.0 { 0.0 } else { integer }
        });
        let exists = actor.exists();
        self.trigger_state
            .objects
            .resize_with(self.entities.len(), || None);
        let created = self.trigger_state.objects[id].is_none();
        let object = self.trigger_state.objects[id].get_or_insert_with(|| TriggerObservation {
            position: [0.0; 2],
            exists,
            entered_frame: 0,
            areas: Vec::new(),
        });
        if created || exists != object.exists {
            self.trigger_state.changed_at = self.tick;
            object.exists = exists;
        }
        if !exists || object.position.map(f32::to_bits) == position.map(f32::to_bits) {
            return;
        }
        if object.entered_frame != 0 && object.entered_frame != self.tick {
            let mut destination = 0;
            for source in 0..object.areas.len() {
                // Native tests destination, not source, before compacting.
                if !object.areas[destination].inside {
                    continue;
                }
                object.areas[destination] = TriggerInfo {
                    area: object.areas[source].area,
                    inside: object.areas[source].inside,
                    entered: false,
                };
                destination += 1;
            }
            object.areas.truncate(destination);
        }
        let mut changed = false;
        for info in &mut object.areas {
            if !inside(&rules.map.areas[info.area], object.position) {
                info.inside = false;
                changed = true;
            }
        }
        object.position = position;
        for (area, region) in rules.map.areas.iter().enumerate() {
            if object.areas.len() < 5
                && !object.areas.iter().any(|info| info.area == area)
                && inside(region, position)
            {
                object.areas.push(TriggerInfo {
                    area,
                    inside: true,
                    entered: true,
                });
                changed = true;
            }
        }
        if changed {
            object.entered_frame = self.tick;
            self.trigger_state.changed_at = self.tick;
            if let Some(team) = self.team_membership.team_of(id) {
                self.trigger_state.entered_teams.insert(team);
            }
        }
    }
}
pub(super) fn nearest(
    game: &Skirmish,
    rules: &OpponentRules,
    state: &State,
    team: usize,
    label: &str,
) -> Option<usize> {
    let native = state.teams[team].native_instance?;
    let mut position = [0.0; 2];
    let mut count = 0_u16;
    for &id in game.team_membership.team_objects(native) {
        position[0] += game.entities[id].position[0];
        position[1] += game.entities[id].position[1];
        count = count.checked_add(1)?;
    }
    if count == 0 {
        return None;
    }
    position[0] /= f32::from(count);
    position[1] /= f32::from(count);
    let label = format!("{label}{}", state.enemy_start + 1);
    rules
        .map
        .waypoints
        .iter()
        .enumerate()
        .filter(|(_, way)| {
            way.labels
                .iter()
                .any(|name| name.eq_ignore_ascii_case(&label))
        })
        .min_by(|(_, a), (_, b)| {
            distance_squared(a.position, position)
                .total_cmp(&distance_squared(b.position, position))
        })
        .map(|(index, _)| index)
}
pub(super) fn begin(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &mut State,
    team: usize,
    label: &str,
    follow_as_team: Option<bool>,
) {
    let Some(native) = state.teams[team].native_instance else {
        return;
    };
    let members = game.team_membership.team_objects(native).to_vec();
    let first_member = members.first().copied();
    let members = game.materialize_native_group(&members);
    let Some(current) = nearest(game, rules, state, team, label) else {
        return;
    };
    if let Some(as_team) = follow_as_team {
        if let Some(first) = first_member {
            super::bridge_repair::preflight(game, rules, state, first, current);
        }
        let Some(rules) = game.opponent_rules.clone() else {
            return;
        };
        for id in members {
            if game.entities[id].ai.registration.is_some() {
                game.native_follow_waypoint_from(id, &rules, current, as_team, COMMAND_FROM_SCRIPT);
            }
        }
    } else {
        let [x, y] = rules.map.waypoints[current].position;
        let _ = game.move_group_world(
            &members,
            [x, y, game.ground_height([x, y])],
            false,
            COMMAND_FROM_SCRIPT,
        );
    }
}
