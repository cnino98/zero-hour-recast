//! RailroadGuideAIUpdate.cpp, SH 2bfaea60; native first-link track and conductor clocks.
// RailroadGuideAIUpdate sounds the station whistle with one-quarter wait remaining.
const STATION_WHISTLE_REMAINING_DIVISOR: u32 = 4;

// RailroadGuideAIUpdate collision vertical-velocity randomization.
const COLLISION_MIN_UPWARD_SPEED: f32 = 0.05;
const COLLISION_UPWARD_SPEED_DIVISOR: f32 = 10.0;

// RailroadGuideAIUpdate constructor's invalid waypoint handle.
const INVALID_WAYPOINT_HANDLE: i32 = 0xfa_cade;
use crate::skirmish::{AiWaypoint, Skirmish, object_sounds::Action};
use num_traits::ToPrimitive;
use std::sync::Arc;
#[cfg(test)]
mod tests;

#[derive(serde::Serialize)]
pub struct Rules {
    pub locomotive: bool,
    pub path_prefix: String,
    pub crash_template: String,
    pub carriages: Vec<String>,
    pub boarding_speed: f32,
    pub kill_speed: f32,
    pub speed_max: f32,
    pub acceleration: f32,
    pub braking: f32,
    pub friction: f32,
    pub station_frames: u32,
    pub running_sound: String,
    pub clack_sound: String,
    pub whistle_sound: String,
    pub big_impact_sound: String,
    pub small_impact_sound: String,
    pub meaty_impact_sound: String,
}

const LOADED: u16 = 1;
const HITCHED: u16 = 2;
const LEAD: u16 = 4;
const HELD: u16 = 8;
const WAITING: u16 = 16;
const END: u16 = 32;
const TUNNEL: u16 = 64;
const DISEMBARK: u16 = 128;
const RUNNING: u16 = 256;
const WALL: u16 = 512;
const OVER_WATER: u16 = 1024;
const STATION: u16 = 1;
const PING_PONG: u16 = 2;

#[derive(serde::Serialize, serde::Deserialize)]
struct Point {
    waypoint: i32,
    id: i32,
    position: [f32; 3],
    distance: f32,
    flags: u16,
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Track {
    points: Vec<Point>,
    length: f32,
    looping: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Conductor {
    Accelerate,
    Brakes,
    Wait,
    Coast,
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Pull {
    speed: f32,
    direction: f32,
    recent_special: i32,
    hitch: [f32; 3],
    distance: f32,
}
impl Pull {
    const fn new() -> Self {
        Self {
            speed: 0.0,
            direction: 1.0,
            recent_special: INVALID_WAYPOINT_HANDLE,
            hitch: [0.0; 3],
            distance: 0.0,
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct State {
    track: Option<Arc<Track>>,
    trailer: Option<usize>,
    unpulled: u8,
    conductor: Conductor,
    pull: Pull,
    own: Pull,
    current_point: i32,
    wait: i32,
    clack_volume: Option<f32>,
    flags: u16,
}
impl State {
    const fn has(&self, flag: u16) -> bool {
        self.flags & flag != 0
    }
    const fn set(&mut self, flag: u16, value: bool) {
        if value {
            self.flags |= flag;
        } else {
            self.flags &= !flag;
        }
    }
    pub(in crate::skirmish) const fn new(rules: &Rules) -> Self {
        Self {
            track: None,
            trailer: None,
            unpulled: 0,
            conductor: if rules.locomotive {
                Conductor::Accelerate
            } else {
                Conductor::Coast
            },
            pull: Pull::new(),
            own: Pull::new(),
            current_point: INVALID_WAYPOINT_HANDLE,
            wait: 0,
            clack_volume: None,
            flags: WAITING | if rules.locomotive { LEAD } else { 0 },
        }
    }
}

fn track(
    waypoints: &[AiWaypoint],
    position: [f32; 3],
    height: impl Fn([f32; 2]) -> f32,
) -> Option<Track> {
    let mut closest = 99_999.9;
    let mut anchor = None;
    for (index, waypoint) in waypoints.iter().enumerate() {
        let delta = [
            position[0] - waypoint.position[0],
            position[1] - waypoint.position[1],
            position[2] - height(waypoint.position),
        ];
        let distance = length(delta);
        if closest > distance {
            closest = distance;
            anchor = Some(index);
        }
    }
    let anchor = anchor?;
    let mut cursor = anchor;
    let mut result = Track {
        points: Vec::new(),
        length: 0.0,
        looping: false,
    };
    loop {
        let waypoint = &waypoints[cursor];
        let position = [
            waypoint.position[0],
            waypoint.position[1],
            height(waypoint.position),
        ];
        if let Some(previous) = result.points.last() {
            let delta =
                std::array::from_fn::<_, 3, _>(|axis| position[axis] - previous.position[axis]);
            result.length += length(delta);
        }
        let previous = result.points.last().and_then(|point| {
            waypoints
                .iter()
                .find(|waypoint| waypoint.id == point.waypoint)
        });
        let mut flags = 0;
        if waypoint.name.ends_with("Tunnel") {
            flags |= TUNNEL;
        }
        if waypoint.name.ends_with("Station") {
            flags |= STATION;
        }
        if previous.unwrap_or(waypoint).name.ends_with("Disembark") {
            flags |= DISEMBARK;
        }
        if previous.is_some_and(|waypoint| waypoint.name.ends_with("PingPong")) {
            flags |= PING_PONG;
        }
        result.points.push(Point {
            waypoint: waypoint.id,
            id: previous.map_or(waypoint.id, |point| point.id),
            position,
            distance: result.length,
            flags,
        });
        if cursor == anchor && result.points.len() > 1 {
            result.looping = true;
            break;
        }
        let Some(next) = waypoint
            .links
            .first()
            .and_then(|id| waypoints.iter().position(|waypoint| waypoint.id == *id))
        else {
            break;
        };
        // Malformed custom tracks cannot run the native infinite traversal.
        if next != anchor
            && result
                .points
                .iter()
                .any(|point| point.waypoint == waypoints[next].id)
        {
            return None;
        }
        cursor = next;
    }
    Some(result)
}

fn position(track: &Track, distance: f32) -> ([f32; 3], Option<usize>) {
    let mut distance = distance;
    if track.looping && track.length > 0.0 {
        while distance.partial_cmp(&0.0) == Some(std::cmp::Ordering::Less) {
            distance += track.length;
        }
        while distance.partial_cmp(&track.length) == Some(std::cmp::Ordering::Greater) {
            distance -= track.length;
        }
    } else {
        distance = distance.clamp(0.0, track.length);
    }
    let mut result = [0.0; 3];
    for (index, point) in track.points.iter().enumerate() {
        if point.distance >= distance {
            continue;
        }
        if let Some(next) = track
            .points
            .get(index + 1)
            .filter(|next| next.distance > distance)
        {
            let delta =
                std::array::from_fn::<_, 3, _>(|axis| next.position[axis] - point.position[axis]);
            let length = length(delta);
            let difference = distance - point.distance;
            return (
                std::array::from_fn(|axis| {
                    let normalized = if length == 0.0 {
                        delta[axis]
                    } else {
                        delta[axis] / length
                    };
                    point.position[axis] + normalized * difference
                }),
                Some(index),
            );
        }
        result = point.position;
    }
    (result, None)
}

impl Skirmish {
    pub(in crate::skirmish) fn update_railroad(&mut self, id: usize) -> i32 {
        let Some(mut state) = self.entities[id].railroad.take() else {
            return 1;
        };
        let old_wall = state.has(WALL);
        let rules = self.catalog[self.entities[id].type_index]
            .railroad
            .as_ref()
            .expect("railroad rules")
            .clone();
        if !state.has(LOADED) && rules.locomotive {
            state.track = self
                .opponent_rules
                .as_ref()
                .and_then(|rules| {
                    track(&rules.map.waypoints, self.object_position(id), |point| {
                        self.ground_height(point)
                    })
                })
                .map(Arc::new);
            state.set(LOADED, true);
            if let Some(track) = &state.track {
                state.trailer = self.create_railroad_carriages(id, track, &rules.carriages);
            }
        }
        let Some(track) = state.track.clone() else {
            self.entities[id].railroad = Some(state);
            return 1;
        };
        if rules.locomotive {
            self.update_railroad_conductor(id, &mut state, &rules);
        }
        if state.unpulled > 2 {
            state.set(LEAD, true);
        }
        if state.has(LEAD) {
            if state.conductor == Conductor::Coast {
                state.pull.speed *= rules.friction;
            }
            let running = rules.locomotive && state.conductor == Conductor::Accelerate;
            if running != state.has(RUNNING) {
                self.object_sound(
                    id,
                    rules.running_sound.clone(),
                    if running {
                        Action::PlayLoop(0)
                    } else {
                        Action::StopLoop(0)
                    },
                );
                state.set(RUNNING, running);
            }
            state.pull.distance += state.pull.speed;
            if track.looping && track.length > 0.0 {
                while state.pull.distance.partial_cmp(&track.length)
                    == Some(std::cmp::Ordering::Greater)
                {
                    state.pull.distance -= track.length;
                }
                while state.pull.distance.partial_cmp(&0.0) == Some(std::cmp::Ordering::Less) {
                    state.pull.distance += track.length;
                }
            }
            state.pull.hitch = position(&track, state.pull.distance).0;
            if !track.looping && state.pull.distance >= track.length {
                state.set(END, true);
            }
            self.pull_railroad_carriage(id, &mut state, &rules);
        } else if state.unpulled <= 2 {
            state.unpulled += 1;
        }
        state.set(
            OVER_WATER,
            self.object_position(id)[2] < self.ground_height(self.entities[id].position) - 3.0,
        );
        if !track.looping {
            self.set_drawable_hidden(id, state.has(WAITING) || state.has(END));
        }
        let wall_changed = state.has(WALL) != old_wall;
        self.entities[id].railroad = Some(state);
        if wall_changed {
            self.restore_object_obstacle(id);
        }
        1
    }

    fn update_railroad_conductor(&mut self, id: usize, state: &mut State, rules: &Rules) {
        match state.conductor {
            Conductor::Brakes => {
                state.pull.speed *= rules.braking;
                if state.pull.speed.abs() < 0.1 {
                    state.pull.speed = 0.0;
                    state.wait = i32::from_ne_bytes(rules.station_frames.to_ne_bytes());
                    state.conductor = Conductor::Wait;
                    state.set(WALL, true);
                    self.railroad_wall_chain(state.trailer, true);
                    if state.has(DISEMBARK) {
                        self.railroad_disembark(id, state.trailer);
                        state.set(DISEMBARK, false);
                    }
                }
            }
            Conductor::Wait => {
                state.wait = state.wait.wrapping_sub(1);
                if state.wait <= 0 && !state.has(HELD) {
                    state.conductor = Conductor::Accelerate;
                    state.pull.speed = 0.05 * state.pull.direction;
                    state.set(WALL, false);
                    self.railroad_wall_chain(state.trailer, false);
                } else if state.wait
                    == i32::from_ne_bytes(
                        (rules.station_frames / STATION_WHISTLE_REMAINING_DIVISOR).to_ne_bytes(),
                    )
                {
                    self.object_sound(id, rules.whistle_sound.clone(), Action::Play);
                }
            }
            Conductor::Accelerate => {
                let push = 0.02 * state.pull.direction;
                state.pull.speed += push;
                state.pull.speed *= rules.acceleration;
                state.pull.speed = state.pull.speed.clamp(-rules.speed_max, rules.speed_max);
            }
            Conductor::Coast => {}
        }
    }

    pub(in crate::skirmish) fn railroad_collision(
        &mut self,
        id: usize,
        other: usize,
        location: [f32; 3],
    ) {
        let Some(state) = &self.entities[id].railroad else {
            return;
        };
        if state.has(WAITING) || state.has(END) {
            return;
        }
        let rules = self.catalog[self.entities[id].type_index]
            .railroad
            .as_ref()
            .expect("railroad rules")
            .clone();
        let lead = state.has(LEAD);
        // RailroadBehavior::isRailroad identifies active ends, not every car.
        if self.entities[other].railroad.as_ref().is_some_and(|other| {
            other.track.is_some()
                && !other.has(WAITING | END)
                && (other.has(LEAD) || other.trailer.is_none())
        }) {
            if rules.locomotive {
                self.kill_object(other, crate::skirmish::DeathType::Normal);
            } else if lead {
                self.kill_object(other, crate::skirmish::DeathType::Normal);
                self.kill_object(id, crate::skirmish::DeathType::Normal);
            }
            return;
        }
        if self.attack_kind(other, "STRUCTURE") {
            if [
                "FS_POWER",
                "FS_FACTORY",
                "FS_BASE_DEFENSE",
                "FS_TECHNOLOGY",
                "REBUILD_HOLE",
            ]
            .iter()
            .any(|kind| self.attack_kind(other, kind))
            {
                self.railroad_impact(id, other, self.object_position(other), &rules);
                self.kill_object(other, crate::skirmish::DeathType::Normal);
                return;
            }
            if !self.catalog[self.entities[other].type_index]
                .demo_trap
                .is_empty()
            {
                if self.entities[other].complete() {
                    self.kill_object(id, crate::skirmish::DeathType::Normal);
                }
                self.railroad_impact(id, other, self.object_position(other), &rules);
                self.kill_object(other, crate::skirmish::DeathType::Normal);
                return;
            }
        }
        self.railroad_unit_collision(id, other, location, &rules);
    }

    fn railroad_unit_collision(
        &mut self,
        id: usize,
        other: usize,
        location: [f32; 3],
        rules: &Rules,
    ) {
        let state = self.entities[id]
            .railroad
            .as_ref()
            .expect("colliding train state");
        let conductor = state.conductor;
        let speed = state.own.speed;
        if self.object_physics_mass(other).is_none() {
            return;
        }
        if conductor == Conductor::Wait
            && speed < rules.boarding_speed
            && matches!(self.entities[other].ai.order, crate::skirmish::Order::Enter(target) if target == id)
        {
            return;
        }
        if self.entities[other].contained_by() == Some(id) {
            return;
        }
        let infantry = self.attack_kind(other, "INFANTRY");
        let train_position = self.object_position(id);
        let victim_position = self.object_position(other);
        self.object_sound(id, rules.whistle_sound.clone(), Action::Play);
        let mut delta =
            std::array::from_fn::<_, 3, _>(|axis| victim_position[axis] - train_position[axis]);
        let distance = length(delta);
        let overlap = (self.catalog[self.entities[id].type_index].geometry.major
            + self.catalog[self.entities[other].type_index].geometry.major
            - distance)
            + 1.0;
        normalize(&mut delta);
        if !infantry {
            self.set_object_position(
                other,
                std::array::from_fn(|axis| {
                    let push = delta[axis] * (overlap / 4.0);
                    victim_position[axis] + push
                }),
            );
        }
        if conductor == Conductor::Wait
            || (conductor == Conductor::Coast && speed < rules.boarding_speed)
            || !rules.locomotive
        {
            return;
        }
        // TheirLoc is a pointer to the object's position in the source, so it
        // observes the displacement performed above before this second delta.
        let victim_position = self.object_position(other);
        delta = std::array::from_fn(|axis| victim_position[axis] - train_position[axis]);
        normalize(&mut delta);
        let direction = [
            self.entities[id].facing.cos(),
            self.entities[id].facing.sin(),
        ];
        let products = [delta[0] * direction[0], delta[1] * direction[1]];
        let dot = products[0] + products[1];
        if self.entities[other].is_effectively_dead() {
            delta = delta.map(|value| value * (speed * 0.66).min(0.3));
        } else {
            delta = delta.map(|value| value * (speed * 0.66).min(1.4));
            if speed >= rules.kill_speed {
                self.kill_object(other, crate::skirmish::DeathType::Normal);
                let pitch = crate::skirmish::startup::random_real(&mut self.random, -0.03, 0.03);
                self.entities[other].set_physics_pitch_rate(pitch);
                let roll = crate::skirmish::startup::random_real(&mut self.random, -0.03, 0.03);
                self.entities[other].set_physics_roll_rate(roll);
            } else {
                self.railroad_impact(id, other, location, rules);
                self.apply_weapon_hit(
                    other,
                    id,
                    speed * 10.0,
                    crate::skirmish::DamageType::Crush,
                    crate::skirmish::DeathType::Crushed,
                );
            }
        }
        let mut heft = self.object_position(other);
        heft[2] = heft[2].max(self.ground_height([heft[0], heft[1]]) + 2.0);
        self.set_object_position(other, heft);
        delta[2] = crate::skirmish::startup::random_real(
            &mut self.random,
            COLLISION_MIN_UPWARD_SPEED,
            speed / COLLISION_UPWARD_SPEED_DIVISOR,
        );
        delta = delta.map(|value| value * dot);
        if !(infantry && length(self.entities[other].physics_velocity()) > 5.0) {
            self.entities[other].add_physics_velocity(delta);
        }
        self.entities[other].set_physics_allow_fall(true);
        self.entities[other].set_physics_bouncing(true);
        self.entities[other].set_physics_airborne_friction(true);
        normalize(&mut delta);
        let cross = [direction[1] * delta[0], direction[0] * delta[1]];
        let deviation = cross[0] - cross[1];
        if dot > 0.0 {
            self.entities[other].set_physics_yaw_rate(deviation * -0.06 * speed);
        }
    }

    fn railroad_impact(&mut self, id: usize, other: usize, position: [f32; 3], rules: &Rules) {
        let mass = self.object_physics_mass(other);
        let sound = if mass.is_some() {
            self.entities[other]
                .physics_bounce_sound()
                .unwrap_or_default()
                .to_owned()
        } else if self.attack_kind(other, "INFANTRY") {
            rules.meaty_impact_sound.clone()
        } else if self.attack_kind(other, "HUGE_VEHICLE") || self.attack_kind(other, "STRUCTURE") {
            rules.big_impact_sound.clone()
        } else if self.attack_kind(other, "VEHICLE") {
            rules.small_impact_sound.clone()
        } else {
            String::new()
        };
        if sound.is_empty() {
            return;
        }
        let (velocity, mass, position) = mass.map_or((0.25, 50.0, position), |mass| {
            let velocity_sum = 0.25 + length(self.entities[other].physics_velocity()).abs();
            let mass_sum = 50.0 + mass.abs();
            (
                (velocity_sum / 2.0).clamp(0.0, 0.25),
                (mass_sum / 2.0).clamp(0.0, 50.0),
                self.object_position(other),
            )
        });
        let volume = impact_volume(velocity, 0.25) * impact_volume(mass, 50.0);
        self.railroad_sound(id, sound, position, self.entities[other].owner, volume);
    }

    pub(in crate::skirmish) fn delete_railroad(&mut self, id: usize) {
        if let Some(rules) = &self.catalog[self.entities[id].type_index].railroad {
            self.object_sound(id, rules.running_sound.clone(), Action::StopLoop(0));
        }
    }

    fn create_railroad_carriages(
        &mut self,
        locomotive: usize,
        track: &Arc<Track>,
        names: &[String],
    ) -> Option<usize> {
        let owner = self.entities[locomotive].owner;
        let team = self.team_membership.team_of(locomotive);
        self.catalog
            .iter()
            .position(|unit| names.first().is_some_and(|name| unit.name == *name))?;
        if let Some(first) = self.nearby_railroad_carriage(locomotive) {
            self.attach_railroad_proximity(locomotive, first, track);
            return Some(first);
        }
        let mut first = None;
        let mut previous = locomotive;
        for name in names {
            let Some(kind) = self.catalog.iter().position(|unit| unit.name == *name) else {
                break;
            };
            let next = self.new_object_on_team(kind, owner, team);
            self.entities[next].producer = Some(locomotive);
            let Some(state) = &mut self.entities[next].railroad else {
                break;
            };
            state.track = Some(Arc::clone(track));
            state.set(HITCHED, true);
            if previous == locomotive {
                first = Some(next);
            } else {
                self.entities[previous]
                    .railroad
                    .as_mut()
                    .expect("previous carriage")
                    .trailer = Some(next);
            }
            previous = next;
        }
        first
    }

    fn nearby_railroad_carriage(&self, id: usize) -> Option<usize> {
        let actor = &self.entities[id];
        let radius = self.catalog[actor.type_index].geometry.major * 2.0;
        let offset = [actor.facing.cos() * radius, actor.facing.sin() * radius];
        let hitch = [actor.position[0] - offset[0], actor.position[1] - offset[1]];
        let mut best = radius * radius;
        let mut closest = None;
        let mut last_ring = f64::INFINITY;
        for (ring, other) in self.partition.outward_range_rings(hitch, radius) {
            if ring > last_ring {
                break;
            }
            if other == id
                || !self.entities[other].exists()
                || self.object_relationship(id, other) != 2
            {
                continue;
            }
            if self.entities[other]
                .railroad
                .as_ref()
                .is_none_or(|state| state.has(HITCHED))
            {
                continue;
            }
            let delta = [
                self.entities[other].position[0] - hitch[0],
                self.entities[other].position[1] - hitch[1],
            ];
            let squares = delta.map(|value| value * value);
            let distance = squares[0] + squares[1];
            if distance < best {
                best = distance;
                closest = Some(other);
                last_ring = ring;
            }
        }
        closest
    }

    fn attach_railroad_proximity(&mut self, puller: usize, id: usize, track: &Arc<Track>) {
        if self.catalog[self.entities[id].type_index]
            .railroad
            .as_ref()
            .expect("carriage rules")
            .locomotive
        {
            return;
        }
        self.entities[id].producer = Some(puller);
        let state = self.entities[id].railroad.as_mut().expect("carriage state");
        state.track = Some(Arc::clone(track));
        state.set(HITCHED, true);
        if let Some(next) = self.nearby_railroad_carriage(id) {
            self.entities[id]
                .railroad
                .as_mut()
                .expect("carriage state")
                .trailer = Some(next);
            self.attach_railroad_proximity(id, next, track);
        }
    }

    fn railroad_wall_chain(&mut self, mut next: Option<usize>, wall: bool) {
        while let Some(id) = next.filter(|id| self.entities[*id].exists()) {
            let Some(state) = &mut self.entities[id].railroad else {
                break;
            };
            state.set(WALL, wall);
            next = state.trailer;
            self.restore_object_obstacle(id);
        }
    }

    fn railroad_disembark(&mut self, id: usize, next: Option<usize>) {
        for rider in self.passengers(id).to_vec() {
            self.set_order(rider, crate::skirmish::Order::ExitContainer);
        }
        if let Some(next) = next.filter(|next| self.entities[*next].exists()) {
            self.railroad_disembark(
                next,
                self.entities[next]
                    .railroad
                    .as_ref()
                    .and_then(|state| state.trailer),
            );
        }
    }

    pub(in crate::skirmish) fn set_railroad_held(&mut self, id: usize, held: bool) {
        if let Some(state) = &mut self.entities[id].railroad {
            state.set(HELD, held);
        }
    }

    fn update_railroad_track_point(
        &mut self,
        id: usize,
        state: &mut State,
        rules: &Rules,
        point: &Point,
    ) {
        let edge = state.current_point != point.id;
        state.set(TUNNEL, point.flags & TUNNEL != 0);
        if rules.locomotive && edge {
            state.current_point = point.id;
            if point.flags & STATION != 0 {
                state.conductor = Conductor::Brakes;
                state.set(DISEMBARK, false);
            } else if point.flags & DISEMBARK != 0 {
                state.conductor = Conductor::Brakes;
                state.set(DISEMBARK, true);
            } else if point.flags & PING_PONG != 0 && state.pull.recent_special != point.id {
                state.pull.recent_special = point.id;
                state.pull.direction = -state.pull.direction;
                state.conductor = Conductor::Brakes;
                state.set(DISEMBARK, false);
            }
        }
        if state.conductor == Conductor::Brakes && state.has(RUNNING) {
            self.object_sound(id, rules.running_sound.clone(), Action::StopLoop(0));
            state.set(RUNNING, false);
        }
        if edge && !state.has(TUNNEL) {
            let index = self.presentation.object_sounds.len();
            self.object_sound(id, rules.clack_sound.clone(), Action::Play);
            if let Some(event) = self.presentation.object_sounds.get_mut(index) {
                event.volume = state.clack_volume;
            }
            state.clack_volume = Some(state.pull.speed / 10.0);
        }
    }

    fn pull_railroad_carriage(&mut self, id: usize, state: &mut State, rules: &Rules) {
        let track = Arc::clone(state.track.as_ref().expect("loaded track"));
        let radius = self.catalog[self.entities[id].type_index].geometry.major;
        let diameter = radius * 2.0;
        state.own.distance = state.pull.distance - diameter;
        state.own.speed = state.pull.speed;
        state.own.direction = state.pull.direction;
        let (rear, segment) = position(&track, state.own.distance);
        state.own.hitch = rear;
        state.set(WAITING, !track.looping && state.own.distance < 0.0);
        if !track.looping && state.own.distance >= track.length {
            state.set(END, true);
        }
        if let Some(segment) = segment {
            self.update_railroad_track_point(id, state, rules, &track.points[segment]);
        }
        let old = self.object_position(id);
        let angle = self.entities[id].facing;
        let offset = [angle.cos() * -radius, angle.sin() * -radius];
        let pivot = [old[0] + offset[0], old[1] + offset[1]];
        let facing = (state.pull.hitch[1] - pivot[1]).atan2(state.pull.hitch[0] - pivot[0]);
        let (matrix_position, basis) = self.object_transform(id);
        let previous_angle = basis[1][0].atan2(basis[0][0]);
        let relative = crate::skirmish::locomotor::normalize_angle(facing - previous_angle);
        let (position, basis) = carriage_transform(matrix_position, basis, pivot, rear, relative);
        self.set_object_transform(id, position, basis);
        if !state.has(TUNNEL) {
            let mut position = self.object_position(id);
            position[2] = self.ground_height(pivot);
            self.set_object_position(id, position);
        }
        if let Some(next) = state.trailer.filter(|next| {
            self.entities
                .get(*next)
                .is_some_and(crate::skirmish::Entity::exists)
        }) {
            if let Some(mut trailer) = self.entities[next].railroad.take() {
                trailer.unpulled = 0;
                trailer.pull = state.own;
                let rules = self.catalog[self.entities[next].type_index]
                    .railroad
                    .as_ref()
                    .expect("trailer rules")
                    .clone();
                self.pull_railroad_carriage(next, &mut trailer, &rules);
                trailer.set(
                    OVER_WATER,
                    self.object_position(next)[2]
                        < self.ground_height(self.entities[next].position) - 3.0,
                );
                if !track.looping {
                    self.set_drawable_hidden(next, trailer.has(WAITING) || trailer.has(END));
                }
                self.entities[next].railroad = Some(trailer);
            }
        } else {
            state.trailer = None;
            if state.has(END) {
                self.queue_update_destruction(id);
            }
        }
    }
}

impl crate::skirmish::Entity {
    #[must_use]
    pub fn railroad_wall(&self) -> bool {
        self.railroad.as_ref().is_some_and(|state| state.has(WALL))
    }
    #[must_use]
    pub fn railroad_over_water(&self) -> bool {
        self.railroad
            .as_ref()
            .is_some_and(|state| state.has(OVER_WATER))
    }
}

fn length(value: [f32; 3]) -> f32 {
    let squares = value.map(|value| value * value);
    ((squares[0] + squares[1]) + squares[2]).sqrt()
}
fn normalize(value: &mut [f32; 3]) {
    let length = length(*value);
    if length > 0.0 {
        for axis in value {
            *axis /= length;
        }
    }
}
fn impact_volume(value: f32, maximum: f32) -> f32 {
    let centered = (value - maximum / 2.0) / (maximum / 2.0);
    let sign: f32 = if centered < 0.0 {
        -1.0
    } else if centered > 0.0 {
        1.0
    } else {
        0.0
    };
    let scaled = 500.0 * centered.abs();
    let argument = 1.0 + scaled;
    let law = (f64::from(sign) * f64::from(argument).ln() / 501.0_f64.ln())
        .to_f32()
        .expect("finite native MuLaw");
    let shifted = law + 1.0;
    let normalized = shifted / 2.0;
    let scaled = normalized * 0.75;
    scaled + 0.25
}

fn carriage_transform(
    position: [f32; 3],
    basis: [[f32; 3]; 3],
    pivot: [f32; 2],
    rear: [f32; 3],
    angle: f32,
) -> ([f32; 3], [[f32; 3]; 3]) {
    // Matrix3D tmp(identity): Translate(pivot), Translate(rear-pivot),
    // In_Place_Pre_Rotate_Z, Translate(-pivot), then tmp * old transform.
    let cosine = angle.cos();
    let sine = angle.sin();
    let rotation = [[cosine, -sine, 0.0], [sine, cosine, 0.0], [0.0, 0.0, 1.0]];
    let mut translation = [
        pivot[0] + (rear[0] - pivot[0]),
        pivot[1] + (rear[1] - pivot[1]),
        0.0,
    ];
    for axis in 0..3 {
        let products = [
            rotation[axis][0] * -pivot[0],
            rotation[axis][1] * -pivot[1],
            rotation[axis][2] * 0.0,
        ];
        translation[axis] += (products[0] + products[1]) + products[2];
    }
    let next_basis = std::array::from_fn(|row| {
        std::array::from_fn(|column| {
            let products = [
                rotation[row][0] * basis[0][column],
                rotation[row][1] * basis[1][column],
                rotation[row][2] * basis[2][column],
            ];
            (products[0] + products[1]) + products[2]
        })
    });
    let next_position = std::array::from_fn(|row| {
        let products = [
            rotation[row][0] * position[0],
            rotation[row][1] * position[1],
            rotation[row][2] * position[2],
        ];
        ((products[0] + products[1]) + products[2]) + translation[row]
    });
    (next_position, next_basis)
}
