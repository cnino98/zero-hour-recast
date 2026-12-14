//! Native ordered conditions; client chooses one from the first nonempty tier.
use super::production::{STRATEGY, STRATEGY_CHOSEN, TUNNEL};
use crate::skirmish::{Faction, Skirmish};

impl Skirmish {
    #[must_use]
    pub fn academy_advice_tier(
        &self,
        owner: usize,
        tier: u8,
        alternate_mouse: bool,
    ) -> Vec<&'static str> {
        let now = self.update_frame();
        let sniped = self.players[self.neutral_owner()]
            .academy
            .actions
            .vehicles_sniped;
        let Some(player) = self.players.get(owner) else {
            return Vec::new();
        };
        let faction = player.faction.base();
        if faction == Faction::Civilian {
            return Vec::new();
        }
        let stats = &player.academy;
        let production = &stats.production;
        let actions = &stats.actions;
        let conditions: Vec<_> = match tier {
            0 => first_tier(stats, now),
            1 => vec![
                (
                    production.facilities & STRATEGY != 0
                        && production.facilities & STRATEGY_CHOSEN == 0,
                    "ACADEMY:PickStrategyCenterPlan",
                ),
                (
                    production.facilities & TUNNEL != 0 && stats.units_entered_tunnel == 0,
                    "ACADEMY:UseTunnelNetwork",
                ),
                (actions.control_groups == 0, "ACADEMY:UseControlGroups"),
                (
                    production.secondary_income == 0,
                    "ACADEMY:UseSecondaryIncomeMethods",
                ),
                (actions.cleared_garrisons == 0, "ACADEMY:ClearBuildings"),
                (
                    faction == Faction::Gla && actions.salvage == 0,
                    "ACADEMY:PickUpSalvage",
                ),
                (actions.guard == 0, "ACADEMY:UseGuardAbility"),
                (
                    production.supply_centers < 2,
                    "ACADEMY:MultipleSupplyCenters",
                ),
            ],
            2 => {
                // Preserve the native unsigned reverse subtraction and duplicated
                // NoIncome text for un-cleared mines.
                let (last_income, maximum_income_gap) = player.academy_income_timing();
                let maximum_income_gap = maximum_income_gap.max(last_income.wrapping_sub(now));
                vec![
                    (!alternate_mouse, "ACADEMY:AlternateMouseInterface"),
                    (
                        actions.double_click_orders == 0,
                        "ACADEMY:DoubleClickAttackMoveGuard",
                    ),
                    (
                        production.early_buildings & 1 == 0,
                        "ACADEMY:BuildBarracksSooner",
                    ),
                    (
                        production.early_buildings & 2 == 0,
                        "ACADEMY:BuildWarFactorySooner",
                    ),
                    (
                        production.early_buildings & 4 == 0,
                        "ACADEMY:BuildTechStructureSooner",
                    ),
                    (
                        maximum_income_gap > 120 * 30 || last_income == 0,
                        "ACADEMY:NoIncome",
                    ),
                    (
                        actions.mines > 0 && stats.mines_cleared == 0,
                        "ACADEMY:NoIncome",
                    ),
                    (
                        sniped > 0 && actions.vehicles_recovered == 0,
                        "ACADEMY:UnmannedVehicles",
                    ),
                    (
                        production.disguisable > 0 && actions.vehicles_disguised == 0,
                        "ACADEMY:DisguisedUnits",
                    ),
                    (
                        faction == Faction::China && actions.firestorms == 0,
                        "ACADEMY:Firestorm",
                    ),
                ]
            }
            _ => Vec::new(),
        };
        conditions
            .into_iter()
            .filter_map(|(eligible, text)| eligible.then_some(text))
            .collect()
    }
}

fn first_tier(
    stats: &crate::skirmish::results::AcademyStats,
    now: u32,
) -> Vec<(bool, &'static str)> {
    let production = &stats.production;
    let timing = &stats.timing;
    let actions = &stats.actions;

    let maximum_military_idle = production
        .maximum_military_idle
        .max(now.wrapping_sub(production.last_military));
    let maximum_power_out = if timing.had_power {
        timing.maximum_power_out
    } else {
        timing
            .maximum_power_out
            .max(now.wrapping_sub(timing.power_out_since))
    };
    vec![
        (
            timing.low_money_before_supply,
            "ACADEMY:BuildSupplyCenterEarlier",
        ),
        (!stats.researched_radar, "ACADEMY:TryBuildingRadar"),
        (production.peons < 2, "ACADEMY:BuildMorePeons"),
        (
            stats.buildings_captured == 0,
            "ACADEMY:TryCapturingStructures",
        ),
        (actions.generals_points == 0, "ACADEMY:SpendGeneralsPoints"),
        (
            stats.special_powers_used == 0,
            "ACADEMY:TryUsingSuperweapons",
        ),
        (actions.garrisons == 0, "ACADEMY:TryGarrisoningAStructure"),
        (
            maximum_military_idle > 300 * 30 || production.last_military == 0,
            "ACADEMY:IdleBuildingUnits",
        ),
        (
            actions.drag_selections == 0,
            "ACADEMY:TryDragSelectingUnits",
        ),
        (actions.upgrades == 0, "ACADEMY:ResearchUpgrades"),
        (maximum_power_out > 600 * 30, "ACADEMY:RanOutOfPower"),
        (production.gatherers == 0, "ACADEMY:BuildMoreGatherers"),
        (production.heroes == 0, "ACADEMY:BuildAHero"),
    ]
}
