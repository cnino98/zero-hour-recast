use super::{Action, Layer, PromotionIcon, UiData, at, faction_index, selected_command, transport};
use crate::{control_bar::Command, playtest::Match};
use bevy::{prelude::*, ui::FocusPolicy, ui_render::ui_material::MaterialNode};

type OverlayFilter = (Without<Action>, Without<super::power_shortcuts::Tray>);

#[derive(Component)]
pub struct CommandOverlay {
    slot: usize,
    button: Entity,
    rank: bool,
}

pub(super) fn setup(commands: &mut Commands, data: &UiData, icons: &mut Assets<PromotionIcon>) {
    for slot in 1..=14 {
        let area = data.windows[&format!("ControlBar.wnd:ButtonCommand{slot:02}")];
        let button = commands
            .spawn((
                Button,
                Action::Slot(slot),
                Layer::Game,
                MaterialNode(icons.add(data.icon(&data.units[0].portrait))),
                at(area),
                ZIndex(5),
            ))
            .id();
        commands.spawn((
            CommandOverlay {
                slot,
                button,
                rank: false,
            },
            Layer::Game,
            data.image("Cameo_hilited"),
            at(area),
            FocusPolicy::Pass,
            ZIndex(7),
        ));
        commands.spawn((
            CommandOverlay {
                slot,
                button,
                rank: true,
            },
            Layer::Game,
            data.image("SSChevron1L"),
            at(area),
            FocusPolicy::Pass,
            ZIndex(6),
        ));
    }
}

pub(super) fn available(battle: &mut Match, command: &Command) -> bool {
    use crate::control_bar::CommandAction;
    if selection_disabled(battle, command) {
        return false;
    }
    if let Some(upgrade) = &command.required_upgrade
        && !battle
            .selected
            .iter()
            .any(|&id| required_upgrade_met(&battle.simulation, id, upgrade))
    {
        return false;
    }
    if let CommandAction::BattlePlan(_) = command.action {
        return battle
            .selected
            .first()
            .is_some_and(|&id| battle.simulation.can_choose_battle_plan(id));
    }
    if command.name == "Command_StrategyCenter_Stop" {
        return battle.selected.first().is_some_and(|&id| {
            battle.simulation.entities[id].battle_plan()
                == Some(generals_sim::skirmish::battle_plan::Plan::Bombardment)
        });
    }
    if let Some(ready) = targeted_ready(battle, command) {
        return ready;
    }
    if matches!(command.action, CommandAction::Stop)
        && let [id] = battle.selected.as_slice()
        && battle.simulation.is_garrison(*id)
        && battle.simulation.catalog[battle.simulation.entities[*id].type_index].faction
            == generals_sim::skirmish::Faction::Civilian
        && battle.simulation.passengers(*id).is_empty()
    {
        return false;
    }
    if matches!(command.action, CommandAction::HackInternet) {
        return battle.selected.iter().any(|&id| {
            battle
                .simulation
                .entities
                .get(id)
                .is_some_and(|actor| actor.hacking_condition().is_none())
        });
    }
    if let Some(available) = transport::available(battle, command.action) {
        return available;
    }
    if let CommandAction::SwitchWeapon(slot) = command.action {
        return battle
            .selected
            .iter()
            .any(|&id| battle.simulation.weapon_slot_present(id, slot));
    }
    if let CommandAction::Research(index) = command.action {
        return battle.selected.first().is_some_and(|&id| {
            crate::input::bomb_truck::payload_available(battle, id, index)
                .unwrap_or_else(|| battle.simulation.can_research(id, index))
        });
    }
    if matches!(command.action, CommandAction::Sell) {
        return battle
            .selected
            .first()
            .is_some_and(|&id| battle.simulation.can_sell(0, id));
    }
    if matches!(command.action, CommandAction::DetonateFake) {
        return battle
            .selected
            .iter()
            .any(|&id| battle.simulation.can_detonate_fake(0, id));
    }
    if let CommandAction::FireWeaponAtSelf(slot) = command.action {
        return (0..battle.selected.len()).any(|index| {
            let id = battle.selected[index];
            command
                .required_upgrade
                .as_ref()
                .is_none_or(|upgrade| required_upgrade_met(&battle.simulation, id, upgrade))
                && battle.simulation.player_weapon_ready(0, id, slot)
        });
    }
    if let Some(power) = command.action.power() {
        return battle
            .selected
            .iter()
            .any(|&caster| battle.simulation.can_use_power(caster, power));
    }
    let Some(index) = command.action.product() else {
        return true;
    };
    let game = &battle.simulation;
    if !game.prerequisites_met(0, index) || game.players[0].cash < game.build_cost(0, index) {
        return false;
    }
    // Construction needs no hangar. Production checks capacity only at a parking place.
    game.catalog[index].kind.is_building()
        || battle.selected.first().is_none_or(|&id| {
            game.catalog[game.entities[id].type_index].parking.is_none()
                || game.parking_available(id, index)
        })
}

fn required_upgrade_met(
    game: &generals_sim::skirmish::Skirmish,
    id: usize,
    upgrade: &crate::control_bar::RequiredUpgrade,
) -> bool {
    match upgrade {
        crate::control_bar::RequiredUpgrade::Player(name) => {
            game.has_upgrade(game.entities[id].owner, name)
        }
        crate::control_bar::RequiredUpgrade::Object(name) => game.object_has_upgrade(id, name),
    }
}

fn targeted_ready(battle: &mut Match, command: &Command) -> Option<bool> {
    use crate::control_bar::CommandAction;
    if !matches!(
        command.action,
        CommandAction::Capture
            | CommandAction::HelixBomb
            | CommandAction::Hack(_)
            | CommandAction::DisableBuilding
            | CommandAction::FireWeapon(_)
            | CommandAction::FireWeaponAtObject(_)
            | CommandAction::ClearMines(_)
            | CommandAction::SnipeVehicle(_)
            | CommandAction::BurtonKnife
            | CommandAction::BurtonCharge(_)
            | CommandAction::BurtonDetonate
            | CommandAction::BombTruckDisguise
            | CommandAction::BombTruckDetonate
            | CommandAction::Cleanup
    ) {
        return None;
    }
    Some((0..battle.selected.len()).any(|index| {
        let id = battle.selected[index];
        if command
            .required_upgrade
            .as_ref()
            .is_some_and(|upgrade| !required_upgrade_met(&battle.simulation, id, upgrade))
        {
            return false;
        }
        match command.action {
            CommandAction::Capture => {
                battle.simulation.capture_ready(id) && !finite_in_use(battle, id, 0)
            }
            CommandAction::HelixBomb => battle.simulation.helix_bomb_ready(id),
            CommandAction::Hack(ability) => {
                battle.simulation.finite_ability_ready(id, ability)
                    && !finite_in_use(battle, id, ability)
            }
            CommandAction::DisableBuilding => battle.simulation.disable_building_ready(id),
            CommandAction::FireWeapon(slot) => battle.simulation.location_weapon_ready(id, slot),
            CommandAction::FireWeaponAtObject(slot) => {
                battle.simulation.player_weapon_ready(0, id, slot)
            }
            CommandAction::ClearMines(slot) => battle.simulation.mine_clearing_ready(id, slot),
            CommandAction::SnipeVehicle(slot) => battle.simulation.pilot_weapon_ready(id, slot),
            CommandAction::BurtonKnife => battle.simulation.burton_knife_ready(id),
            CommandAction::BurtonCharge(charge) => {
                battle.simulation.burton_charge_ready(id, charge)
            }
            CommandAction::BurtonDetonate => battle.simulation.burton_can_detonate(id),
            CommandAction::BombTruckDisguise => battle.simulation.bomb_truck_disguise_ready(id),
            CommandAction::BombTruckDetonate => battle.simulation.can_detonate_bomb_truck(0, id),
            CommandAction::Cleanup => battle.simulation.cleanup_ready(id),
            _ => unreachable!("targeted command"),
        }
    }))
}

fn finite_in_use(battle: &Match, id: usize, ability: usize) -> bool {
    battle.simulation.capture_in_use(id)
        && battle.simulation.entities[id].finite_ability_index() == ability
}

fn selection_disabled(battle: &Match, command: &Command) -> bool {
    use crate::control_bar::CommandAction;
    !matches!(
        command.action,
        CommandAction::Sell
            | CommandAction::Evacuate
            | CommandAction::ExitContainer(_)
            | CommandAction::Stop
            | CommandAction::Rally
            | CommandAction::SwitchWeapon(_)
            | CommandAction::Research(_)
    ) && !battle.selected.is_empty()
        && battle.selected.iter().all(|&id| {
            let actor = &battle.simulation.entities[id];
            if command.action.power().is_some() {
                battle.simulation.object_disabled(id)
            } else {
                actor.hacked() || actor.paralyzed() || actor.subdued()
            }
        })
}

pub(super) fn visible(battle: &Match, command: &Command) -> bool {
    match command.action {
        crate::control_bar::CommandAction::ExitContainer(slot) => transport::visible(battle, slot),
        crate::control_bar::CommandAction::Produce(index) => !matches!(
            battle.simulation.catalog[index].build_rules.status,
            generals_sim::skirmish::Buildable::No | generals_sim::skirmish::Buildable::OnlyByAi
        ),
        _ => true,
    }
}

pub fn update(
    battle: ResMut<Match>,
    data: Res<UiData>,
    mut icons: ResMut<Assets<PromotionIcon>>,
    mut buttons: Query<
        (&Action, &MaterialNode<PromotionIcon>, &mut Node),
        Without<super::power_shortcuts::Tray>,
    >,
    interactions: Query<&Interaction, With<Action>>,
    mut overlays: Query<(&CommandOverlay, &mut ImageNode, &mut Node), OverlayFilter>,
    powers: (
        Query<(&super::power_shortcuts::Tray, &mut Node), Without<Action>>,
        super::superweapon_timers::View,
    ),
) {
    let battle = battle.into_inner();
    let data = data.into_inner();
    let (mut trays, countdown) = powers;
    countdown.update(battle, data);
    for (tray, mut node) in &mut trays {
        super::power_shortcuts::update_tray(battle, data, tray, &mut node);
    }
    for (action, handle, mut node) in &mut buttons {
        if let Action::PowerShortcut { faction, slot } = *action {
            super::power_shortcuts::update_button(
                battle, data, faction, slot, &mut icons, handle, &mut node,
            );
            continue;
        }
        let Action::Slot(slot) = *action else {
            continue;
        };
        let command = selected_command(battle, data, slot);
        node.reborrow()
            .map_unchanged(|node| &mut node.display)
            .set_if_neq(if battle.started && command.is_some() {
                Display::Flex
            } else {
                Display::None
            });
        let Some(command) = command else { continue };
        if icons.get(&handle.0).is_none() {
            continue;
        }
        let image = command_image(battle, data, command);
        // Native setControlCommand changes an image only when the command has
        // one. A null authored image retains the button's previous artwork.
        let mut icon = if image.is_empty() {
            icons.get(&handle.0).expect("existing command icon").clone()
        } else {
            data.icon(image)
        };
        update_state(&mut icon, battle, data, command);
        super::promotion_icon::update(&mut icons, &handle.0, icon);
    }
    for (overlay, mut image, mut node) in &mut overlays {
        let command = selected_command(battle, data, overlay.slot);
        if overlay.rank {
            let rank = passenger_rank(battle, command);
            node.reborrow()
                .map_unchanged(|node| &mut node.display)
                .set_if_neq(if rank.is_some() {
                    Display::Flex
                } else {
                    Display::None
                });
            if let Some(rank) = rank {
                super::set_image(&mut image, data.image(rank));
            }
            continue;
        }
        let interaction = interactions
            .get(overlay.button)
            .copied()
            .unwrap_or(Interaction::None);
        let checked = command.is_some_and(|command| match command.action {
            crate::control_bar::CommandAction::SwitchWeapon(slot) => {
                !battle.selected.is_empty()
                    && battle
                        .selected
                        .iter()
                        .all(|&id| battle.simulation.entities[id].weapon_slot() == slot)
            }
            crate::control_bar::CommandAction::Overcharge => battle
                .selected
                .iter()
                .any(|&id| battle.simulation.entities[id].overcharge_active()),
            crate::control_bar::CommandAction::BattlePlan(plan) => {
                battle.selected.first().is_some_and(|&id| {
                    battle.simulation.entities[id].battle_plan_desired() == Some(plan)
                })
            }
            _ => false,
        });
        let visible = command.is_some_and(|command| available(battle, command))
            && (checked || interaction != Interaction::None);
        node.reborrow()
            .map_unchanged(|node| &mut node.display)
            .set_if_neq(if visible {
                Display::Flex
            } else {
                Display::None
            });
        super::set_image(
            &mut image,
            data.image(if checked || interaction == Interaction::Pressed {
                "Cameo_push"
            } else {
                "Cameo_hilited"
            }),
        );
    }
}

fn passenger_rank(battle: &Match, command: Option<&Command>) -> Option<&'static str> {
    command.and_then(|command| match command.action {
        crate::control_bar::CommandAction::ExitContainer(slot) => {
            let rider = transport::passenger(battle, slot)?;
            match battle.simulation.entities[rider].veterancy {
                1 => Some("SSChevron1L"),
                2 => Some("SSChevron2L"),
                3 => Some("SSChevron3L"),
                _ => None,
            }
        }
        _ => None,
    })
}

fn update_state(icon: &mut PromotionIcon, battle: &mut Match, data: &UiData, command: &Command) {
    if command.required_upgrade.as_ref().is_some_and(|upgrade| {
        !battle
            .selected
            .iter()
            .any(|&id| required_upgrade_met(&battle.simulation, id, upgrade))
    }) {
        icon.state.x = 1.0;
        return;
    }
    weapon_reload_clock(icon, battle, data, command.action);
    if let Some(power) = command.action.power() {
        let (gray, clock) = capture_clock(battle.selected.iter().copied().map(|id| {
            let required = command
                .required_upgrade
                .as_ref()
                .is_none_or(|upgrade| required_upgrade_met(&battle.simulation, id, upgrade));
            let restricted = battle.simulation.object_disabled(id);
            let progress = required.then(|| battle.simulation.power_progress(id, power));
            (progress, restricted)
        }));
        icon.state.x = if gray { 1.0 } else { 0.0 };
        if let Some(percent) = clock {
            icon.state.z = percent;
            icon.clock_color =
                data.schemes[faction_index(battle.simulation.players[0].faction)].clock_color;
        }
    } else if let Some(ability) = match command.action {
        crate::control_bar::CommandAction::Capture => Some(0),
        crate::control_bar::CommandAction::Hack(ability) => Some(ability),
        _ => None,
    } {
        let mut clocks = Vec::new();
        for index in 0..battle.selected.len() {
            let id = battle.selected[index];
            let actor = &battle.simulation.entities[id];
            let available = battle.simulation.catalog[actor.type_index].behavior.special_abilities.iter()
                .filter_map(|rules| rules.power.as_ref()).any(|power| matches!((ability, power.kind),
                    (0, generals_sim::skirmish::special_ability::PowerType::SpecialInfantryCaptureBuilding
                        | generals_sim::skirmish::special_ability::PowerType::SpecialBlacklotusCaptureBuilding)
                    | (1, generals_sim::skirmish::special_ability::PowerType::SpecialBlacklotusDisableVehicleHack)
                    | (2, generals_sim::skirmish::special_ability::PowerType::SpecialBlacklotusStealCashHack)));
            if !available {
                continue;
            }
            let required = command
                .required_upgrade
                .as_ref()
                .is_none_or(|upgrade| required_upgrade_met(&battle.simulation, id, upgrade));
            let disabled = actor.hacked() || actor.paralyzed() || actor.subdued();
            let progress = battle.simulation.finite_ability_progress(id, ability);
            clocks.push((
                required.then_some(progress),
                disabled || (progress >= 1.0 && finite_in_use(battle, id, ability)),
            ));
        }
        let (gray, clock) = capture_clock(clocks.into_iter());
        icon.state.x = if gray { 1.0 } else { 0.0 };
        if let Some(percent) = clock {
            icon.state.z = percent;
            icon.clock_color =
                data.schemes[faction_index(battle.simulation.players[0].faction)].clock_color;
        }
    } else if matches!(command.action, crate::control_bar::CommandAction::HelixBomb) {
        let selected = battle.selected.clone();
        let clocks: Vec<_> = selected
            .into_iter()
            .filter_map(|id| {
                let progress = battle.simulation.helix_bomb_percent(id)?;
                let actor = &battle.simulation.entities[id];
                Some((
                    command
                        .required_upgrade
                        .as_ref()
                        .is_none_or(|upgrade| required_upgrade_met(&battle.simulation, id, upgrade))
                        .then_some(progress),
                    actor.hacked()
                        || actor.paralyzed()
                        || actor.subdued()
                        || (progress >= 1.0 && !battle.simulation.helix_bomb_ready(id)),
                ))
            })
            .collect();
        let (gray, clock) = capture_clock(clocks.into_iter());
        icon.state.x = if gray { 1.0 } else { 0.0 };
        if let Some(percent) = clock {
            icon.state.z = percent;
            icon.clock_color =
                data.schemes[faction_index(battle.simulation.players[0].faction)].clock_color;
        }
    } else if !available(battle, command) && command.name != "Command_StructureExit" {
        // Source DOZER_CONSTRUCT and UNIT_BUILD both return COMMAND_RESTRICTED
        // for missing prerequisites or money, selecting disabled grayscale.
        icon.state.x = 1.0;
    }
}

fn weapon_reload_clock(
    icon: &mut PromotionIcon,
    battle: &mut Match,
    data: &UiData,
    action: crate::control_bar::CommandAction,
) {
    let reload_slot = match action {
        crate::control_bar::CommandAction::SnipeVehicle(slot)
        | crate::control_bar::CommandAction::ClearMines(slot) => Some(slot),
        crate::control_bar::CommandAction::BurtonKnife => Some(1),
        _ => None,
    };
    if let Some(slot) = reload_slot
        && let Some(progress) = {
            let simulation = &mut battle.simulation;
            battle
                .selected
                .iter()
                .filter_map(|&id| simulation.weapon_button_reload_progress(id, slot))
                .max_by(f32::total_cmp)
        }
    {
        icon.state.z = (progress * 100.0).trunc();
        icon.clock_color =
            data.schemes[faction_index(battle.simulation.players[0].faction)].clock_color;
    }
}

// ControlBarMultiSelect evaluates in selection order. Its clock is the final
// not-ready evaluation, while any available object enables the shared button.
fn capture_clock(entries: impl Iterator<Item = (Option<f32>, bool)>) -> (bool, Option<f32>) {
    let mut available = false;
    let mut not_ready = false;
    let mut clock = None;
    for (progress, restricted) in entries {
        not_ready = false;
        if let Some(progress) = progress {
            if progress < 1.0 {
                clock = Some((progress * 100.0).trunc());
                not_ready = !restricted;
            } else if !restricted {
                available = true;
            }
        }
    }
    (!available && !not_ready, clock)
}

pub(super) fn command_image<'a>(battle: &Match, data: &'a UiData, command: &'a Command) -> &'a str {
    if matches!(
        command.action,
        crate::control_bar::CommandAction::ExitContainer(_)
    ) {
        return transport::image(battle, data, command);
    }
    winning_science(battle, data, command).map_or(&command.image, |button| &button.image)
}

fn winning_science<'a>(
    battle: &Match,
    data: &'a UiData,
    command: &Command,
) -> Option<&'a crate::control_bar::ScienceButton> {
    let player = &battle.simulation.players[0];
    // populateContextCommand stops at the first unowned science in the ordered list.
    let best = command
        .sciences
        .iter()
        .take_while(|science| player.has_science(science))
        .last();
    best.and_then(|science| {
        data.promotions.buttons[data.source_faction_index(player.faction)]
            .iter()
            .find(|button| &button.science == science)
    })
}

pub(super) fn power_text<'a>(
    battle: &Match,
    data: &'a UiData,
    command: &'a Command,
) -> (&'a str, &'a str, Option<usize>) {
    winning_science(battle, data, command).map_or(
        (&command.label, &command.description, command.label_hotkey),
        |button| (&button.label, &button.description, button.label_hotkey),
    )
}

#[cfg(test)]
mod capture_tests {
    use super::capture_clock;

    #[test]
    fn native_selection_order_retains_last_clock_even_when_another_unit_is_ready() {
        let (gray, clock) = capture_clock([(Some(0.8), false), (Some(0.2), false)].into_iter());
        assert!(!gray);
        assert_eq!(clock.map(f32::to_bits), Some(20.0_f32.to_bits()));
        let (gray, clock) = capture_clock([(Some(0.2), false), (Some(1.0), false)].into_iter());
        assert!(!gray);
        assert_eq!(clock.map(f32::to_bits), Some(20.0_f32.to_bits()));
        let (gray, clock) = capture_clock([(Some(0.2), false), (Some(1.0), true)].into_iter());
        assert!(gray);
        assert_eq!(clock.map(f32::to_bits), Some(20.0_f32.to_bits()));
        let (gray, clock) = capture_clock([(None, false)].into_iter());
        assert!(gray);
        assert!(clock.is_none());
    }
}

#[cfg(all(test, local_validation))]
mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/command_icons/tests.rs"
    ));
}
