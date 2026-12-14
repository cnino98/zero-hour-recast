//! Authored shell script operations (`ScriptActions` / `ScriptConditions`).
use super::{Counter, Script, State};
use crate::skirmish::{Skirmish, ai_goals::COMMAND_FROM_SCRIPT};
use num_traits::ToPrimitive;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub enum Presentation {
    CameraMove {
        destination: [f32; 3],
        milliseconds: i32,
        shutter: i32,
        ease_in: f32,
        ease_out: f32,
    },
    CameraLookToward([f32; 3]),
    SoundEnabled(String, bool),
    BorderShroud(bool),
    RadarEnabled(bool),
    EvaEnabled(bool),
    OcclusionEnabled(bool),
    SpecialPowerDisplay(bool),
    ParticleCap(bool),
    MusicTrack {
        name: String,
        fade_out: bool,
        fade_in: bool,
    },
    MusicVolume(f32),
    SoundVolume(f32),
    SpeechVolume(f32),
    Speech {
        name: String,
        allow_overlap: bool,
    },
    AudioVolume(String, f32),
}

#[derive(serde::Serialize, serde::Deserialize)]
pub enum ShellCondition {
    Flag(String, bool),
    PlayerObjects {
        player: String,
        template: usize,
        comparison: u8,
        count: i32,
    },
    TeamDestroyed(String),
    TeamCreated(String),
}

#[derive(serde::Serialize, serde::Deserialize)]
pub enum ShellAction {
    Presentation(Presentation),
    Flag(String, bool),
    Timer(String, i32),
    Increment(String, i32),
    Subroutine(String),
    Reveal(String),
    RankLimit(i32),
    CreateNamed {
        name: String,
        template: usize,
        team: String,
        position: [f32; 3],
    },
    Reinforcement {
        team: String,
        units: Vec<(usize, u32)>,
        position: [f32; 3],
    },
    Hunt(String),
    DeleteTeam(String),
    Follow {
        name: String,
        team: bool,
        path: String,
        as_team: bool,
        graph: std::sync::Arc<crate::skirmish::WaypointRules>,
    },
    Enter(String, String),
    Move(String, [f32; 3]),
    Exit(String),
    Merge(String, String),
    Guard(String, Option<[f32; 3]>),
    Held(String, bool),
    Attack(String, String),
    Power {
        name: String,
        power: String,
        button: bool,
        position: [f32; 3],
    },
}

fn compare(current: i32, comparison: u8, count: i32) -> bool {
    match comparison {
        0 => current < count,
        1 => current <= count,
        2 => current == count,
        3 => current >= count,
        4 => current > count,
        5 => current != count,
        _ => unreachable!("validated script comparison"),
    }
}

impl Skirmish {
    /// A source UI callback is visible through FLAG for one script-engine update.
    pub fn signal_ui_interaction(&mut self, name: &str) {
        self.map_scripts.ui_interactions.insert(0, name.into());
    }

    fn shell_reveal(&mut self, state: &State, player: &str) {
        if let Some(owner) = self.map_script_player(state, player) {
            self.reveal_script_player(owner);
        } else {
            let owners: Vec<_> = self
                .layout
                .map_sides
                .iter()
                .filter(|side| side.human)
                .filter_map(|side| self.map_side_state.owners.get(&side.name).copied())
                .collect();
            for owner in owners {
                self.reveal_script_player(owner);
            }
        }
    }

    fn shell_create(&mut self, template: usize, team: usize, position: [f32; 3]) -> usize {
        let owner = self.team_membership.team_owner(team);
        let id = self.new_object_on_team(template, owner, Some(team));
        self.set_object_orientation(id, 0.0);
        self.set_object_position(id, position);
        self.observe_map_member_team(id);
        self.observe_ground_partition(id);
        id
    }

    fn shell_reinforce(&mut self, name: &str, units: &[(usize, u32)], position: [f32; 3]) {
        let Some(owner) = self
            .layout
            .map_teams
            .iter()
            .find(|team| team.name == name)
            .and_then(|team| self.map_side_state.owners.get(&team.owner))
            .copied()
        else {
            return;
        };
        let Some(team) = self.team_membership.create_named_team(owner, name) else {
            return;
        };
        let mut origin = position;
        for &(template, count) in units {
            let radius = self.catalog[template].geometry.major;
            for index in 0..count {
                // ScriptActions::doCreateReinforcements uses a double 2.25 literal.
                let offset = 2.25 * f64::from(index) * f64::from(radius);
                let x = (f64::from(origin[0]) + offset)
                    .to_f32()
                    .expect("native reinforcement coordinate");
                self.shell_create(
                    template,
                    team,
                    [x, origin[1], self.ground_height([x, origin[1]])],
                );
            }
            if count > 0 {
                let spacing = 2.0 * radius;
                origin[1] += spacing;
            }
        }
        self.team_membership.activate(team);
    }

    pub fn take_map_script_presentation(&mut self) -> Vec<Presentation> {
        std::mem::take(&mut self.map_scripts.presentation)
    }

    pub(super) fn shell_condition(&self, state: &State, condition: &ShellCondition) -> bool {
        match condition {
            ShellCondition::Flag(name, value) => {
                state.flags.get(name).copied().unwrap_or(false) == *value
                    || state.ui_interactions.contains(name)
            }
            ShellCondition::PlayerObjects {
                player,
                template,
                comparison,
                count,
            } => {
                let Some(owner) = self.map_script_player(state, player) else {
                    return false;
                };
                // evaluatePlayerUnitCondition passes ignoreDead=false. Actual
                // team-linked corpses remain counted until Object destruction.
                let actual = self
                    .team_membership
                    .player_objects(owner)
                    .into_iter()
                    .filter(|&id| {
                        self.catalog[*template]
                            .equivalent_to(&self.catalog[self.entities[id].type_index])
                    })
                    .count();
                compare(
                    i32::try_from(actual).expect("native object count"),
                    *comparison,
                    *count,
                )
            }
            ShellCondition::TeamDestroyed(name) => self.shell_team(name).is_some_and(|team| {
                self.team_membership.team_objects(team).iter().all(|&id| {
                    let actor = &self.entities[id];
                    !actor.alive()
                        || self.catalog[actor.type_index]
                            .kind_of
                            .iter()
                            .any(|kind| matches!(kind.as_str(), "PROJECTILE" | "INERT" | "MINE"))
                })
            }),
            ShellCondition::TeamCreated(name) => self
                .shell_team(name)
                .is_some_and(|team| self.team_membership.created(team)),
        }
    }

    fn shell_team(&self, name: &str) -> Option<usize> {
        (0..self.players.len())
            .find_map(|owner| self.team_membership.script_named_team(owner, name))
    }

    fn shell_members(&self, name: &str) -> Vec<usize> {
        self.shell_team(name).map_or_else(Vec::new, |team| {
            self.team_membership.team_objects(team).to_vec()
        })
    }

    pub(super) fn execute_shell_action(
        &mut self,
        state: &mut State,
        definitions: &[Script],
        action: &ShellAction,
    ) {
        match action {
            ShellAction::Presentation(event) => state.presentation.push(event.clone()),
            ShellAction::Flag(name, value) => {
                state.flags.insert(name.clone(), *value);
            }
            ShellAction::Timer(name, value) => {
                state.counters.insert(
                    name.clone(),
                    Counter {
                        value: *value,
                        countdown: true,
                    },
                );
            }
            ShellAction::Increment(name, value) => {
                let counter = state.counters.entry(name.clone()).or_insert(Counter {
                    value: 0,
                    countdown: false,
                });
                counter.value = counter.value.wrapping_add(*value);
            }
            ShellAction::Subroutine(name) => self.shell_subroutine(state, definitions, name),
            ShellAction::Reveal(player) => self.shell_reveal(state, player),
            ShellAction::RankLimit(limit) => {
                state.rank_limit =
                    Some(usize::try_from((*limit).max(1)).expect("positive rank limit"));
            }
            ShellAction::CreateNamed {
                name,
                template,
                team,
                position,
            } => self.shell_create_named(name, *template, team, *position),
            ShellAction::Reinforcement {
                team,
                units,
                position,
            } => self.shell_reinforce(team, units, *position),
            ShellAction::Hunt(name) => {
                let members = self.shell_members(name);
                for id in self.materialize_native_group(&members) {
                    self.native_hunt_from(id, COMMAND_FROM_SCRIPT);
                }
            }
            ShellAction::DeleteTeam(name) => {
                for id in self.shell_members(name) {
                    self.destroy_maintenance_object(id);
                }
            }
            ShellAction::Follow {
                name,
                team,
                path,
                as_team,
                graph,
            } => self.shell_follow(name, *team, path, *as_team, graph),
            ShellAction::Enter(name, host) => {
                if let Some(host) = self.named_map_object(host) {
                    for id in self.shell_members(name) {
                        self.native_enter_from(id, host, COMMAND_FROM_SCRIPT);
                    }
                }
            }
            ShellAction::Move(name, position) => {
                if let Some(id) = self.named_map_object(name) {
                    self.entities[id].ai.waypoints.points.clear();
                    self.entities[id].ai.command.ai_group = None;
                    self.choose_locomotor_set(id, crate::skirmish::locomotor::set::NORMAL);
                    self.native_move_from(id, *position, COMMAND_FROM_SCRIPT);
                }
            }
            ShellAction::Exit(name) => {
                if let Some(id) = self.named_map_object(name) {
                    self.entities[id].ai.command.ai_group = None;
                    self.choose_locomotor_set(id, crate::skirmish::locomotor::set::NORMAL);
                    self.native_evacuate_from(id, COMMAND_FROM_SCRIPT);
                }
            }
            ShellAction::Merge(from, into) => self.shell_merge(from, into),
            ShellAction::Guard(name, position) => self.shell_guard(name, *position),
            ShellAction::Held(name, held) => {
                if let Some(id) = self.named_map_object(name) {
                    if *held {
                        self.set_disabled_held(id);
                    } else {
                        self.clear_disabled_held(id);
                    }
                }
            }
            ShellAction::Attack(name, target) => self.shell_attack(name, target),
            ShellAction::Power {
                name,
                power,
                button,
                position,
            } => self.shell_power(name, power, *button, *position),
        }
    }
    fn shell_subroutine(&mut self, state: &mut State, definitions: &[Script], name: &str) {
        let previous = state.current_player.take();
        if let Some(group) = definitions
            .iter()
            .filter_map(|script| script.group.as_ref())
            .find(|group| group.name == name)
        {
            if group.subroutine && state.groups[&group.name] {
                for (index, script) in definitions.iter().enumerate() {
                    if script
                        .group
                        .as_ref()
                        .is_some_and(|group| group.name == name)
                    {
                        self.execute_map_script(state, definitions, index);
                    }
                }
            }
        } else if let Some(index) = definitions
            .iter()
            .position(|script| script.name == name && script.subroutine)
        {
            self.execute_map_script(state, definitions, index);
        }
        state.current_player = previous;
    }
    fn shell_follow(
        &mut self,
        name: &str,
        team: bool,
        path: &str,
        as_team: bool,
        graph: &std::sync::Arc<crate::skirmish::WaypointRules>,
    ) {
        let members = if team {
            self.shell_members(name)
        } else {
            self.named_map_object(name).into_iter().collect()
        };
        {
            if members.is_empty() {
                return;
            }
            let mut center = [0.0; 3];
            for &id in &members {
                let position = self.object_position(id);
                for axis in 0..3 {
                    center[axis] += position[axis];
                }
            }
            let count = members.len().to_f32().expect("native team size");
            for axis in &mut center {
                *axis /= count;
            }
            let waypoint = graph
                .points
                .iter()
                .enumerate()
                .filter(|(_, waypoint)| {
                    waypoint
                        .labels
                        .iter()
                        .any(|label| label.eq_ignore_ascii_case(path))
                })
                .min_by(|(_, first), (_, second)| {
                    let distance = |point: [f32; 2]| {
                        let dx = point[0] - center[0];
                        let dy = point[1] - center[1];
                        let xx = dx * dx;
                        let yy = dy * dy;
                        xx + yy
                    };
                    distance(first.position).total_cmp(&distance(second.position))
                })
                .map(|(index, _)| index);
            let Some(waypoint) = waypoint else {
                return;
            };
            let members = if team {
                self.materialize_native_group(&members)
            } else {
                members
            };
            for id in members {
                if !team {
                    self.entities[id].ai.command.ai_group = None;
                }
                self.choose_locomotor_set(id, crate::skirmish::locomotor::set::NORMAL);
                self.enter_native_waypoint_follow(
                    id,
                    std::sync::Arc::clone(graph),
                    waypoint,
                    as_team,
                    COMMAND_FROM_SCRIPT,
                    false,
                );
            }
        }
    }
    fn shell_merge(&mut self, from: &str, into: &str) {
        let source = self.shell_team(from);
        let destination = self.shell_team(into).or_else(|| {
            (0..self.players.len()).find_map(|owner| self.team_membership.find_team(owner, into))
        });
        if let (Some(source), Some(team)) = (source, destination) {
            for id in self.team_membership.team_objects(source).to_vec() {
                self.transfer_maintenance_team(id, team);
                self.activate_upgrade_modules(id);
                self.observe_map_member_team(id);
            }
            // Team::deleteTeam destroys remaining members, not the Team.
            // The post-script update collects empty non-singletons.
            for id in self.team_membership.team_objects(source).to_vec() {
                self.destroy_maintenance_object(id);
            }
            self.team_membership.activate(team);
        }
    }
    fn shell_power(&mut self, name: &str, power: &str, button: bool, position: [f32; 3]) {
        if let Some(id) = self.named_map_object(name) {
            let power = if button {
                self.current_command_buttons(id)
                    .and_then(|set| {
                        set.iter()
                            .flatten()
                            .map(|&index| &self.command_buttons.buttons[index])
                            .find(|item| item.name == power)
                    })
                    .and_then(|item| item.power.as_ref())
                    .map(|power| power.name.clone())
            } else {
                Some(power.to_owned())
            };
            if let Some(power) = power {
                self.native_special_power(id, &power, None, Some(position), true);
            }
        }
    }
    fn shell_create_named(&mut self, name: &str, template: usize, team: &str, position: [f32; 3]) {
        if self
            .named_map_object(name)
            .is_some_and(|id| self.entities[id].alive())
        {
            return;
        }
        if let Some(team) =
            (0..self.players.len()).find_map(|owner| self.team_membership.find_team(owner, team))
        {
            let id = self.shell_create(template, team, position);
            self.map_objects.insert(name.to_owned(), id);
        }
    }
    fn shell_guard(&mut self, name: &str, position: Option<[f32; 3]>) {
        let members = self.shell_members(name);
        let members = if position.is_some() {
            self.materialize_native_group(&members)
        } else {
            members
        };
        for id in members {
            let position = position.unwrap_or_else(|| self.object_position(id));
            self.native_guard_from(id, position, COMMAND_FROM_SCRIPT);
        }
    }

    fn shell_attack(&mut self, name: &str, target: &str) {
        if let (Some(id), Some(target)) =
            (self.named_map_object(name), self.named_map_object(target))
        {
            self.entities[id].ai.command.ai_group = None;
            self.choose_locomotor_set(id, crate::skirmish::locomotor::set::NORMAL);
            self.native_attack_goal_from(
                id,
                crate::skirmish::combat::attack::Goal::Object(target),
                i32::MAX.unsigned_abs(),
                COMMAND_FROM_SCRIPT,
                true,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skirmish::map_scripts::{Action, Condition};

    #[test]
    fn shell_merge_creates_or_activates_destination_and_collects_only_empty_non_singletons() {
        for singleton in [false, true] {
            let mut game = crate::skirmish::tests::game();
            let source = game.team_membership.add_prototype(0, "Drops".into());
            game.team_membership
                .set_prototype_singleton(source, singleton);
            let source = game.team_membership.create_team(source);
            game.team_membership.activate(source);
            let destination = game.team_membership.add_prototype(0, "Patrol".into());
            game.team_membership
                .set_prototype_singleton(destination, singleton);
            if singleton {
                game.team_membership.create_team(destination);
            }
            let kind = game.type_for(0, crate::skirmish::Kind::Infantry).unwrap();
            let actor = game.new_object_on_team(kind, 0, Some(source));
            let mut state = State::new(Vec::new());
            game.execute_shell_action(
                &mut state,
                &[],
                &ShellAction::Merge("Drops".into(), "Patrol".into()),
            );
            let destination = game.shell_team("Patrol").unwrap();
            assert_eq!(game.team_membership.team_objects(destination), &[actor]);
            assert!(game.team_membership.created(destination));
            assert!(game.entities[actor].alive());
            game.team_membership.update_shell_states();
            assert_eq!(game.shell_team("Drops").is_some(), singleton);
            assert!(game.entities[actor].alive());
        }
    }

    #[test]
    fn shell_ui_hook_reaches_all_matching_scripts_once_without_setting_persistent_flag() {
        let mut game = crate::skirmish::tests::game();
        let script = |name: &str| Script {
            owner: String::new(),
            name: name.into(),
            active: true,
            one_shot: false,
            difficulty: [true; 3],
            delay_frames: 0,
            subroutine: false,
            group: None,
            conditions: vec![vec![Condition::Shell(ShellCondition::Flag(
                "MenuOpened".into(),
                true,
            ))]],
            actions: vec![Action::Shell(ShellAction::Increment(name.into(), 1))],
            false_actions: Vec::new(),
        };
        game.install_map_scripts(vec![script("First"), script("Second")]);
        game.signal_ui_interaction("MenuOpened");
        game.step();
        assert_eq!(game.map_scripts.counters["First"].value, 1);
        assert_eq!(game.map_scripts.counters["Second"].value, 1);
        assert!(game.map_scripts.ui_interactions.is_empty());
        assert!(
            !game
                .map_scripts
                .flags
                .get("MenuOpened")
                .copied()
                .unwrap_or(false)
        );
        game.step();
        assert_eq!(game.map_scripts.counters["First"].value, 1);
        assert_eq!(game.map_scripts.counters["Second"].value, 1);
    }

    #[test]
    fn shell_player_object_comparison_counts_dying_members_until_real_removal() {
        let mut game = crate::skirmish::tests::game();
        let template = game.type_for(0, crate::skirmish::Kind::Tank).unwrap();
        game.catalog[template].name = "CountedTank".into();
        let id = game.spawn(template, 0, [300.0, 200.0], true);
        let state = State::new(Vec::new());
        let condition = ShellCondition::PlayerObjects {
            player: "<Local Player>".into(),
            template,
            comparison: 2,
            count: 1,
        };
        assert!(game.shell_condition(&state, &condition));
        let damage = game.entities[id].max_health;
        game.apply_native_damage(id, None, damage, crate::skirmish::DeathType::Normal);
        assert!(!game.entities[id].alive());
        assert!(game.shell_condition(&state, &condition));
        game.destroy_maintenance_object(id);
        game.process_update_destruction();
        assert!(!game.shell_condition(&state, &condition));
    }
}
