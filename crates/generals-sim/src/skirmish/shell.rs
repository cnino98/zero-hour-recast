//! `GAME_SHELL`: authored map players and teams, without skirmish setup.
use super::{AiRules, EconomyRules, Faction, MapLayout, Skirmish, UnitType};

pub(super) enum Mode {
    Skirmish,
    Shell,
}

pub(super) fn faction(name: &str) -> Result<Faction, &'static str> {
    [
        Faction::Usa,
        Faction::China,
        Faction::Gla,
        Faction::Civilian,
        Faction::UsaAirForce,
        Faction::UsaLaser,
        Faction::UsaSuperweapon,
        Faction::ChinaTank,
        Faction::ChinaInfantry,
        Faction::ChinaNuke,
        Faction::GlaToxin,
        Faction::GlaDemolition,
        Faction::GlaStealth,
    ]
    .into_iter()
    .find(|faction| faction.player_template() == name)
    .ok_or("Authored side has an unknown player template")
}

impl Skirmish {
    #[must_use]
    pub const fn is_shell(&self) -> bool {
        matches!(self.mode, Mode::Shell)
    }

    /// `PlayerList::newGame` chooses the first authored human player.
    #[must_use]
    pub fn shell_local_player(&self) -> usize {
        self.layout
            .map_sides
            .iter()
            .find(|side| side.human && !side.name.is_empty())
            .and_then(|side| self.map_side_state.owners.get(&side.name))
            .copied()
            .unwrap_or(1)
    }

    /// Load the authored shell world without multiplayer side filtering or bases.
    /// # Errors
    /// Rejects invalid terrain, rules, side identities or object bindings.
    pub fn new_shell(
        terrain: crate::terrain::TerrainMap,
        catalog: Vec<UnitType>,
        rules: EconomyRules,
        ai_rules: AiRules,
        layout: MapLayout,
    ) -> Result<Self, &'static str> {
        super::validate_catalog(&catalog, &rules)?;
        super::ai::validate_rules(&catalog, &ai_rules)?;
        if !layout.partition_cell_size.is_finite() || layout.partition_cell_size < 1.0 {
            return Err("Invalid partition cell size");
        }
        let grid = super::Grid::new(
            terrain.width(),
            terrain.height(),
            terrain.blocked_ground_cells(),
        )
        .map_err(|_| "Invalid movement terrain dimensions")?;
        let mut game = Self::create_world(terrain, catalog, rules, ai_rules, layout, grid)?;
        game.mode = Mode::Shell;
        game.map_loading = true;
        game.clear_match_state();
        game.start_positions = vec![None];
        game.create_map_players(Vec::new())?;
        game.map_loading = false;
        Ok(game)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skirmish::map_scripts::{SideDefinition, TeamDefinition};

    #[test]
    fn shell_keeps_authored_players_teams_and_local_human_without_skirmish_bases_or_victory() {
        let mut fixture = crate::skirmish::tests::game();
        fixture.layout.starts.clear();
        fixture.layout.map_sides = [
            ("", "FactionCivilian", false),
            ("Civilian", "FactionCivilian", false),
            ("Army", "FactionAmerica", true),
        ]
        .map(|(name, faction, human)| SideDefinition {
            color: None,
            name: name.into(),
            faction: faction.into(),
            human,
            template_money: 500,
            start_money: 75,
            gatherers: [0; 3],
            allies: Vec::new(),
            enemies: Vec::new(),
        })
        .into();
        fixture.layout.map_teams = vec![TeamDefinition {
            name: "Authored Patrol".into(),
            owner: "Army".into(),
            singleton: false,
            attack_common_target: false,
            initial_idle_frames: 0,
            owner_faction: "FactionAmerica".into(),
            owner_allies: Vec::new(),
            owner_enemies: Vec::new(),
            owner_human: true,
        }];
        let placed_count = fixture.layout.neutral_objects.len();
        let mut game = Skirmish::new_shell(
            fixture.movement_terrain,
            fixture.catalog,
            fixture.rules,
            fixture.ai_rules,
            fixture.layout,
        )
        .unwrap();
        assert!(game.is_shell());
        assert_eq!(game.neutral_owner(), 0);
        assert_eq!(game.players.len(), 3);
        assert_eq!(game.shell_local_player(), 2);
        assert_eq!(game.players[2].cash, 575);
        assert!(game.slots.is_empty());
        assert_eq!(game.entities.len(), placed_count);
        assert!(
            game.entities
                .iter()
                .all(|actor| actor.owner == game.neutral_owner())
        );
        assert_eq!(
            game.placed_map_team("Authored Patrol"),
            (2, "Authored Patrol".into())
        );
        assert!(
            game.team_membership
                .find_team(2, "Authored Patrol")
                .is_some()
        );
        for _ in 0..10 {
            assert!(game.begin_step());
            game.finish_step();
        }
        assert!(game.end_game_at.is_none());
        assert!(game.outcome.is_none());
    }
}
