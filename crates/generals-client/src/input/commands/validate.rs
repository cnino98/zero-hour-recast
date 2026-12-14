//! File-loaded commands must satisfy the translated command schema before dispatch.
use super::{ActorOrder, CommandAction, CommandMode, Kind, Message, Queue};
use generals_sim::skirmish::{PowerTarget, Skirmish};

impl Queue {
    pub(crate) fn validate(&self, game: &Skirmish) -> Result<(), String> {
        if self.executing || !self.members.is_empty() || !self.drawables.is_empty() {
            return Err("Saved command queue is inside a dispatch".into());
        }
        messages(&self.pending, game)
    }
}

pub(super) fn messages(messages: &[Message], game: &Skirmish) -> Result<(), String> {
    for message in messages {
        if message.owner >= game.players.len()
            || message
                .selected
                .iter()
                .any(|&(id, owner)| id >= game.entities.len() || owner >= game.players.len())
            || !kind(&message.kind, game)
        {
            return Err("Saved command contains an invalid object or command argument".into());
        }
    }
    Ok(())
}

pub const fn mode(mode: &CommandMode, game: &Skirmish) -> bool {
    match mode {
        CommandMode::FireWeapon(slot)
        | CommandMode::FireWeaponAtObject(slot)
        | CommandMode::ClearMines(slot)
        | CommandMode::SnipeVehicle(slot) => *slot < 3,
        CommandMode::Power { caster, .. } => *caster < game.entities.len(),
        _ => true,
    }
}

const fn action(action: &CommandAction, game: &Skirmish) -> bool {
    match action {
        CommandAction::Produce(unit) => *unit < game.catalog.len(),
        CommandAction::ExitContainer(object) => *object < game.entities.len(),
        CommandAction::FireWeapon(slot)
        | CommandAction::FireWeaponAtSelf(slot)
        | CommandAction::FireWeaponAtObject(slot)
        | CommandAction::ClearMines(slot)
        | CommandAction::SnipeVehicle(slot)
        | CommandAction::SwitchWeapon(slot) => *slot < 3,
        CommandAction::NativePower(power) => match power.aim {
            crate::control_bar::PowerAim::Construct(unit) => unit < game.catalog.len(),
            _ => true,
        },
        _ => true,
    }
}

fn power_target(target: &PowerTarget, game: &Skirmish) -> bool {
    match target {
        PowerTarget::None => true,
        PowerTarget::Object(id) => *id < game.entities.len(),
        PowerTarget::Position(point) => point.iter().all(|value| value.is_finite()),
        PowerTarget::Position3D(point) => point.iter().all(|value| value.is_finite()),
        PowerTarget::Construction { position, angle } => {
            position.iter().all(|value| value.is_finite()) && angle.is_finite()
        }
    }
}

fn kind(kind: &Kind, game: &Skirmish) -> bool {
    let object = |id: &usize| *id < game.entities.len();
    match kind {
        Kind::Academy { owner, .. } => *owner < game.players.len(),
        Kind::Action(command) => action(command, game),
        Kind::Targeted {
            mode: command,
            target,
            ..
        } => mode(command, game) && target.as_ref().is_none_or(object),
        Kind::Power { caster, target, .. } => object(caster) && power_target(target, game),
        Kind::Force { target, .. } => target.as_ref().is_none_or(object),
        Kind::Rally { object: id, .. }
        | Kind::Attack(id)
        | Kind::Board(id)
        | Kind::ExitContainer(id) => object(id),
        Kind::Context {
            mode: command,
            target,
        } => {
            object(target)
                && matches!(
                    command,
                    CommandMode::Hijack
                        | CommandMode::CarBomb
                        | CommandMode::Sabotage
                        | CommandMode::Capture
                        | CommandMode::Hack(_)
                        | CommandMode::DisableBuilding
                )
        }
        Kind::ActorContext(order) => match order {
            ActorOrder::Repair(id)
            | ActorOrder::Attack(id)
            | ActorOrder::AssistBuild(id)
            | ActorOrder::Deliver(id) => object(id),
            ActorOrder::Harvest(id) => *id < game.supplies.len(),
            ActorOrder::Rally(_) => true,
        },
        Kind::Build { unit, angle, .. } => *unit < game.catalog.len() && angle.is_finite(),
        Kind::Select { added, .. } => added.iter().all(object),
        Kind::Recall { members, .. } | Kind::Deselect(members) => members.iter().all(object),
        _ => true,
    }
}
