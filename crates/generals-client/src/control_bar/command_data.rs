//! Original command-button INI parsing and object command sets.
use super::{
    BTreeMap, Command, CommandAction, ContentFile, Declaration, Error, PowerAim, PowerCommand,
    RequiredUpgrade, UnitType, UnitUi, VirtualAssets, content, field, find, garrison, object_art,
    object_display_name, optional_value, promotions, supported_power, translate, value,
};

pub(super) fn required_upgrade(
    button: &Declaration,
    upgrades: &ContentFile,
) -> Result<Option<RequiredUpgrade>, Box<dyn Error>> {
    if !command_option(button, "NEED_UPGRADE") {
        return Ok(None);
    }
    let name = value(&button.lines, 0, "Upgrade")?;
    let upgrade = find(upgrades, "Upgrade", name)?;
    // UpgradeTemplate defaults omitted Type to the player scope.
    Ok(Some(
        match optional_value(&upgrade.lines, "Type")?.unwrap_or("PLAYER") {
            "PLAYER" => RequiredUpgrade::Player(name.into()),
            "OBJECT" => RequiredUpgrade::Object(name.into()),
            scope => return Err(format!("unsupported required upgrade scope {scope}").into()),
        },
    ))
}

pub(super) fn command_option(button: &Declaration, option: &str) -> bool {
    button.lines.iter().any(|line| {
        line.depth == Some(0)
            && line.tokens.first().is_some_and(|key| key == "Options")
            && line.tokens.iter().skip(1).any(|flag| flag == option)
    })
}

pub(super) fn location_weapon_action(
    button: &Declaration,
    unit: &UnitType,
) -> Result<CommandAction, Box<dyn Error>> {
    let slot = match value(&button.lines, 0, "WeaponSlot")? {
        "PRIMARY" => 0,
        "SECONDARY" => 1,
        "TERTIARY" => 2,
        _ => return Err("unsupported location weapon slot".into()),
    };
    if command_option(button, "NEED_TARGET_POS")
        && command_option(button, "USES_MINE_CLEARING_WEAPONSET")
    {
        // CommandSetUpgrade may name a dormant set containing this command.
        // Native availability checks the selected object's AI and allocated
        // weapon at runtime; merely loading its metadata must not reject it.
        return Ok(CommandAction::ClearMines(slot));
    }
    if !command_option(button, "NEED_TARGET_POS") || unit.location_weapons & (1 << slot) == 0 {
        return Err("untranslated location weapon command".into());
    }
    Ok(CommandAction::FireWeapon(slot))
}

pub(super) fn pilot_weapon_action(
    button: &Declaration,
    unit: &UnitType,
) -> Result<CommandAction, Box<dyn Error>> {
    let slot = match value(&button.lines, 0, "WeaponSlot")? {
        "PRIMARY" => 0,
        "SECONDARY" => 1,
        "TERTIARY" => 2,
        _ => return Err("unsupported pilot weapon slot".into()),
    };
    if !command_option(button, "NEED_TARGET_ENEMY_OBJECT")
        || !(unit.weapon_in_slot(slot).is_some_and(|weapon| {
            matches!(
                weapon.damage_type,
                generals_sim::skirmish::DamageType::KillPilot
            )
        }) || unit.combat_bike.is_some()
            && unit.weapon_set_rules.templates.iter().any(|weapon| {
                weapon.slot == slot
                    && matches!(
                        weapon.rules.damage_type,
                        generals_sim::skirmish::DamageType::KillPilot
                    )
            }))
    {
        return Err("untranslated pilot weapon command".into());
    }
    Ok(CommandAction::SnipeVehicle(slot))
}

pub(super) fn command_action(
    command: &str,
    button: &Declaration,
    unit: &UnitType,
    catalog: &[UnitType],
) -> Result<Option<CommandAction>, Box<dyn Error>> {
    let behavior = &unit.behavior;
    let action = if matches!(command, "DOZER_CONSTRUCT" | "UNIT_BUILD") {
        let object_name = value(&button.lines, 0, "Object")?;
        let Some(index) = catalog.iter().position(|unit| unit.name == object_name) else {
            return Ok(None);
        };
        CommandAction::Produce(index)
    } else {
        match command {
            "STOP" => CommandAction::Stop,
            "COMBATDROP" if unit.chinook.is_some() => {
                if !command_option(button, "NEED_TARGET_POS")
                    || !command_option(button, "NEED_TARGET_ENEMY_OBJECT")
                    || !command_option(button, "NEED_TARGET_ALLY_OBJECT")
                    || !command_option(button, "NEED_TARGET_NEUTRAL_OBJECT")
                {
                    return Err("unsupported Combat Drop target options".into());
                }
                CommandAction::CombatDrop
            }
            "EVACUATE" if unit.contain.is_some() || !behavior.attachments.is_empty() => {
                CommandAction::Evacuate
            }
            "EXIT_CONTAINER" if unit.contain.is_some() || !behavior.attachments.is_empty() => {
                CommandAction::ExitContainer(0)
            }
            "SWITCH_WEAPON" => {
                // `INI::parseLookupList` reads the first authored token. The
                // base Neutron Warhead record terminates with an unused TERTIARY.
                let slot = field(&button.lines, 0, "WeaponSlot")?
                    .first()
                    .ok_or("missing source switch weapon slot")?;
                CommandAction::SwitchWeapon(match slot.as_str() {
                    "PRIMARY" => 0,
                    "SECONDARY" => 1,
                    "TERTIARY" => 2,
                    name => return Err(format!("unsupported command weapon slot {name}").into()),
                })
            }
            "FIRE_WEAPON" => return fire_weapon_action(button, unit),
            "TOGGLE_OVERCHARGE" if !unit.maintenance.overcharges.is_empty() => {
                CommandAction::Overcharge
            }
            "HACK_INTERNET" if behavior.hacking.is_some() => CommandAction::HackInternet,
            "HIJACK_VEHICLE" if unit.hijacker.is_some() => CommandAction::Hijack,
            "CONVERT_TO_CARBOMB" if behavior.car_bomb_converter.is_some() => CommandAction::CarBomb,
            "SABOTAGE_BUILDING" if !behavior.sabotage.is_empty() => CommandAction::Sabotage,
            "SELL" => CommandAction::Sell,
            "PLAYER_UPGRADE" | "OBJECT_UPGRADE" => {
                let name = value(&button.lines, 0, "Upgrade")?;
                let Some(index) = unit
                    .maintenance
                    .research
                    .iter()
                    .position(|upgrade| upgrade.name == name)
                else {
                    return Ok(None);
                };
                CommandAction::Research(index)
            }
            "ATTACK_MOVE" => CommandAction::AttackMove,
            "GUARD" => CommandAction::Guard,
            "GUARD_FLYING_UNITS_ONLY" => CommandAction::GuardFlying,
            "SET_RALLY_POINT"
                if behavior.production_exit.is_some()
                    || unit.parking.is_some()
                    || unit
                        .contain
                        .as_ref()
                        .is_some_and(|rules| rules.tunnel.is_some()) =>
            {
                CommandAction::Rally
            }
            "SPECIAL_POWER" | "SPECIAL_POWER_CONSTRUCT" => {
                return special_power_action(button, unit, catalog);
            }
            _ => return Ok(None),
        }
    };
    Ok(Some(action))
}

pub(super) fn fire_weapon_action(
    button: &Declaration,
    unit: &UnitType,
) -> Result<Option<CommandAction>, Box<dyn Error>> {
    if unit.maintenance.replacement.is_some()
        && button.name == "Command_DetonateFakeBuilding"
        && value(&button.lines, 0, "WeaponSlot")? == "PRIMARY"
    {
        return Ok(Some(CommandAction::DetonateFake));
    }
    if command_option(button, "NEED_TARGET_POS") {
        return location_weapon_action(button, unit).map(Some);
    }
    let action = match button.name.as_str() {
        "Command_ColonelBurtonKnifeAttack" => {
            if value(&button.lines, 0, "WeaponSlot")? != "SECONDARY"
                || !command_option(button, "NEED_TARGET_ENEMY_OBJECT")
                || !command_option(button, "NEED_TARGET_NEUTRAL_OBJECT")
                || !unit.weapon_in_slot(1).is_some_and(|weapon| {
                    matches!(
                        weapon.damage_type,
                        generals_sim::skirmish::DamageType::Melee
                    )
                })
            {
                return Err("Burton knife command requires its original object weapon".into());
            }
            CommandAction::BurtonKnife
        }
        "Command_BombTruckDetonateNow" => {
            if value(&button.lines, 0, "WeaponSlot")? != "PRIMARY"
                || unit.weapon.name != "SuicideWeapon"
            {
                return Err("Bomb Truck detonation requires its original primary weapon".into());
            }
            CommandAction::BombTruckDetonate
        }
        "Command_GLAInfantryJarmenKellSnipeVehicleAttack" => pilot_weapon_action(button, unit)?,
        _ if command_option(button, "NEED_TARGET_ENEMY_OBJECT")
            && !command_option(button, "NEED_TARGET_ALLY_OBJECT")
            && !command_option(button, "NEED_TARGET_NEUTRAL_OBJECT") =>
        {
            let slot = match value(&button.lines, 0, "WeaponSlot")? {
                "PRIMARY" => 0,
                "SECONDARY" => 1,
                "TERTIARY" => 2,
                _ => return Err("unsupported object weapon slot".into()),
            };
            CommandAction::FireWeaponAtObject(slot)
        }
        _ if ![
            "NEED_TARGET_ENEMY_OBJECT",
            "NEED_TARGET_NEUTRAL_OBJECT",
            "NEED_TARGET_ALLY_OBJECT",
            "NEED_TARGET_POS",
        ]
        .iter()
        .any(|option| command_option(button, option)) =>
        {
            let slot = match value(&button.lines, 0, "WeaponSlot")? {
                "PRIMARY" => 0,
                "SECONDARY" => 1,
                "TERTIARY" => 2,
                _ => return Err("unsupported self-position weapon slot".into()),
            };
            // ControlBarCommand::getCommandAvailability keeps the command but
            // grays it out when this object has no weapon in the authored slot.
            CommandAction::FireWeaponAtSelf(slot)
        }
        _ => return Ok(None),
    };
    Ok(Some(action))
}

pub(super) fn special_power_action(
    button: &Declaration,
    unit: &UnitType,
    catalog: &[UnitType],
) -> Result<Option<CommandAction>, Box<dyn Error>> {
    use generals_sim::skirmish::special_ability::{BurtonCharge, PowerType};
    let behavior = &unit.behavior;
    if let Some(action) = native_power_action(button, catalog)?
        && action.power().is_some_and(|name| {
            unit.special_powers
                .iter()
                .any(|power| power.name == name && !power.script_only)
        })
    {
        return Ok(Some(action));
    }
    let name = promotions::special_power(&button.lines)?;
    if let Some(power) = behavior.special_abilities.iter().find_map(|ability| {
        ability
            .power
            .as_ref()
            .filter(|power| Some(power.name.as_str()) == name)
    }) {
        let action = match power.kind {
            PowerType::SpecialTimedCharges => {
                Some(CommandAction::BurtonCharge(BurtonCharge::Timed))
            }
            PowerType::SpecialRemoteCharges if command_option(button, "CONTEXTMODE_COMMAND") => {
                Some(CommandAction::BurtonCharge(BurtonCharge::Remote))
            }
            PowerType::SpecialRemoteCharges => Some(CommandAction::BurtonDetonate),
            PowerType::SpecialHelixNapalmBomb => Some(CommandAction::HelixBomb),
            _ => None,
        };
        if action.is_some() {
            return Ok(action);
        }
    }
    let action = match name {
        Some(
            "SpecialAbilityRangerCaptureBuilding"
            | "SpecialAbilityRedGuardCaptureBuilding"
            | "SpecialAbilityRebelCaptureBuilding"
            | "SpecialAbilityBlackLotusCaptureBuilding",
        ) => CommandAction::Capture,
        Some("SpecialAbilityDisguiseAsVehicle") => {
            if !["NEED_TARGET_ENEMY_OBJECT", "NEED_TARGET_NEUTRAL_OBJECT", "NEED_TARGET_ALLY_OBJECT"]
                .iter().all(|option| command_option(button, option))
            {
                return Err("Bomb Truck disguise requires its original object target options".into());
            }
            CommandAction::BombTruckDisguise
        }
        Some("SpecialAbilityBlackLotusDisableVehicleHack") => CommandAction::Hack(1),
        Some("SpecialAbilityBlackLotusStealCashHack") => CommandAction::Hack(2),
        Some("SpecialAbilityMissileDefenderLaserGuidedMissiles") => CommandAction::LaserLock,
        Some("SpecialAbilityHackerDisableBuilding") if behavior.special_abilities.iter().any(|rules| rules.power.as_ref().is_some_and(|power| power.kind == generals_sim::skirmish::special_ability::PowerType::SpecialHackerDisableBuilding)) => {
            CommandAction::DisableBuilding
        }
        Some("SpecialAbilityAmbulanceCleanupArea") if !behavior.cleanup.is_empty() => {
            CommandAction::Cleanup
        }
        Some("SpecialAbilityChangeBattlePlans") if unit.battle_plan.is_some() => {
            CommandAction::BattlePlan(battle_plan_option(button)?)
        }
        Some("SuperweaponCashHack") => CommandAction::CashHack,
        Some("SuperweaponEmergencyRepair") => CommandAction::EmergencyRepair,
        Some("SuperweaponSpectreGunship")
            if unit
                .special_powers
                .iter()
                .any(|power| power.name == "SuperweaponSpectreGunship") =>
        {
            CommandAction::SpectreGunship
        }
        Some("AirF_SuperweaponSpectreGunship")
            if unit
                .special_powers
                .iter()
                .any(|power| power.name == "AirF_SuperweaponSpectreGunship") =>
        {
            CommandAction::AirForceSpectreGunship
        }
        _ => return Ok(None),
    };
    Ok(Some(action))
}

pub(super) fn native_power_action(
    button: &Declaration,
    catalog: &[UnitType],
) -> Result<Option<CommandAction>, Box<dyn Error>> {
    let Some(name) = optional_value(&button.lines, "SpecialPower")?.and_then(supported_power)
    else {
        return Ok(None);
    };
    let aim = match value(&button.lines, 0, "Command")? {
        "SPECIAL_POWER_CONSTRUCT" | "SPECIAL_POWER_CONSTRUCT_FROM_SHORTCUT" => {
            let reference = value(&button.lines, 0, "Object")?;
            let Some(kind) = catalog.iter().position(|unit| unit.name == reference) else {
                return Ok(None);
            };
            PowerAim::Construct(kind)
        }
        _ if command_option(button, "NEED_TARGET_POS") => PowerAim::Location,
        _ if [
            "NEED_TARGET_ENEMY_OBJECT",
            "NEED_TARGET_ALLY_OBJECT",
            "NEED_TARGET_NEUTRAL_OBJECT",
        ]
        .into_iter()
        .any(|option| command_option(button, option)) =>
        {
            PowerAim::Object
        }
        _ => PowerAim::Immediate,
    };
    Ok(Some(CommandAction::NativePower(PowerCommand { name, aim })))
}

pub(super) fn battle_plan_option(
    button: &Declaration,
) -> Result<generals_sim::skirmish::battle_plan::Plan, Box<dyn Error>> {
    use generals_sim::skirmish::battle_plan::Plan;
    let choices = [
        ("OPTION_ONE", Plan::Bombardment),
        ("OPTION_TWO", Plan::HoldTheLine),
        ("OPTION_THREE", Plan::SearchAndDestroy),
    ];
    let mut choices = choices
        .into_iter()
        .filter(|(name, _)| command_option(button, name));
    let plan = choices
        .next()
        .ok_or("battle-plan command lacks source option")?
        .1;
    if choices.next().is_some() {
        return Err("battle-plan command has multiple options".into());
    }
    Ok(plan)
}

pub(super) fn object_ui(
    assets: &VirtualAssets,
    catalog: &[UnitType],
    labels: &BTreeMap<String, String>,
) -> Result<Vec<UnitUi>, Box<dyn Error>> {
    let buttons = content::scan(assets.read("data/ini/commandbutton.ini")?)?;
    let sets = content::scan(assets.read("data/ini/commandset.ini")?)?;
    let upgrades = content::scan(assets.read("data/ini/upgrade.ini")?)?;
    let selected: Vec<_> = catalog.iter().map(|unit| unit.name.as_str()).collect();
    let (objects, _) = crate::skirmish_data::source_files::effective(assets, &selected)?;
    let mut units = Vec::new();
    for unit in catalog {
        let object = objects
            .iter()
            .flat_map(|file| &file.declarations)
            .find(|object| object.kind == "Object" && object.name == unit.name)
            .ok_or_else(|| format!("missing UI object {}", unit.name))?;
        let [portrait, button_image] = object_art(&object.lines)?;
        let name = object_display_name(&object.lines, labels)?;
        let set = object
            .lines
            .iter()
            .find(|line| {
                line.depth == Some(0) && line.tokens.first().is_some_and(|key| key == "CommandSet")
            })
            .map(|line| {
                find(
                    &sets,
                    "CommandSet",
                    line.tokens.get(1).ok_or("empty CommandSet")?,
                )
            })
            .transpose()?;
        let structure_inventory = set.is_none()
            && unit
                .contain
                .as_ref()
                .is_some_and(|rules| rules.garrison.is_some());
        let mut context = Vec::new();
        let specifications = garrison::command_slots(set, structure_inventory)?;
        for (slot, name) in specifications {
            let button = find(&buttons, "CommandButton", name)?;
            if let Some(command) = read_command(slot, button, unit, catalog, labels, &upgrades)? {
                context.push(command);
            }
        }
        context.sort_by_key(|command| command.slot);
        let mut inventory_slot = 0;
        for command in &mut context {
            if matches!(command.action, CommandAction::ExitContainer(_)) {
                command.action = CommandAction::ExitContainer(inventory_slot);
                inventory_slot += 1;
            }
        }
        let mut upgraded_commands = Vec::new();
        for upgrade in &unit.behavior.attachments {
            let Some(command_set) = &upgrade.command_set else {
                continue;
            };
            let set = find(&sets, "CommandSet", command_set)?;
            let mut commands = Vec::new();
            let mut inventory = 0;
            for (slot, name) in garrison::command_slots(Some(set), false)? {
                let button = find(&buttons, "CommandButton", name)?;
                if let Some(mut command) =
                    read_command(slot, button, unit, catalog, labels, &upgrades)?
                {
                    if matches!(command.action, CommandAction::ExitContainer(_)) {
                        command.action = CommandAction::ExitContainer(inventory);
                        inventory += 1;
                    }
                    commands.push(command);
                }
            }
            upgraded_commands.push((upgrade.trigger.clone(), commands));
        }
        let named_commands = named_commands(unit, catalog, labels, &sets, &buttons, &upgrades)?;
        units.push(UnitUi {
            named_commands,
            upgraded_commands,
            structure_inventory,
            commands: context,
            portrait,
            button_image,
            name,
        });
    }
    Ok(units)
}

pub(super) type CommandSets = Vec<(String, Vec<Command>)>;
pub(super) fn named_commands(
    unit: &UnitType,
    catalog: &[UnitType],
    labels: &BTreeMap<String, String>,
    sets: &ContentFile,
    buttons: &ContentFile,
    upgrades: &ContentFile,
) -> Result<CommandSets, Box<dyn Error>> {
    let mut named_commands = Vec::new();
    let upgrades_sets = unit.maintenance.command_sets.iter().flat_map(|upgrade| {
        std::iter::once(&upgrade.command_set)
            .chain(upgrade.alternate.as_ref().map(|(_, name)| name))
    });
    let rider_sets = unit
        .combat_bike
        .iter()
        .flat_map(|bike| bike.riders.iter().map(|rider| &rider.command_set));
    for name in upgrades_sets.chain(rider_sets) {
        if named_commands.iter().any(|(loaded, _)| loaded == name) {
            continue;
        }
        let set = find(sets, "CommandSet", name)?;
        let mut commands = Vec::new();
        for (slot, name) in garrison::command_slots(Some(set), false)? {
            let button = find(buttons, "CommandButton", name)?;
            if let Some(command) = read_command(slot, button, unit, catalog, labels, upgrades)? {
                commands.push(command);
            }
        }
        named_commands.push((name.clone(), commands));
    }
    Ok(named_commands)
}

pub(super) fn read_command(
    slot: usize,
    button: &Declaration,
    unit: &UnitType,
    catalog: &[UnitType],
    labels: &BTreeMap<String, String>,
    upgrades: &ContentFile,
) -> Result<Option<Command>, Box<dyn Error>> {
    // ControlBar::populateBuildList hides script-only entries before binding art.
    if command_option(button, "SCRIPT_ONLY") {
        return Ok(None);
    }
    let command = value(&button.lines, 0, "Command")?;
    let Some(action) = command_action(command, button, unit, catalog)
        .map_err(|error| format!("{} / {}: {error}", unit.name, button.name))?
    else {
        return Ok(None);
    };
    command_details(slot, button, action, labels, upgrades)
        .map(Some)
        .map_err(|error| format!("{} / {}: {error}", unit.name, button.name).into())
}

pub(super) fn command_details(
    slot: usize,
    button: &Declaration,
    action: CommandAction,
    labels: &BTreeMap<String, String>,
    upgrades: &ContentFile,
) -> Result<Command, Box<dyn Error>> {
    let label_key = value(&button.lines, 0, "TextLabel")?;
    let raw_label = labels
        .get(&label_key.to_ascii_lowercase())
        .ok_or_else(|| format!("missing command label {label_key}"))?;
    Ok(Command {
        required_upgrade: required_upgrade(button, upgrades)?,
        sciences: button
            .lines
            .iter()
            .find(|line| {
                line.depth == Some(0) && line.tokens.first().is_some_and(|key| key == "Science")
            })
            .map_or_else(Vec::new, |line| line.tokens[1..].to_vec()),
        name: button.name.clone(),
        slot,
        action,
        label_hotkey: raw_label.find('&'),
        accelerator: raw_label
            .split_once('&')
            .and_then(|(_, suffix)| suffix.chars().next()),
        multi_select: command_option(button, "OK_FOR_MULTI_SELECT"),
        image: optional_value(&button.lines, "ButtonImage")?
            .unwrap_or_default()
            .to_owned(),
        label: translate(labels, label_key)?,
        description: translate(labels, value(&button.lines, 0, "DescriptLabel")?)?,
        purchased_description: optional_value(&button.lines, "PurchasedLabel")?
            .map(|label| translate(labels, label))
            .transpose()?
            .unwrap_or_default(),
        conflicting_description: optional_value(&button.lines, "ConflictingLabel")?
            .map(|label| translate(labels, label))
            .transpose()?
            .unwrap_or_default(),
    })
}
