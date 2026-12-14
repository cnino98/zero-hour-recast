//! Player prototype order, Team instance order, and intrusive Object membership order.
//! Player.cpp:addTeamToList/iterateObjects; Team.cpp constructors; Object.cpp:setOrRestoreTeam.

#[derive(serde::Serialize, serde::Deserialize)]
struct Prototype {
    owner: usize,
    name: String,
    instances: Vec<usize>,
    attack_common_target: bool,
    singleton: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Team {
    prototype: usize,
    members: Vec<usize>,
    common_attack_target: Option<usize>,
    current_waypoint: Option<usize>,
    active: bool,
    created: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(in crate::skirmish) struct Membership {
    prototypes: Vec<Prototype>,
    teams: Vec<Team>,
    objects: Vec<Option<usize>>,
    defaults: Vec<Option<usize>>,
}

impl Membership {
    pub(in crate::skirmish) const fn new() -> Self {
        Self {
            prototypes: Vec::new(),
            teams: Vec::new(),
            objects: Vec::new(),
            defaults: Vec::new(),
        }
    }

    pub(in crate::skirmish) fn add_prototype(&mut self, owner: usize, name: String) -> usize {
        let id = self.prototypes.len();
        self.prototypes.push(Prototype {
            owner,
            name,
            instances: Vec::new(),
            attack_common_target: false,
            singleton: false,
        });
        id
    }

    pub(in crate::skirmish) fn set_prototype_singleton(
        &mut self,
        prototype: usize,
        singleton: bool,
    ) {
        self.prototypes[prototype].singleton = singleton;
    }

    pub(in crate::skirmish) fn set_prototype_common_target(
        &mut self,
        prototype: usize,
        enabled: bool,
    ) {
        self.prototypes[prototype].attack_common_target = enabled;
    }

    pub(in crate::skirmish) fn attacks_common_target(&self, team: usize) -> bool {
        self.prototypes[self.teams[team].prototype].attack_common_target
    }

    pub(in crate::skirmish) fn common_target(&self, team: usize) -> Option<usize> {
        self.teams[team].common_attack_target
    }

    pub(in crate::skirmish) fn set_common_target(&mut self, team: usize, target: Option<usize>) {
        self.teams[team].common_attack_target = target;
    }

    pub(in crate::skirmish) fn current_waypoint(&self, team: usize) -> Option<usize> {
        self.teams[team].current_waypoint
    }

    pub(in crate::skirmish) fn set_current_waypoint(&mut self, team: usize, waypoint: usize) {
        self.teams[team].current_waypoint = Some(waypoint);
    }

    pub(in crate::skirmish) fn create_team(&mut self, prototype: usize) -> usize {
        let id = self.teams.len();
        self.teams.push(Team {
            prototype,
            members: Vec::new(),
            common_attack_target: None,
            current_waypoint: None,
            active: false,
            created: false,
        });
        self.prototypes[prototype].instances.insert(0, id);
        id
    }

    /// `Team::setActive` marks creation only on the inactive-to-active transition.
    pub(in crate::skirmish) fn activate(&mut self, team: usize) {
        let state = &mut self.teams[team];
        if !state.active {
            state.created = true;
            state.active = true;
        }
    }

    pub(in crate::skirmish) fn active(&self, team: usize) -> bool {
        self.teams[team].active
    }

    pub(in crate::skirmish) fn created(&self, team: usize) -> bool {
        self.teams[team].created
    }

    /// Shell team definitions have no authored lifecycle callbacks. Match native
    /// `Team::updateState` and `TeamPrototype`'s empty active instance collection.
    pub(in crate::skirmish) fn update_shell_states(&mut self) {
        for team in &mut self.teams {
            if team.active {
                team.created = false;
            }
        }
        for prototype in &mut self.prototypes {
            if !prototype.singleton {
                prototype.instances.retain(|&id| {
                    let team = &self.teams[id];
                    !team.active
                        || !team.members.is_empty()
                        || self.defaults[prototype.owner] == Some(id)
                });
            }
        }
    }

    /// `Team::updateState` clears `m_created` before executing the callback.
    pub(in crate::skirmish) fn take_created(&mut self, team: usize) -> bool {
        let state = &mut self.teams[team];
        if !state.active {
            return false;
        }
        std::mem::take(&mut state.created)
    }

    pub(in crate::skirmish) fn set_default(&mut self, owner: usize, team: usize) {
        assert_eq!(self.prototypes[self.teams[team].prototype].owner, owner);
        self.defaults
            .resize(self.defaults.len().max(owner + 1), None);
        self.defaults[owner] = Some(team);
    }

    pub(in crate::skirmish) fn team_owner(&self, team: usize) -> usize {
        self.prototypes[self.teams[team].prototype].owner
    }

    pub(in crate::skirmish) fn default_team(&self, owner: usize) -> usize {
        self.defaults[owner].expect("Player::setDefaultTeam before object creation")
    }

    pub(in crate::skirmish) fn find_team(&mut self, owner: usize, name: &str) -> Option<usize> {
        let prototype = self
            .prototypes
            .iter()
            .position(|prototype| prototype.owner == owner && prototype.name == name)?;
        if let Some(team) = self.prototypes[prototype].instances.first().copied() {
            return Some(team);
        }
        if self.prototypes[prototype].singleton {
            None
        } else {
            Some(self.create_team(prototype))
        }
    }

    pub(in crate::skirmish) fn create_named_team(
        &mut self,
        owner: usize,
        name: &str,
    ) -> Option<usize> {
        let prototype = self
            .prototypes
            .iter()
            .position(|prototype| prototype.owner == owner && prototype.name == name)?;
        if self.prototypes[prototype].singleton {
            return self.prototypes[prototype].instances.first().copied();
        }
        Some(self.create_team(prototype))
    }

    pub(in crate::skirmish) fn named_team(&self, owner: usize, name: &str) -> Option<usize> {
        self.prototypes
            .iter()
            .find(|prototype| prototype.owner == owner && prototype.name == name)
            .and_then(|prototype| prototype.instances.first().copied())
    }

    /// `ScriptEngine::getTeamNamed` hides inactive singleton instances.
    pub(in crate::skirmish) fn script_named_team(&self, owner: usize, name: &str) -> Option<usize> {
        let prototype = self
            .prototypes
            .iter()
            .find(|prototype| prototype.owner == owner && prototype.name == name)?;
        let team = *prototype.instances.first()?;
        (!prototype.singleton || self.teams[team].active).then_some(team)
    }

    pub(in crate::skirmish) fn team_name(&self, team: usize) -> &str {
        &self.prototypes[self.teams[team].prototype].name
    }

    pub(in crate::skirmish) fn team_objects(&self, team: usize) -> &[usize] {
        &self.teams[team].members
    }

    pub(in crate::skirmish) fn team_of(&self, object: usize) -> Option<usize> {
        self.objects.get(object).copied().flatten()
    }

    pub(in crate::skirmish) fn set_team(&mut self, object: usize, team: Option<usize>) {
        self.objects
            .resize(self.objects.len().max(object + 1), None);
        if self.objects[object] == team {
            return;
        }
        if let Some(old) = self.objects[object] {
            self.teams[old].members.retain(|&member| member != object);
        }
        self.objects[object] = team;
        if let Some(new) = team {
            self.teams[new].members.insert(0, object);
        }
    }

    /// Player prototype order, then each prototype's newest-first instances.
    pub(in crate::skirmish) fn player_teams(&self, owner: usize) -> Vec<usize> {
        self.prototypes
            .iter()
            .filter(|prototype| prototype.owner == owner)
            .flat_map(|prototype| prototype.instances.iter().copied())
            .collect()
    }

    pub(in crate::skirmish) fn player_objects(&self, owner: usize) -> Vec<usize> {
        self.iter_player_objects(owner).collect()
    }

    /// Borrow the native traversal order when the caller cannot change membership.
    pub(in crate::skirmish) fn iter_player_objects(
        &self,
        owner: usize,
    ) -> impl Iterator<Item = usize> + '_ {
        self.prototypes
            .iter()
            .filter(move |prototype| prototype.owner == owner)
            .flat_map(|prototype| &prototype.instances)
            .flat_map(move |&team| self.teams[team].members.iter().copied())
    }
}

impl crate::skirmish::Skirmish {
    pub(in crate::skirmish) fn activate_object_team(&mut self, object: usize) {
        if let Some(team) = self.team_membership.team_of(object) {
            self.team_membership.activate(team);
        }
    }
}

impl Membership {
    pub(in crate::skirmish) fn validate_saved(
        &self,
        players: usize,
        objects: usize,
    ) -> Result<(), &'static str> {
        if self.objects.len() > objects
            || self.defaults.len() != players
            || self
                .objects
                .iter()
                .chain(&self.defaults)
                .flatten()
                .any(|&id| id >= self.teams.len())
            || self.prototypes.iter().enumerate().any(|(id, prototype)| {
                prototype.owner >= players
                    || prototype
                        .instances
                        .iter()
                        .any(|&team| self.teams.get(team).is_none_or(|team| team.prototype != id))
            })
            || self.teams.iter().any(|team| {
                team.prototype >= self.prototypes.len()
                    || team.members.iter().any(|&id| id >= objects)
                    || team.common_attack_target.is_some_and(|id| id >= objects)
            })
        {
            return Err("Invalid saved team prototype or object membership");
        }
        let mut listed_teams = vec![false; self.teams.len()];
        for prototype in &self.prototypes {
            for &team in &prototype.instances {
                if std::mem::replace(&mut listed_teams[team], true) {
                    return Err("Duplicate saved team instance");
                }
            }
        }
        for (owner, &default) in self.defaults.iter().enumerate() {
            if default.is_none_or(|team| !listed_teams[team] || self.team_owner(team) != owner) {
                return Err("Invalid saved player default team");
            }
        }
        // Retired empty teams retain stable IDs but no prototype-list entry.
        // Live members and Object::m_team must describe the same intrusive list.
        let mut members = vec![None; objects];
        for (team, state) in self.teams.iter().enumerate() {
            for &object in &state.members {
                if !listed_teams[team]
                    || members[object].replace(team).is_some()
                    || self.team_of(object) != Some(team)
                {
                    return Err("Inconsistent saved object team membership");
                }
            }
        }
        if self
            .objects
            .iter()
            .enumerate()
            .any(|(object, &team)| members[object] != team)
        {
            return Err("Inconsistent saved object team membership");
        }
        Ok(())
    }

    pub(in crate::skirmish) fn valid_saved_ai_references(
        &self,
        prototypes: &[usize],
        teams: impl Iterator<Item = usize>,
    ) -> bool {
        prototypes.iter().all(|&id| id < self.prototypes.len())
            && teams.into_iter().all(|id| id < self.teams.len())
    }
}

#[cfg(test)]
mod tests {
    use super::Membership;

    #[test]
    fn snapshots_reject_inconsistent_membership_before_resuming_objects() {
        use crate::skirmish::{persistence, tests::game};

        for malformed in 0..8 {
            let mut invalid = game();
            let identity = persistence::identity(&invalid, [1; 32], [2; 32], [3; 32]).unwrap();
            let membership = &mut invalid.team_membership;
            let team = membership.default_team(0);
            let prototype = membership.teams[team].prototype;
            let object = membership.teams[team].members[0];
            match malformed {
                0 => membership.defaults.clear(),
                1 => membership.defaults[0] = None,
                2 => membership.defaults[0] = Some(membership.default_team(1)),
                3 => membership.prototypes[prototype].instances.push(team),
                4 => membership.teams[team].members.push(object),
                5 => membership.teams[team].members.clear(),
                6 => membership.objects[object] = None,
                _ => {
                    let extra = membership.create_team(prototype);
                    membership.set_team(object, Some(extra));
                    membership.prototypes[prototype]
                        .instances
                        .retain(|&id| id != extra);
                }
            }
            let bytes = persistence::encode(&invalid, &identity).unwrap();
            assert!(
                persistence::restore(&bytes, game(), &identity).is_err(),
                "malformed membership {malformed}"
            );
        }
    }

    #[test]
    fn saved_membership_accepts_transfers_detached_objects_and_retired_empty_teams() {
        let mut membership = Membership::new();
        for owner in 0..2 {
            let prototype = membership.add_prototype(owner, format!("player{owner}"));
            let team = membership.create_team(prototype);
            membership.set_default(owner, team);
        }
        let original = membership.default_team(0);
        let recipient = membership.default_team(1);
        membership.set_team(0, Some(original));
        membership.set_team(1, Some(original));
        membership.set_team(0, Some(recipient));
        membership.set_team(1, None);
        let retired = membership.create_team(0);
        membership.activate(retired);
        membership.update_shell_states();
        assert!(!membership.player_teams(0).contains(&retired));
        assert_eq!(membership.player_objects(0), []);
        assert_eq!(membership.player_objects(1), [0]);
        assert!(membership.validate_saved(2, 3).is_ok());
    }

    #[test]
    fn shell_script_singleton_becomes_visible_only_when_activated() {
        let mut order = Membership::new();
        let prototype = order.add_prototype(0, "Placed patrol".into());
        order.set_prototype_singleton(prototype, true);
        let team = order.create_team(prototype);
        assert_eq!(order.script_named_team(0, "Placed patrol"), None);
        order.set_team(0, Some(team));
        assert_eq!(order.script_named_team(0, "Placed patrol"), None);
        order.activate(team);
        assert_eq!(order.script_named_team(0, "Placed patrol"), Some(team));
        assert!(order.created(team));
        order.update_shell_states();
        assert_eq!(order.script_named_team(0, "Placed patrol"), Some(team));
        assert!(!order.created(team));
    }

    #[test]
    fn prototype_append_instance_prepend_and_reassignment_match_player_iteration() {
        let mut order = Membership::new();
        let default = order.add_prototype(0, "teamplayer0".into());
        let first = order.create_team(default);
        order.set_default(0, first);
        let attack = order.add_prototype(0, "Attack".into());
        let old_attack = order.create_team(attack);
        let new_attack = order.create_team(attack);
        for (object, team) in [(0, first), (1, old_attack), (2, first), (3, new_attack)] {
            order.set_team(object, Some(team));
        }
        assert_eq!(order.player_objects(0), [2, 0, 3, 1]);
        order.set_team(0, Some(first));
        assert_eq!(order.player_objects(0), [2, 0, 3, 1]);
        order.set_team(2, Some(old_attack));
        assert_eq!(order.player_objects(0), [0, 3, 2, 1]);
        order.set_team(3, None);
        assert_eq!(order.player_objects(0), [0, 2, 1]);
        assert_eq!(
            order.named_team(0, "teamplayer0"),
            Some(order.default_team(0))
        );
    }
}
