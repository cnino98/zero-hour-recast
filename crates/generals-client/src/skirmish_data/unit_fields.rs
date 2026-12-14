//! Movement, weapon exit, armor and AI field readers.
use super::{
    ContentFile, ContentLine, DAMAGE_TYPE_COUNT, DamageType, Declaration, Error, Kind, Locomotor,
    MovementSurface, ProductionExit, UnitAi, UnitType, aircraft, blocks, chinook, definition,
    duration_frames, field, finite_number, locomotor, number, optional_number, production, scalar,
};

pub(super) fn load_locomotor(
    stats: &mut UnitType,
    files: &[ContentFile],
    object: &Declaration,
) -> Result<(), Box<dyn Error>> {
    let names = locomotor::normal_set(&object.lines)?;
    let name = *names
        .first()
        .ok_or("moving object lacks SET_NORMAL locomotor")?;
    let lines = &definition(files, "Locomotor", name)?.lines;
    stats.speed = number(lines, 0, "Speed")?;
    stats.locomotor = locomotor::load(
        lines,
        &definition(files, "GameData", "")?.lines,
        &object.lines,
    )?;
    for name in names.iter().skip(1) {
        let lines = &definition(files, "Locomotor", name)?.lines;
        let variant = locomotor::load(
            lines,
            &definition(files, "GameData", "")?.lines,
            &object.lines,
        )?;
        stats
            .locomotor_sets
            .normal
            .push(generals_sim::skirmish::LocomotorVariant {
                speed: number(lines, 0, "Speed")?,
                locomotor: variant,
            });
    }
    for (role, variants) in [
        ("SET_WANDER", &mut stats.locomotor_sets.wander),
        ("SET_PANIC", &mut stats.locomotor_sets.panic),
    ] {
        for name in locomotor::named_set(&object.lines, role)? {
            let lines = &definition(files, "Locomotor", name)?.lines;
            variants.push(generals_sim::skirmish::LocomotorVariant {
                speed: number(lines, 0, "Speed")?,
                locomotor: locomotor::load(
                    lines,
                    &definition(files, "GameData", "")?.lines,
                    &object.lines,
                )?,
            });
        }
    }
    stats.preferred_height = locomotor::signed_real(lines, 0, "PreferredHeight", 0.0)?;
    stats.chinook = chinook::load(files, object, lines)?;
    stats.aircraft = aircraft::load(files, object)?;
    stats.movement_surface = locomotor_surface(lines, &stats.locomotor)?;
    Ok(())
}

pub(super) fn locomotor_surface(
    lines: &[ContentLine],
    locomotor: &Locomotor,
) -> Result<MovementSurface, Box<dyn Error>> {
    use generals_sim::skirmish::flight::{Appearance, Height};

    match locomotor_surface_mask(lines)? {
        1 | 17 => Ok(MovementSurface::Ground),
        8 => Ok(MovementSurface::Air),
        3 if locomotor.flight.as_ref().is_some_and(|flight| {
            matches!(flight.appearance, Appearance::Hover)
                && matches!(flight.height, Height::Surface)
        }) =>
        {
            Ok(MovementSurface::Ground)
        }
        _ => Err("Selected locomotor uses unported movement surfaces".into()),
    }
}

pub(super) fn locomotor_surface_mask(lines: &[ContentLine]) -> Result<u8, Box<dyn Error>> {
    // LocomotorTemplate initializes zero; INI::parseBitString32 applies every
    // Surfaces line sequentially, with normal replacement or +/- modification.
    // TheLocomotorSurfaceTypeNames order is fixed in LocomotorSet.h.
    const NAMES: [&str; 5] = ["GROUND", "WATER", "CLIFF", "AIR", "RUBBLE"];
    let mut mask = 0_u8;
    for line in lines.iter().filter(|line| {
        line.depth == Some(0)
            && line
                .tokens
                .first()
                .is_some_and(|token| token.eq_ignore_ascii_case("Surfaces"))
    }) {
        let mut normal = false;
        let mut editing = false;
        for token in line.tokens.iter().skip(1) {
            if token.eq_ignore_ascii_case("NONE") {
                if normal || editing {
                    return Err("Cannot mix NONE with locomotor surface flags".into());
                }
                mask = 0;
                break;
            }
            let addition = token.strip_prefix('+');
            let subtraction = token.strip_prefix('-');
            let name = addition.or(subtraction).unwrap_or(token);
            let index = NAMES
                .iter()
                .position(|flag| flag.eq_ignore_ascii_case(name))
                .ok_or_else(|| format!("Unknown locomotor surface {name}"))?;
            let bit = 1_u8 << index;
            if addition.is_some() || subtraction.is_some() {
                if normal {
                    return Err("Cannot mix replacement and edited locomotor surfaces".into());
                }
                editing = true;
                if addition.is_some() {
                    mask |= bit;
                } else {
                    mask &= !bit;
                }
            } else {
                if editing {
                    return Err("Cannot mix replacement and edited locomotor surfaces".into());
                }
                if !normal {
                    mask = 0;
                }
                normal = true;
                mask |= bit;
            }
        }
    }
    Ok(mask)
}

pub(super) fn production_exit(
    object: &Declaration,
    kind: Kind,
) -> Result<Option<ProductionExit>, Box<dyn Error>> {
    let mut exit = None;
    let mut parking = false;
    for module in blocks(&object.lines, 0, "Behavior")? {
        let Some(name) = module[0].tokens.get(1) else {
            continue;
        };
        if name == "ParkingPlaceBehavior" {
            parking = true;
        }
        if !name.ends_with("ProductionExitUpdate") {
            continue;
        }
        if name == "SpawnPointProductionExitUpdate" {
            continue;
        }
        if exit.is_some() {
            return Err("multiple production exit modules".into());
        }
        let (snap_rally, extend_rally) = match name.as_str() {
            "DefaultProductionExitUpdate" => (false, true),
            "QueueProductionExitUpdate" => (true, true),
            "SupplyCenterProductionExitUpdate" => (false, false),
            _ => return Err(format!("unsupported production exit {name}").into()),
        };
        exit = Some(ProductionExit {
            temporary_stealth_frames: if name == "SupplyCenterProductionExitUpdate" {
                field(module, 1, "GrantTemporaryStealth").map_or(Ok(0), duration_frames)?
            } else {
                0
            },
            use_spawn_rally_point: match field(module, 1, "UseSpawnRallyPoint")
                .map(scalar)
                .transpose()?
            {
                None => false,
                Some(value) if value.eq_ignore_ascii_case("Yes") => true,
                Some(value) if value.eq_ignore_ascii_case("No") => false,
                _ => return Err("invalid UseSpawnRallyPoint".into()),
            },
            create: exit_point(module, "UnitCreatePoint")?,
            rally: exit_point(module, "NaturalRallyPoint")?,
            snap_rally,
            extend_rally,
            queue: if name == "QueueProductionExitUpdate" {
                Some(generals_sim::skirmish::QueueExit {
                    allow_airborne_creation: match field(module, 1, "AllowAirborneCreation")
                        .map(scalar)
                        .transpose()?
                    {
                        None => false,
                        Some(value) if value.eq_ignore_ascii_case("Yes") => true,
                        Some(value) if value.eq_ignore_ascii_case("No") => false,
                        _ => return Err("invalid AllowAirborneCreation".into()),
                    },
                    delay_frames: production::exit_frames(module)?,
                    initial_burst: field(module, 1, "InitialBurst")
                        .map(scalar)
                        .transpose()?
                        .map(str::parse)
                        .transpose()?
                        .unwrap_or(0),
                })
            } else {
                None
            },
        });
    }
    if exit.is_none()
        && !parking
        && matches!(
            kind,
            Kind::CommandCenter | Kind::SupplyCenter | Kind::Barracks | Kind::Factory
        )
    {
        return Err("producing template lacks supported production exit module".into());
    }
    Ok(exit)
}

fn exit_point(lines: &[ContentLine], key: &str) -> Result<[f32; 3], Box<dyn Error>> {
    let Some(line) = field(lines, 1, key) else {
        // DefaultProductionExitUpdateModuleData initializes each Coord3D to zero.
        return Ok([0.0; 3]);
    };
    let component = |label: &str| -> Result<f32, Box<dyn Error>> {
        for (index, token) in line.tokens.iter().enumerate().skip(1) {
            if let Some(value) = token.strip_prefix(label) {
                let value = if value.is_empty() {
                    line.tokens
                        .get(index + 1)
                        .map(String::as_str)
                        .ok_or("coordinate lacks value")?
                } else {
                    value
                };
                let value = value.parse::<f32>()?;
                if !value.is_finite() {
                    return Err("nonfinite production exit coordinate".into());
                }
                return Ok(value);
            }
        }
        Err(format!("{key} lacks {label}").into())
    };
    Ok([component("X:")?, component("Y:")?, component("Z:")?])
}

pub(super) fn weapon_aim_delta(lines: &[ContentLine]) -> Result<f32, Box<dyn Error>> {
    let Some(line) = field(lines, 0, "AcceptableAimDelta") else {
        return Ok(0.0);
    };
    // INI::parseAngleReal accepts signed scanReal, then multiplies by PI/180.
    let source = scalar(line)?;
    let angle: f32 = source.strip_suffix(['f', 'F']).unwrap_or(source).parse()?;
    let radians = angle * (std::f32::consts::PI / 180.0);
    if !radians.is_finite() {
        return Err("non-finite AcceptableAimDelta".into());
    }
    Ok(radians)
}

pub(super) fn armor_coefficients(
    lines: &[ContentLine],
) -> Result<[f32; DAMAGE_TYPE_COUNT], Box<dyn Error>> {
    // ArmorTemplate clears every coefficient to 1; DEFAULT resets all sequentially.
    let mut armor = [1.0; DAMAGE_TYPE_COUNT];
    for line in lines {
        if line.tokens.first().is_some_and(|key| key == "Armor") {
            let [_, damage, percent] = line.tokens.as_slice() else {
                return Err("malformed Armor coefficient".into());
            };
            let coefficient = finite_number(
                percent
                    .strip_suffix('%')
                    .ok_or("Armor coefficient lacks %")?,
            )? / 100.0;
            if damage.eq_ignore_ascii_case("DEFAULT") {
                armor.fill(coefficient);
            } else if let Some(kind) = damage_type(damage)
                && let Some(value) = armor.get_mut(kind as usize)
            {
                *value = coefficient;
            }
        }
    }
    Ok(armor)
}

pub(super) fn damage_type(name: &str) -> Option<DamageType> {
    match name.to_ascii_uppercase().as_str() {
        "ARMOR_PIERCING" => Some(DamageType::ArmorPiercing),
        "SMALL_ARMS" => Some(DamageType::SmallArms),
        "INFANTRY_MISSILE" => Some(DamageType::InfantryMissile),
        "COMANCHE_VULCAN" => Some(DamageType::ComancheVulcan),
        "GATTLING" => Some(DamageType::Gattling),
        "SURRENDER" => Some(DamageType::Surrender),
        "EXPLOSION" => Some(DamageType::Explosion),
        "LASER" => Some(DamageType::Laser),
        "STATUS" => Some(DamageType::Status),
        "CRUSH" => Some(DamageType::Crush),
        "HAZARD_CLEANUP" => Some(DamageType::HazardCleanup),
        "POISON" => Some(DamageType::Poison),
        "SNIPER" => Some(DamageType::Sniper),
        "FLAME" => Some(DamageType::Flame),
        "JET_MISSILES" => Some(DamageType::JetMissiles),
        "RADIATION" => Some(DamageType::Radiation),
        "MICROWAVE" => Some(DamageType::Microwave),
        "KILL_PILOT" => Some(DamageType::KillPilot),
        "DISARM" => Some(DamageType::Disarm),
        "AURORA_BOMB" => Some(DamageType::AuroraBomb),
        "PARTICLE_BEAM" => Some(DamageType::ParticleBeam),
        "MELEE" => Some(DamageType::Melee),
        "STEALTHJET_MISSILES" => Some(DamageType::StealthjetMissiles),
        "MOLOTOV_COCKTAIL" => Some(DamageType::MolotovCocktail),
        "UNRESISTABLE" => Some(DamageType::Unresistable),
        "FALLING" => Some(DamageType::Falling),
        "WATER" => Some(DamageType::Water),
        "HEALING" => Some(DamageType::Healing),
        "PENALTY" => Some(DamageType::Penalty),
        "HACK" => Some(DamageType::Hack),
        "DEPLOY" => Some(DamageType::Deploy),
        "TOPPLING" => Some(DamageType::Toppling),
        "LAND_MINE" => Some(DamageType::LandMine),
        "SUBDUAL_BUILDING" => Some(DamageType::SubdualBuilding),
        "SUBDUAL_VEHICLE" => Some(DamageType::SubdualVehicle),
        "SUBDUAL_MISSILE" => Some(DamageType::SubdualMissile),
        "SUBDUAL_UNRESISTABLE" => Some(DamageType::SubdualUnresistable),
        "KILL_GARRISONED" => Some(DamageType::KillGarrisoned),
        _ => None,
    }
}

pub fn ai_module(name: &str) -> bool {
    matches!(
        name,
        "WanderAIUpdate"
            | "MissileAIUpdate"
            | "AIUpdateInterface"
            | "TransportAIUpdate"
            | "AssaultTransportAIUpdate"
            | "DozerAIUpdate"
            | "WorkerAIUpdate"
            | "SupplyTruckAIUpdate"
            | "ChinookAIUpdate"
            | "JetAIUpdate"
            | "DeliverPayloadAIUpdate"
            | "DeployStyleAIUpdate"
            | "HackInternetAIUpdate"
    )
}

pub(super) fn unit_ai(object: &Declaration) -> Result<UnitAi, Box<dyn Error>> {
    // ThingTemplate and AIUpdateModuleData constructor defaults.
    let mut ai = UnitAi {
        update: generals_sim::skirmish::UnitAiUpdate::Absent,
        vision_range: optional_number(&object.lines, "VisionRange", 0.0)?,
        acquisition: 0,
        mood_check_frames: 60,
    };
    for module in blocks(&object.lines, 0, "Behavior")? {
        let Some(name) = module[0].tokens.get(1) else {
            continue;
        };
        if !ai_module(name) {
            continue;
        }
        ai.update = match name.as_str() {
            "WanderAIUpdate" => generals_sim::skirmish::UnitAiUpdate::Wander,
            "DozerAIUpdate" => generals_sim::skirmish::UnitAiUpdate::Dozer,
            "WorkerAIUpdate" => generals_sim::skirmish::UnitAiUpdate::Worker,
            "SupplyTruckAIUpdate" | "ChinookAIUpdate" => {
                generals_sim::skirmish::UnitAiUpdate::SupplyTruck
            }
            _ => generals_sim::skirmish::UnitAiUpdate::Ordinary,
        };
        if let Some(line) = field(module, 1, "MoodAttackCheckRate") {
            ai.mood_check_frames = duration_frames(line)?;
        }
        if let Some(line) = field(module, 1, "AutoAcquireEnemiesWhenIdle") {
            for flag in &line.tokens[1..] {
                match flag.to_ascii_uppercase().as_str() {
                    "YES" => ai.acquisition |= UnitAi::IDLE,
                    "ATTACK_BUILDINGS" => ai.acquisition |= UnitAi::BUILDINGS,
                    "NOTWHILEATTACKING" => ai.acquisition |= UnitAi::NOT_WHILE_ATTACKING,
                    "STEALTHED" => ai.acquisition |= UnitAi::STEALTHED,
                    "NO" => ai.acquisition |= UnitAi::NO,
                    _ => return Err(format!("unknown auto-acquire flag {flag}").into()),
                }
            }
        }
    }
    Ok(ai)
}
