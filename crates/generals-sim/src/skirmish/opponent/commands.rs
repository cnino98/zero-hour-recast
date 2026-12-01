//! `doTeamUseCommandButtonAbility` and the player's source default team.
use super::{AiCall, OpponentRules, State, teams};
use crate::skirmish::{Skirmish, battle_plan::Plan};

pub(super) fn button_action(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &State,
    call: &AiCall,
    caller: Option<usize>,
) -> Option<()> {
    match call.name.as_str() {
        "TEAM_ALL_USE_COMMANDBUTTON_ON_NEAREST_OBJECTTYPE" => {
            nearest_type_power(game, rules, state, call, caller)
        }
        "TEAM_HUNT_WITH_COMMAND_BUTTON" => team_hunt_command(game, rules, state, call, caller),
        "TEAM_USE_COMMANDBUTTON_ABILITY" | "TEAM_PARTIAL_USE_COMMANDBUTTON" => {
            team_command(game, rules, state, call, caller)
        }
        _ => None,
    }
}

fn nearest_type_power(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &State,
    call: &AiCall,
    caller: Option<usize>,
) -> Option<()> {
    let team = &call.parameters.first()?.text;
    let button = &call.parameters.get(1)?.text;
    let object_type = &call.parameters.get(2)?.text;
    let native = if team == &rules.factions[state.faction].default_team {
        Some(game.team_membership.default_team(state.owner))
    } else {
        teams::named_team(game, rules, state, team, caller)
            .and_then(|index| state.teams[index].native_instance)
    };
    let Some(native) = native else {
        return Some(());
    };
    let members = game.team_membership.team_objects(native).to_vec();
    if game.catalog.iter().any(|unit| unit.name == *object_type) {
        game.team_power_on_nearest_type(&members, button, std::slice::from_ref(object_type))
    } else if let Some(types) = state.object_lists.get(object_type) {
        game.team_power_on_nearest_type(&members, button, types)
    } else {
        Some(())
    }
}

fn team_command(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &State,
    call: &AiCall,
    caller: Option<usize>,
) -> Option<()> {
    let partial = call.name == "TEAM_PARTIAL_USE_COMMANDBUTTON";
    let offset = usize::from(partial);
    let name = &call.parameters.get(offset)?.text;
    let button = &call.parameters.get(offset + 1)?.text;
    let native = if name == &rules.factions[state.faction].default_team {
        Some(game.team_membership.default_team(state.owner))
    } else {
        teams::named_team(game, rules, state, name, caller)
            .and_then(|team| state.teams[team].native_instance)
    };
    let Some(native) = native else {
        return Some(());
    };
    let Some(button) = game
        .command_buttons
        .buttons
        .iter()
        .position(|entry| entry.name == *button)
    else {
        // Original missing command buttons return without issuing an order.
        return Some(());
    };
    let members = game.team_membership.team_objects(native).to_vec();
    if partial {
        let members = members
            .into_iter()
            .filter(|&id| partial_admission(game, id, button))
            .collect::<Vec<_>>();
        let count = crate::skirmish::progression::integer_real(u32::try_from(members.len()).ok()?);
        let requested = (call.parameters.first()?.real / 100.0 * count).trunc();
        for (index, id) in members.into_iter().enumerate() {
            if crate::skirmish::progression::integer_real(u32::try_from(index).ok()?) >= requested {
                break;
            }
            execute_button(game, id, button)?;
        }
    } else {
        for id in game.materialize_native_group(&members) {
            execute_button(game, id, button)?;
        }
    }
    Some(())
}

fn partial_admission(game: &Skirmish, id: usize, button: usize) -> bool {
    if !matches!(
        game.command_buttons.buttons[button].command,
        crate::skirmish::command_button_hunt::Command::ObjectUpgrade
    ) {
        return false;
    }
    let Some(upgrade) = &game.command_buttons.buttons[button].upgrade else {
        return false;
    };
    let actor = &game.entities[id];
    game.catalog[actor.type_index].production.is_some()
        && !actor
            .queue
            .iter()
            .any(|entry| matches!(entry.item, crate::skirmish::ProductionItem::Upgrade(_)))
        && !game.object_has_upgrade(id, upgrade)
        && game.native_affected_by_upgrade(id, upgrade)
}

fn execute_button(game: &mut Skirmish, id: usize, button: usize) -> Option<()> {
    use crate::skirmish::command_button_hunt::Command;
    if game.object_disabled(id) {
        return Some(());
    }
    let button = &game.command_buttons.buttons[button];
    if matches!(button.command, Command::ObjectUpgrade) {
        let Some(upgrade) = &button.upgrade else {
            return Some(());
        };
        if let Some(index) = game.catalog[game.entities[id].type_index]
            .maintenance
            .research
            .iter()
            .position(|entry| entry.name == *upgrade)
        {
            game.queue_native_upgrade(id, index);
        }
        return Some(());
    }
    match button.name.as_str() {
        "Command_InitiateBattlePlanBombardment" => {
            game.choose_battle_plan(id, Plan::Bombardment);
        }
        "Command_InitiateBattlePlanHoldTheLine" => {
            game.choose_battle_plan(id, Plan::HoldTheLine);
        }
        "Command_InitiateBattlePlanSearchAndDestroy" => {
            game.choose_battle_plan(id, Plan::SearchAndDestroy);
        }
        "Command_ChinaInfantryHackerInternetHack" => {
            game.hack_internet_actor(id).ok();
        }
        _ => match button.command {
            Command::SwitchWeapon => {
                game.entities[id].weapon_set.current = button.weapon_slot;
                game.entities[id].weapon_set.lock = crate::skirmish::weapons::Lock::Permanent;
            }
            Command::SpecialPower => {
                if let Some(power) = &button.power {
                    let name = power.name.clone();
                    game.native_special_power(id, &name, None, None, true);
                }
            }
            _ => return None,
        },
    }
    Some(())
}

fn team_hunt_command(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &State,
    call: &AiCall,
    caller: Option<usize>,
) -> Option<()> {
    let name = &call.parameters.first()?.text;
    let button = &call.parameters.get(1)?.text;
    let native = if name == &rules.factions[state.faction].default_team {
        Some(game.team_membership.default_team(state.owner))
    } else {
        teams::named_team(game, rules, state, name, caller)
            .and_then(|team| state.teams[team].native_instance)
    };
    if let Some(native) = native {
        let members = game.team_membership.team_objects(native).to_vec();
        game.team_command_button_hunt(&members, button);
    }
    Some(())
}

// ScriptEngine handles this wait before dispatching ordinary sequential actions.
pub(super) fn button_ready(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &State,
    call: &AiCall,
    caller: Option<usize>,
) -> Option<bool> {
    let team = &call.parameters.get(1)?.text;
    let name = &call.parameters.get(2)?.text;
    let native = if team == &rules.factions[state.faction].default_team {
        Some(game.team_membership.default_team(state.owner))
    } else {
        teams::named_team(game, rules, state, team, caller)
            .and_then(|index| state.teams[index].native_instance)
    };
    let Some(native) = native else {
        return Some(false);
    };
    let Some(button) = game
        .command_buttons
        .buttons
        .iter()
        .find(|button| button.name == *name)
    else {
        return Some(false);
    };
    let power = button
        .power
        .as_ref()
        .map(|power| (power.name.clone(), power.kind));
    let upgrade = button.upgrade.clone();
    let all = call.name == "SKIRMISH_WAIT_FOR_COMMANDBUTTON_AVAILABLE_ALL";
    let members = game.team_membership.team_objects(native).to_vec();
    for id in members {
        if let Some((_, kind)) = &power {
            if !game.catalog[game.entities[id].type_index]
                .special_powers
                .iter()
                .any(|rules| {
                    crate::skirmish::special_ability::PowerType::parse(&rules.power_type)
                        == Some(*kind)
                })
            {
                continue;
            }
        } else if upgrade.is_none() {
            continue;
        }
        let ready = power.as_ref().is_some_and(|(name, _)| {
            game.special_power_percent(id, name).to_bits() == 1.0_f32.to_bits()
        }) || upgrade
            .as_ref()
            .is_some_and(|name| upgrade_ready(game, id, name));
        if ready != all {
            return Some(ready);
        }
    }
    Some(all)
}

fn upgrade_ready(game: &Skirmish, id: usize, name: &str) -> bool {
    !game.object_has_upgrade(id, name) && game.native_affected_by_upgrade(id, name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skirmish::{
        Faction, Kind, OpponentDifficulty, ProductionItem, maintenance::Research,
    };

    #[test]
    fn switch_weapon_upgrade_prerequisite_is_not_queued_as_research() {
        use crate::skirmish::{command_button_hunt::Command, weapons::Lock};
        let mut game = crate::skirmish::tests::game();
        let kind = game.type_for(1, Kind::Infantry).unwrap();
        let actor = game.spawn(kind, 1, [300.0, 300.0], true);
        let button = super::super::tests::register_button(
            &mut game,
            "Command_AmericaRangerSwitchToFlagBangGrenades",
            Some("Upgrade_AmericaRangerFlashBangGrenade"),
        );
        game.command_buttons.buttons[button].command = Command::SwitchWeapon;
        game.command_buttons.buttons[button].weapon_slot = 1;
        assert!(execute_button(&mut game, actor, button).is_some());
        assert_eq!(game.entities[actor].weapon_set.current, 1);
        assert!(matches!(
            game.entities[actor].weapon_set.lock,
            Lock::Permanent
        ));
        assert!(game.entities[actor].queue.is_empty());
    }

    #[test]
    fn partial_upgrade_uses_native_member_order_and_truncates_fraction() {
        let mut game = crate::skirmish::tests::game();
        let mut unit = crate::skirmish::tests::fixture_type(Faction::Gla, Kind::Factory);
        unit.command_set = "PartialCommands".into();
        unit.maintenance.research.push(Research {
            name: "Upgrade_Test".into(),
            cost: 50,
            frames: 60,
            player: false,
            sciences: Vec::new(),
            ignores_underpowered: false,
        });
        crate::skirmish::tests::register_behavior(&mut unit, "ArmorUpgrade", 0x80);
        unit.behavior_modules.last_mut().unwrap().upgrade.triggers = vec!["Upgrade_Test".into()];
        let kind = game.catalog.len();
        game.catalog.push(unit);
        let members: Vec<_> = (0_u16..3)
            .map(|index| {
                let offset = f32::from(index) * 50.0;
                game.spawn(kind, 1, [300.0 + offset, 300.0], true)
            })
            .collect();
        let button =
            super::super::tests::register_button(&mut game, "Command_Test", Some("Upgrade_Test"));
        let mut buttons = [None; 18];
        buttons[0] = Some(button);
        game.command_buttons
            .sets
            .insert("PartialCommands".into(), buttons);
        let rules = super::super::tests::rules(Vec::new());
        let state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
        let mut percent = super::super::tests::parameter("", 0);
        percent.real = 50.0;
        let call = super::super::tests::call(
            "TEAM_PARTIAL_USE_COMMANDBUTTON",
            vec![
                percent,
                super::super::tests::parameter("teamSkirmishGLA", 0),
                super::super::tests::parameter("Command_Test", 0),
            ],
        );
        let cash = game.players[1].cash;
        assert!(button_action(&mut game, &rules, &state, &call, None).is_some());
        assert_eq!(game.players[1].cash, cash - 50);
        assert!(game.entities[members[0]].queue.is_empty());
        assert!(game.entities[members[1]].queue.is_empty());
        assert!(matches!(
            game.entities[members[2]].queue[0].item,
            ProductionItem::Upgrade(0)
        ));
    }
}
