//! ControlBarPopupDescription.cpp: upgrade ownership, cost and status precedence.
use super::Content;
use crate::{
    control_bar::{Command, UiData},
    playtest::Match,
};

// ControlBarPopupDescription checks MAX_BUILD_QUEUE_BUTTONS, not queue capacity.
const MAX_BUILD_QUEUE_BUTTONS: usize = 9;

pub(super) fn populate(
    content: &mut Content,
    command: &Command,
    battle: &Match,
    data: &UiData,
    index: usize,
) {
    let Some(&id) = battle.selected.first() else {
        return;
    };
    let game = &battle.simulation;
    let actor = &game.entities[id];
    let Some(upgrade) = game.catalog[actor.type_index]
        .maintenance
        .research
        .get(index)
    else {
        return;
    };
    let owned =
        game.has_upgrade(actor.owner, &upgrade.name) || game.object_has_upgrade(id, &upgrade.name);
    if !owned && !upgrade.player && !game.object_affected_by_upgrade(id, &upgrade.name) {
        content.description = replacement(
            &command.conflicting_description,
            data,
            "TOOLTIP:HasConflictingUpgradeDefault",
        );
    } else if owned {
        content.description = replacement(
            &command.purchased_description,
            data,
            "TOOLTIP:AlreadyUpgradedDefault",
        );
    } else {
        let in_progress = game.upgrade_in_progress(actor.owner, &upgrade.name);
        if !command.description.is_empty() && !in_progress {
            let status = if actor.queue.len() == MAX_BUILD_QUEUE_BUTTONS {
                Some("TOOLTIP:TooltipCannotPurchaseBecauseQueueFull")
            } else if game.players[actor.owner].cash < upgrade.cost {
                Some("TOOLTIP:TooltipNotEnoughMoneyToBuild")
            } else {
                None
            };
            if let Some(status) = status {
                content.description.push_str("\n\n");
                content.description.push_str(data.label(status));
            }
        }
        if upgrade.cost > 0 {
            content.cost = data
                .label("TOOLTIP:Cost")
                .replace("%d", &upgrade.cost.to_string());
        }
        if command
            .sciences
            .iter()
            .any(|science| !game.players[actor.owner].has_science(science))
        {
            if !content.description.is_empty() {
                content.description.push('\n');
            }
            content.description.push_str(
                &data
                    .label("CONTROLBAR:Requirements")
                    .replace("%s", data.label("CONTROLBAR:GeneralsPromotion")),
            );
        }
    }
}

fn replacement(authored: &str, data: &UiData, default: &str) -> String {
    if authored.is_empty() {
        data.label(default).to_owned()
    } else {
        authored.to_owned()
    }
}
