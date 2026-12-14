//! Control-bar selection, menu admission and command dispatch.
use super::{
    Action, CameraRig, Command, CommandAction, CommandMode, Confirmation, Dropdown, Match, Menu,
    Mouse, Page, PowerAim, PowerCommand, PromotionTransition, ReleaseButton, ResultsScreen,
    SOURCE_TO_RENDER, UiData, cancellation, command_icons, faction_index, menu, observer,
    ocl_timer, options, overcharge_selected, power_shortcuts, promotions, release_input,
    replay_controls, transport,
};
use bevy::prelude::*;

pub fn control_bar_index(game: &generals_sim::skirmish::Skirmish) -> usize {
    if game.player_active(0) && game.slots[0].difficulty.is_none() {
        faction_index(game.players[0].faction)
    } else {
        3
    }
}

pub fn selected_command<'a>(battle: &Match, data: &'a UiData, slot: usize) -> Option<&'a Command> {
    if !battle.local_player_active() {
        return None;
    }
    let mut common: Option<&Command> = None;
    let mut first = true;
    for &id in &battle.selected {
        let unit = battle.simulation.entities.get(id)?;
        // ControlBarMultiSelect excludes the selected Mob members from its buttons.
        if battle.simulation.catalog[unit.type_index]
            .progression
            .ignored_in_gui
        {
            continue;
        }
        if !unit.complete()
            || (unit.owner != 0
                && !(unit.owner == battle.simulation.neutral_owner()
                    && data.units.get(unit.type_index)?.structure_inventory))
            || (unit.masked() && !unit.spawn_nexus())
        {
            return None;
        }
        let candidate = data
            .commands(&battle.simulation, id)
            .iter()
            .find(|command| command.slot == slot)
            .filter(|command| command_icons::visible(battle, command))
            .filter(|command| power_science_visible(battle, id, command));
        if first {
            common = candidate.filter(|command| battle.selected.len() == 1 || command.multi_select);
            first = false;
        } else {
            // ControlBarMultiSelect::addCommonCommands preserves attack-move if
            // any selected unit offers it; other slots require the same button.
            let attack_move = candidate
                .is_some_and(|command| matches!(command.action, CommandAction::AttackMove))
                || common
                    .is_some_and(|command| matches!(command.action, CommandAction::AttackMove));
            if attack_move && common.is_none() {
                common = candidate;
            } else if !attack_move
                && candidate.map(|command| &command.name) != common.map(|command| &command.name)
            {
                common = None;
            }
        }
    }
    common
}

pub(super) fn power_science_visible(battle: &Match, caster: usize, command: &Command) -> bool {
    let Some(power) = command.action.power() else {
        return true;
    };
    let actor = &battle.simulation.entities[caster];
    let unit = &battle.simulation.catalog[actor.type_index];
    let science = unit
        .special_powers
        .iter()
        .find(|rules| rules.name == power)
        .map_or_else(
            || command.sciences.first().map_or("", String::as_str),
            |rules| &rules.required_science,
        );
    science.is_empty()
        || science.eq_ignore_ascii_case("NONE")
        || battle.simulation.players[actor.owner].has_science(science)
}

pub(super) type ButtonState<'a> = (
    Entity,
    Ref<'a, Interaction>,
    &'a Action,
    Option<&'a mut ImageNode>,
    Option<&'a ReleaseButton>,
);

pub(super) fn menu_action_allowed(menu: &Menu, action: &Action) -> bool {
    if menu.library_open() {
        return matches!(action, Action::Library(_));
    }
    // Combo selection hides the native list immediately. A later queued UP
    // in the same display frame cannot select another row of that closed list.
    let dropdown = match *action {
        Action::ChooseFaction { slot, .. } => Some(Dropdown::Faction(slot)),
        Action::ChooseOpponent { slot, .. } => Some(Dropdown::Player(slot)),
        Action::ChooseTeam { slot, .. } => Some(Dropdown::Team(slot)),
        Action::ChooseColor { slot, .. } => Some(Dropdown::Color(slot)),
        Action::ChooseStartingCash(_) => Some(Dropdown::StartingCash),
        _ => None,
    };
    if dropdown.is_some_and(|dropdown| menu.open != Some(dropdown)) {
        return false;
    }
    if matches!(
        menu.confirmation,
        Some(Confirmation::MapUnavailable | Confirmation::TooManyPlayers)
    ) && !matches!(action, Action::CancelConfirmation | Action::Modal)
    {
        return false;
    }
    if menu.confirmation == Some(Confirmation::QuitGame)
        && !matches!(
            action,
            Action::ConfirmExitGame | Action::CancelConfirmation | Action::Modal
        )
    {
        return false;
    }
    !menu.options_open
        || matches!(
            action,
            Action::OptionsBack
                | Action::Graphics(_)
                | Action::OptionsAccept
                | Action::OptionsDefaults
                | Action::OptionsAlternate
                | Action::OptionsRetaliation
                | Action::OptionsDoubleClickAttackMove
        )
}

pub(super) fn button_actions(
    query: &mut Query<ButtonState<'_>>,
    releases: &mut release_input::Releases,
) -> Vec<(Entity, bool)> {
    let mut actions: Vec<_> = query
        .iter_mut()
        .filter_map(|(entity, interaction, _, _, _)| {
            interaction.is_changed().then_some((entity, false))
        })
        .collect();
    actions.extend(
        releases
            .take_clicks_for(|entity| query.get(entity).is_ok())
            .into_iter()
            .map(|entity| (entity, true)),
    );
    actions
}

pub(super) type MenuOverlays<'w> = (
    Option<ResMut<'w, crate::content::map_selection::MapSelection>>,
    Option<Res<'w, crate::playtest_view::Capture>>,
    Option<ResMut<'w, options::Editor>>,
);

pub(super) type ButtonControls<'w> = (
    ResMut<'w, ButtonInput<MouseButton>>,
    ResMut<'w, Mouse>,
    ResMut<'w, release_input::Releases>,
    Option<ResMut<'w, replay_controls::Controls>>,
);

pub fn buttons(
    mut query: Query<ButtonState<'_>>,
    ui: (
        Res<UiData>,
        ResMut<PromotionTransition>,
        ResMut<crate::source_audio::SourceAudio>,
        ResMut<ResultsScreen>,
    ),
    state: (ResMut<Menu>, ResMut<Match>, ResMut<CameraRig>),
    input: ButtonControls<'_>,
    map_state: MenuOverlays<'_>,
) {
    let (mut menu, mut battle, mut rig) = state;
    let (mut mouse, mut pointer, mut releases, mut controls) = input;
    let (mut maps, capture, mut options) = map_state;
    let capture = capture.map(Res::into_inner);
    let (data, mut transition, mut audio, mut results) = ui;
    let data = data.into_inner();
    let pressed = mouse.just_pressed(MouseButton::Left);
    for (entity, released) in button_actions(&mut query, &mut releases) {
        let Ok((_, interaction, action, image, release)) = query.get_mut(entity) else {
            continue;
        };
        if !menu_action_allowed(&menu, action) {
            continue;
        }
        // SkirmishMapSelectMenu keeps the original Back visible but disabled.
        if maps.as_deref().is_some_and(|maps| {
            (maps.open && matches!(action, Action::MainMenu))
                || (matches!(action, Action::Start)
                    && !maps.maps[maps.current].admission.is_verified())
        }) {
            continue;
        }
        if battle.started && battle.simulation.end_game_at.is_some() && !results.scores() {
            continue;
        }
        if !released
            && (if release.is_some() {
                releases.pressed(entity)
            } else {
                pressed && *interaction == Interaction::Pressed
            })
            && button_enabled(action, &mut battle, &menu, data, &pointer)
        {
            play_press_sound(action, &mut audio);
        }
        if let Some(mut image) = image {
            image.color = if *interaction == Interaction::Hovered
                && button_enabled(action, &mut battle, &menu, data, &pointer)
                && !matches!(action, Action::Observe(_))
            {
                Color::srgb(1.15, 1.15, 1.15)
            } else {
                Color::WHITE
            };
        }
        let activated = if release.is_some() {
            released
        } else {
            interaction.is_changed() && *interaction == Interaction::Pressed
        };
        if !activated {
            continue;
        }
        if matches!(action, Action::ToggleDropdown(_))
            && button_enabled(action, &mut battle, &menu, data, &pointer)
        {
            audio.ui("GUIClick");
        }
        // Closing the source pause window must not also click the world behind it.
        mouse.clear_just_pressed(MouseButton::Left);
        mouse.clear_just_released(MouseButton::Left);
        if matches!(action, Action::ConfirmRestart) && battle.commands.journal.replaying() {
            if let Some(controls) = controls.as_deref_mut() {
                controls.request_restart(battle.generation);
            }
            menu.clear_confirmation();
            continue;
        }
        if matches!(action, Action::ConfirmMenu) && menu.confirmation == Some(Confirmation::Exit) {
            results.enter(&mut battle, 120);
            menu.clear_confirmation();
            continue;
        }
        if matches!(action, Action::Start | Action::ConfirmRestart) {
            results.elapsed = None;
        }
        if matches!(action, Action::Start | Action::MainMenu)
            && matches!(menu.page, Page::Skirmish)
            && capture.is_none_or(|capture| !capture.is_pending())
        {
            menu.save(data, &battle);
        }
        if options
            .as_deref_mut()
            .is_some_and(|editor| options::activate(action, editor))
        {
            continue;
        }
        if maps
            .as_deref_mut()
            .is_some_and(|maps| maps.activate(action))
            || observer::activate(action, &mut battle)
            || menu::activate(action, &mut menu, &mut battle, data)
            || promotions::activate(action, data, &mut battle, &mut transition)
            || cancellation::activate(action, &mut battle)
        {
            continue;
        }
        gameplay_button(action, &mut battle, &mut pointer, &mut rig, &mut menu, data);
    }
}

pub(super) fn play_press_sound(action: &Action, audio: &mut crate::source_audio::SourceAudio) {
    match action {
        Action::ToggleDropdown(_) => {}
        Action::PowerShortcut { .. } => audio.ui("GUIGenShortcutClick"),
        _ => audio.ui("GUIClick"),
    }
}

pub(super) fn gameplay_button(
    action: &Action,
    battle: &mut Match,
    pointer: &mut Mouse,
    rig: &mut CameraRig,
    menu: &mut Menu,
    data: &UiData,
) {
    match *action {
        Action::Slot(slot) => {
            if battle.started
                && !battle.paused
                && let Some(command) = selected_command(battle, data, slot)
                && command_icons::available(battle, command)
            {
                dispatch_command(battle, pointer, command.action);
            }
        }
        Action::OclTimer => {
            if !battle.paused
                && let Some(command) = ocl_timer::command(battle, data)
                && command_icons::available(battle, command)
            {
                dispatch_command(battle, pointer, command.action);
            }
        }
        Action::PowerShortcut { faction, slot } => {
            power_shortcuts::activate(battle, pointer, data, faction, slot);
        }
        Action::Worker => select_idle_worker(battle, rig, pointer, menu),
        _ => {}
    }
}

pub(super) fn select_idle_worker(
    battle: &mut Match,
    rig: &mut CameraRig,
    pointer: &mut Mouse,
    menu: &mut Menu,
) {
    if let Some(id) = pointer.next_idle_worker(&battle.selected) {
        // ControlBarSystem's idle-worker action calls HideQuitMenu.
        battle.paused = false;
        menu.clear_confirmation();
        let worker = &battle.simulation.entities[id];
        rig.focus = Vec2::from_array(worker.position) * SOURCE_TO_RENDER;
        battle.select_objects(&[id], true);
        pointer.selection_voice(battle);
    }
}

pub(super) fn button_enabled(
    action: &Action,
    battle: &mut Match,
    menu: &Menu,
    data: &UiData,
    pointer: &Mouse,
) -> bool {
    match *action {
        Action::Modal | Action::CloseDropdown => false,
        Action::ToggleDropdown(dropdown) => menu.enabled(dropdown),
        Action::ChooseColor { slot, color } => menu.color_available(slot, color),
        Action::Slot(slot) => selected_command(battle, data, slot)
            .is_some_and(|command| command_icons::available(battle, command)),
        Action::OclTimer => ocl_timer::command(battle, data)
            .is_some_and(|command| command_icons::available(battle, command)),
        Action::PowerShortcut { faction, slot } => power_shortcuts::available(battle, data, faction, slot),
        Action::Science { faction, index } => battle
            .simulation
            .can_purchase_science(0, &data.promotions.buttons[faction][index].science),
        Action::Worker => battle.resource_owner().is_some() && !pointer.idle_workers.is_empty(),
        Action::Promotions => battle.local_player_active(),
        Action::CancelConstruction => cancellation::foundation(battle).is_some(),
        Action::CancelUpgrade(binding) => binding.is_some_and(|(producer, index)| {
            battle.simulation.entities.get(producer).is_some_and(|actor| actor.alive() && actor.owner == 0
                && actor.queue.iter().any(|entry| matches!(entry.item, generals_sim::skirmish::ProductionItem::Upgrade(value) if value == index)))
        }),
        Action::CancelProduction(binding) => binding.is_some_and(|(producer, id)| {
            cancellation::queued_entry(battle, producer, id).is_some()
        }),
        _ => true,
    }
}

pub fn dispatch_command(battle: &mut Match, mouse: &mut Mouse, action: CommandAction) {
    if battle.commands.journal.replaying() && !battle.commands.executing {
        return;
    }
    mouse.pending_command = CommandMode::Normal;
    if lotus_targeting(battle, mouse, action) {
        return;
    }
    if queue_command(battle, mouse, action) {
        return;
    }
    execute_command(battle, mouse, action);
}

pub fn execute_command(battle: &mut Match, mouse: &mut Mouse, action: CommandAction) {
    match action {
        CommandAction::Produce(product) => product_order(battle, mouse, product),
        CommandAction::DetonateFake => {
            for id in battle.command_message_members() {
                if let Err(error) = battle.simulation.detonate_fake(0, id) {
                    eprintln!("Fake-building detonation rejected: {error}");
                }
            }
        }
        CommandAction::BattlePlan(plan) => {
            battle.placing = None;
            if let Some(&id) = battle.selected.first() {
                drop(battle.command_message_members());
                battle.simulation.choose_battle_plan(id, plan);
            }
        }
        CommandAction::Evacuate | CommandAction::ExitContainer(_) => {
            battle.placing = None;
            transport::dispatch(battle, mouse, action);
        }
        CommandAction::SwitchWeapon(slot) => switch_weapon(battle, mouse, slot),
        CommandAction::HackInternet => hack_internet(battle, mouse),
        CommandAction::Overcharge => overcharge_selected(battle),
        CommandAction::CarBomb
        | CommandAction::Hijack
        | CommandAction::HelixBomb
        | CommandAction::Sabotage
        | CommandAction::DisableBuilding
        | CommandAction::Hack(_)
        | CommandAction::AttackMove
        | CommandAction::CombatDrop
        | CommandAction::Guard
        | CommandAction::GuardFlying
        | CommandAction::Rally
        | CommandAction::Capture
        | CommandAction::FireWeaponAtObject(_) => {
            battle.placing = None;
            mouse.pending_command = command_target_mode(action);
        }
        CommandAction::FireWeapon(slot) => target_location_weapon(battle, mouse, slot),
        CommandAction::FireWeaponAtSelf(slot) => {
            battle.placing = None;
            mouse.pending_command = CommandMode::Normal;
            let members = battle.command_message_members();
            if let Err(error) = battle
                .simulation
                .group_fire_weapon_at_self(0, &members, slot)
            {
                eprintln!("Self-position weapon rejected: {error}");
            }
        }
        CommandAction::ClearMines(slot) => {
            crate::input::contamination::mine_mode(battle, mouse, slot);
        }
        CommandAction::CashHack
        | CommandAction::EmergencyRepair
        | CommandAction::SpectreGunship
        | CommandAction::AirForceSpectreGunship
        | CommandAction::NativePower(_) => {
            let power = action.power_command().expect("power action");
            if let Some(caster) = battle
                .selected
                .iter()
                .copied()
                .find(|&caster| battle.simulation.can_use_power(caster, power.name))
            {
                if power.name == "SpecialAbilityBoobyTrap" {
                    mouse.voices.push(crate::source_audio::VoiceRequest::new(
                        &battle.simulation,
                        &[caster],
                        crate::source_audio::Voice::BoobyTrapMode,
                        false,
                    ));
                }
                dispatch_power(battle, mouse, caster, power, false);
            }
        }
        CommandAction::Stop => stop_selected(battle),
        CommandAction::Research(index) => research_order(battle, mouse, index),
        CommandAction::Sell => {
            for id in battle.command_message_members() {
                if let Err(error) = battle.simulation.sell(0, id) {
                    eprintln!("Sell command rejected: {error}");
                }
            }
        }
        CommandAction::CancelConstruction => {
            cancellation::activate(&Action::CancelConstruction, battle);
        }
        CommandAction::LaserLock
        | CommandAction::BurtonKnife
        | CommandAction::BurtonCharge(_)
        | CommandAction::BurtonDetonate
        | CommandAction::BombTruckDisguise
        | CommandAction::BombTruckDetonate
        | CommandAction::SnipeVehicle(_)
        | CommandAction::Cleanup => dispatch_unit_command(battle, mouse, action),
    }
}

pub(super) fn queue_command(battle: &mut Match, mouse: &mut Mouse, action: CommandAction) -> bool {
    if !battle.commands.executing
        && let CommandAction::ExitContainer(slot) = action
    {
        battle.placing = None;
        if let Some(passenger) = transport::passenger(battle, slot)
            && crate::input::locally_controlled(battle, passenger)
        {
            crate::input::commands::enqueue(
                battle,
                Some(mouse),
                crate::input::commands::Kind::ExitContainer(passenger),
            );
        }
        return true;
    }
    if !battle.commands.executing
        && let CommandAction::Research(index) = action
    {
        queue_research(battle, mouse, index);
        return true;
    }
    if !battle.commands.executing && matches!(action, CommandAction::CancelConstruction) {
        cancellation::activate(&Action::CancelConstruction, battle);
        return true;
    }
    let world_action = !matches!(action, CommandAction::Produce(product) if battle.simulation.catalog[product].kind.is_building());
    if !battle.commands.executing
        && world_action
        && matches!(
            action,
            CommandAction::Produce(_)
                | CommandAction::DetonateFake
                | CommandAction::Overcharge
                | CommandAction::FireWeaponAtSelf(_)
                | CommandAction::BattlePlan(_)
                | CommandAction::Evacuate
                | CommandAction::ExitContainer(_)
                | CommandAction::SwitchWeapon(_)
                | CommandAction::HackInternet
                | CommandAction::Stop
                | CommandAction::Research(_)
                | CommandAction::Sell
                | CommandAction::CancelConstruction
                | CommandAction::BurtonDetonate
                | CommandAction::BombTruckDetonate
        )
    {
        if matches!(
            action,
            CommandAction::BattlePlan(_)
                | CommandAction::Evacuate
                | CommandAction::ExitContainer(_)
        ) {
            battle.placing = None;
        }
        crate::input::commands::enqueue(
            battle,
            Some(mouse),
            crate::input::commands::Kind::Action(action),
        );
        return true;
    }
    if !battle.commands.executing
        && let CommandAction::ClearMines(slot) = action
    {
        let mut accepted = false;
        for index in 0..battle.selected.len() {
            let id = battle.selected[index];
            accepted |= crate::input::locally_controlled(battle, id)
                && battle.simulation.mine_clearing_ready(id, slot);
        }
        if accepted {
            crate::input::commands::enqueue(
                battle,
                Some(mouse),
                crate::input::commands::Kind::Action(action),
            );
            battle.placing = None;
            mouse.pending_command = CommandMode::ClearMines(slot);
        }
        return true;
    }
    false
}

pub(super) fn queue_research(battle: &mut Match, mouse: &mut Mouse, index: usize) {
    if let Some(&producer) = battle.selected.first() {
        let kind = battle.simulation.entities[producer].type_index;
        if let Some(upgrade) = battle.simulation.catalog[kind]
            .maintenance
            .research
            .get(index)
        {
            let name = upgrade.name.clone();
            let voice = match name.as_str() {
                "Upgrade_GLABombTruckBioBomb" => {
                    Some(crate::source_audio::Voice::BombTruckBioBombMode)
                }
                "Upgrade_GLABombTruckHighExplosiveBomb" => {
                    Some(crate::source_audio::Voice::BombTruckHighExplosiveMode)
                }
                _ => None,
            };
            if let Some(voice) = voice {
                mouse.voices.push(crate::source_audio::VoiceRequest::new(
                    &battle.simulation,
                    battle.command_drawables(),
                    voice,
                    false,
                ));
            }
            crate::input::commands::enqueue(
                battle,
                Some(mouse),
                crate::input::commands::Kind::Research(name),
            );
        }
    }
}

pub(super) fn dispatch_power(
    battle: &mut Match,
    mouse: &mut Mouse,
    caster: usize,
    command: PowerCommand,
    specific_source: bool,
) {
    battle.placing = None;
    mouse.pending_command = CommandMode::Normal;
    match command.aim {
        PowerAim::Immediate => {
            crate::input::cast_command_power(
                battle,
                caster,
                command.name,
                || generals_sim::skirmish::PowerTarget::None,
                specific_source,
            );
        }
        PowerAim::Construct(kind) => {
            battle.placing = Some(crate::input::placement::Placement::special_power(
                kind,
                caster,
                battle.simulation.catalog[kind].placement_angle,
                command.name,
            ));
        }
        PowerAim::Object | PowerAim::Location => {
            mouse.pending_command = CommandMode::Power {
                caster,
                name: command.name,
                target_object: matches!(command.aim, PowerAim::Object),
                specific_source,
            };
        }
    }
}

pub(super) fn dispatch_unit_command(battle: &mut Match, mouse: &mut Mouse, action: CommandAction) {
    match action {
        CommandAction::LaserLock => {
            targeting_voice(
                battle,
                mouse,
                CommandMode::LaserLock,
                crate::source_audio::Voice::LaserMode,
            );
        }
        CommandAction::BurtonKnife => targeting_voice(
            battle,
            mouse,
            CommandMode::Burton(crate::input::burton::TargetCommand::Knife),
            crate::source_audio::Voice::BurtonKnifeMode,
        ),
        CommandAction::BurtonCharge(charge) => {
            use generals_sim::skirmish::special_ability::BurtonCharge;
            let voice = match charge {
                BurtonCharge::Timed => crate::source_audio::Voice::BurtonTimedMode,
                BurtonCharge::Remote => crate::source_audio::Voice::BurtonRemoteMode,
            };
            targeting_voice(
                battle,
                mouse,
                CommandMode::Burton(crate::input::burton::TargetCommand::Charge(charge)),
                voice,
            );
        }
        CommandAction::BurtonDetonate => crate::input::burton::detonate(battle, mouse),
        CommandAction::BombTruckDisguise => targeting_voice(
            battle,
            mouse,
            CommandMode::BombTruckDisguise,
            crate::source_audio::Voice::BombTruckDisguiseMode,
        ),
        CommandAction::BombTruckDetonate => crate::input::bomb_truck::detonate(battle),
        CommandAction::SnipeVehicle(slot) => {
            targeting_voice(
                battle,
                mouse,
                CommandMode::SnipeVehicle(slot),
                crate::source_audio::Voice::SnipeMode,
            );
        }
        CommandAction::Cleanup => {
            targeting_voice(
                battle,
                mouse,
                CommandMode::Cleanup,
                crate::source_audio::Voice::CleanupMode,
            );
        }
        _ => unreachable!("dispatched unit command"),
    }
}

pub(super) fn research_order(battle: &mut Match, mouse: &mut Mouse, index: usize) {
    if let Some(&producer) = battle.selected.first() {
        if crate::input::bomb_truck::research_payload(battle, mouse, producer, index) {
            return;
        }
        drop(battle.command_message_members());
        if let Err(error) = battle.simulation.queue_upgrade(producer, index) {
            eprintln!("Research rejected: {error}");
        }
    }
}

pub(super) fn command_target_mode(action: CommandAction) -> CommandMode {
    match action {
        CommandAction::HelixBomb => CommandMode::HelixBomb,
        CommandAction::Hijack => CommandMode::Hijack,
        CommandAction::CarBomb => CommandMode::CarBomb,
        CommandAction::Sabotage => CommandMode::Sabotage,
        CommandAction::DisableBuilding => CommandMode::DisableBuilding,
        CommandAction::Hack(ability) => CommandMode::Hack(ability),
        CommandAction::AttackMove => CommandMode::AttackMove,
        CommandAction::CombatDrop => CommandMode::CombatDrop,
        CommandAction::Guard => CommandMode::Guard,
        CommandAction::GuardFlying => CommandMode::GuardFlying,
        CommandAction::Rally => CommandMode::Rally,
        CommandAction::Capture => CommandMode::Capture,
        CommandAction::FireWeaponAtObject(slot) => CommandMode::FireWeaponAtObject(slot),
        _ => unreachable!("targeted command mode"),
    }
}

pub(super) fn target_location_weapon(battle: &mut Match, mouse: &mut Mouse, slot: usize) {
    let voice = if slot == 2 {
        crate::source_audio::Voice::RocketPodMode
    } else if battle.selected.iter().any(|&id| {
        let actor = &battle.simulation.entities[id];
        battle.simulation.catalog[actor.type_index]
            .weapon_template(actor.weapon_index(slot))
            .is_some_and(|weapon| {
                matches!(
                    weapon.damage_type,
                    generals_sim::skirmish::DamageType::Flame
                )
            })
    }) {
        crate::source_audio::Voice::FlameMode
    } else {
        crate::source_audio::Voice::ContaminateMode
    };
    targeting_voice(battle, mouse, CommandMode::FireWeapon(slot), voice);
}

pub(super) fn stop_selected(battle: &mut Match) {
    for id in battle.command_message_members() {
        if battle
            .simulation
            .entities
            .get(id)
            .is_some_and(|unit| unit.owner == 0)
            && let Err(error) = battle.simulation.stop(id)
        {
            eprintln!("Stop command rejected: {error}");
        }
    }
}

pub(super) fn targeting_voice(
    battle: &mut Match,
    mouse: &mut Mouse,
    mode: CommandMode,
    voice: crate::source_audio::Voice,
) {
    battle.placing = None;
    mouse.pending_command = mode;
    mouse.voices.push(crate::source_audio::VoiceRequest::new(
        &battle.simulation,
        battle.command_drawables(),
        voice,
        false,
    ));
}

pub(super) fn lotus_targeting(
    battle: &mut Match,
    mouse: &mut Mouse,
    action: CommandAction,
) -> bool {
    use crate::source_audio::Voice;
    if !battle.selected.first().is_some_and(|&id| {
        battle.simulation.catalog[battle.simulation.entities[id].type_index].behavior.special_abilities.iter()
            .any(|rules| rules.power.as_ref().is_some_and(|power| power.kind == generals_sim::skirmish::special_ability::PowerType::SpecialBlacklotusCaptureBuilding))
    }) {
        return false;
    }
    let (mode, voice) = match action {
        CommandAction::Capture => (CommandMode::Capture, Voice::LotusCaptureMode),
        CommandAction::Hack(1) => (CommandMode::Hack(1), Voice::LotusVehicleMode),
        CommandAction::Hack(2) => (CommandMode::Hack(2), Voice::LotusCashMode),
        _ => return false,
    };
    targeting_voice(battle, mouse, mode, voice);
    true
}

pub(super) fn hack_internet(battle: &mut Match, mouse: &mut Mouse) {
    for id in battle.command_message_members() {
        if battle
            .simulation
            .entities
            .get(id)
            .is_some_and(|unit| unit.owner == 0)
            && let Err(error) = battle.simulation.hack_internet(id)
        {
            eprintln!("Internet hack rejected: {error}");
        }
    }
    mouse.voices.push(crate::source_audio::VoiceRequest::new(
        &battle.simulation,
        battle.command_drawables(),
        crate::source_audio::Voice::HackInternet,
        false,
    ));
}

pub(super) fn switch_weapon(battle: &mut Match, mouse: &mut Mouse, slot: usize) {
    let response = crate::source_audio::VoiceRequest::new(
        &battle.simulation,
        battle.command_drawables(),
        if slot == 0 {
            crate::source_audio::Voice::PrimaryWeaponMode
        } else {
            crate::source_audio::Voice::SecondaryWeaponMode
        },
        false,
    );
    for id in battle.command_message_members() {
        if battle
            .simulation
            .entities
            .get(id)
            .is_some_and(|actor| actor.owner == 0 && actor.complete())
            && let Err(error) = battle.simulation.switch_weapon(id, slot)
        {
            eprintln!("Weapon switch rejected: {error}");
        }
    }
    mouse.voices.push(response);
}

pub(super) fn product_order(battle: &mut Match, mouse: &mut Mouse, type_index: usize) {
    let Some(&selected) = battle.selected.first() else {
        return;
    };
    if battle.simulation.catalog[type_index].kind.is_building() {
        if battle
            .simulation
            .construction_admission(selected, type_index)
            == Err("Not enough money")
        {
            mouse.insufficient_funds = true;
            return;
        }
        battle.placing = Some(crate::input::placement::Placement::new(
            type_index,
            selected,
            battle.simulation.catalog[type_index].placement_angle,
        ));
    } else {
        drop(battle.command_message_members());
        if let Err(error) = battle.simulation.train(selected, type_index) {
            mouse.insufficient_funds |= error == "Not enough money";
            eprintln!("Production order rejected: {error}");
        }
    }
}
