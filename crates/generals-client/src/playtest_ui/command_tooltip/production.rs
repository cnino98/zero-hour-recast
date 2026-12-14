//! Source production popup cost and unmet prerequisites.
use super::Content;
use crate::{
    control_bar::{Command, CommandAction, UiData},
    playtest::Match,
};

pub(in crate::playtest_ui) fn description(
    command: &Command,
    battle: &Match,
    data: &UiData,
) -> Content {
    let mut content = Content::new(&command.label, &command.description);
    content.hotkey = command.label_hotkey;
    if let CommandAction::Research(index) = command.action {
        super::research::populate(&mut content, command, battle, data, index);
        return content;
    }
    if matches!(command.action, CommandAction::Overcharge)
        && !command.description.is_empty()
        && let Some(&id) = battle.selected.first()
    {
        content.description.push('\n');
        content.description.push_str(data.label(
            if battle.simulation.entities[id].overcharge_active() {
                "TOOLTIP:TooltipNukeReactorOverChargeIsOn"
            } else {
                "TOOLTIP:TooltipNukeReactorOverChargeIsOff"
            },
        ));
    }
    let Some(product) = command.action.product() else {
        return content;
    };
    let game = &battle.simulation;
    let body = &mut content.description;
    if !command.description.is_empty()
        && let Some(&builder) = battle.selected.first()
        && let Some(status) = game.production_tooltip_status(builder, product)
    {
        use generals_sim::skirmish::ProductionTooltipStatus;
        let label = match status {
            ProductionTooltipStatus::Money => "TOOLTIP:TooltipNotEnoughMoneyToBuild",
            ProductionTooltipStatus::Queue => "TOOLTIP:TooltipCannotPurchaseBecauseQueueFull",
            ProductionTooltipStatus::Parking => "TOOLTIP:TooltipCannotBuildUnitBecauseParkingFull",
            ProductionTooltipStatus::Limit
                if game.catalog[product]
                    .kind_of
                    .iter()
                    .any(|kind| kind == "STRUCTURE") =>
            {
                let label = "TOOLTIP:TooltipCannotBuildBuildingBecauseMaximumNumber";
                if data.labels.contains_key(&label.to_ascii_lowercase()) {
                    label
                } else {
                    "TOOLTIP:TooltipCannotBuildUnitBecauseMaximumNumber"
                }
            }
            ProductionTooltipStatus::Limit => "TOOLTIP:TooltipCannotBuildUnitBecauseMaximumNumber",
        };
        body.push_str("\n\n");
        body.push_str(data.label(label));
    }
    let requirements = requirements(battle, data, product);
    if !requirements.is_empty() {
        if !body.is_empty() {
            body.push('\n');
        }
        body.push_str(
            &data
                .label("CONTROLBAR:Requirements")
                .replace("%s", &requirements.join(", ")),
        );
    }
    let cost = game.build_cost(0, product);
    if cost > 0 {
        content.cost = data.label("TOOLTIP:Cost").replace("%d", &cost.to_string());
    }
    content
}

fn requirements(battle: &Match, data: &UiData, product: usize) -> Vec<String> {
    let game = &battle.simulation;
    let rules = &game.catalog[product].build_rules;
    let mut missing = Vec::new();
    for alternatives in &rules.objects {
        let required: Vec<_> = alternatives
            .iter()
            .filter_map(|name| game.catalog.iter().position(|unit| &unit.name == name))
            .collect();
        if required.iter().any(|&index| {
            game.entities.iter().any(|actor| {
                actor.owner == 0
                    && actor.complete()
                    && game.catalog[actor.type_index].equivalent_to(&game.catalog[index])
            })
        }) {
            continue;
        }
        // ThingTemplate::parsePrerequisiteUnit makes each Object row a separate
        // prerequisite. getRequiresList reports the final OR pair after its
        // cumulative ownership walk, then the popup joins rows with commas.
        let labels: Vec<_> = required[required.len().saturating_sub(2)..]
            .iter()
            .map(|&index| data.units[index].name.as_str())
            .collect();
        if !labels.is_empty() {
            missing.push(labels.join(&format!(" {} ", data.label("CONTROLBAR:OrRequirement"))));
        }
    }
    missing.extend(
        rules
            .sciences
            .iter()
            .filter(|name| !game.players[0].has_science(name))
            .map(|_| data.label("CONTROLBAR:GeneralsPromotion").to_owned()),
    );
    missing
}
