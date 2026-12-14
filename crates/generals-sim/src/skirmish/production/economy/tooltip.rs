//! Read-only `BuildAssistant::canMakeUnit` reasons consumed by the command popup.
use crate::skirmish::Skirmish;

#[derive(Debug, PartialEq, Eq)]
pub enum ProductionTooltipStatus {
    Money,
    Queue,
    Parking,
    Limit,
}

impl Skirmish {
    /// Only reasons for which `ControlBarPopupDescription` displays a status row.
    #[must_use]
    pub fn production_tooltip_status(
        &self,
        producer: usize,
        product: usize,
    ) -> Option<ProductionTooltipStatus> {
        let actor = self.entities.get(producer)?;
        self.catalog.get(product)?;
        // BuildAssistant's explicit script guards precede player limits.
        if actor.disabled_status & ((1 << 11) | (1 << 12)) != 0 {
            return None;
        }
        if !self.can_build_more(actor.owner, product) {
            return Some(ProductionTooltipStatus::Limit);
        }
        if !self.production_possible(producer, product) {
            return None;
        }
        let template = &self.catalog[actor.type_index];
        if template.production.is_some() {
            // ProductionUpdate::canQueueCreateUnit tests parking before queue.
            if template.parking.is_some() && !self.parking_available(producer, product) {
                return Some(ProductionTooltipStatus::Parking);
            }
            if !self.production_queue_available(producer) {
                return Some(ProductionTooltipStatus::Queue);
            }
        }
        (self.players[actor.owner].cash < self.build_cost(actor.owner, product))
            .then_some(ProductionTooltipStatus::Money)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skirmish::{Kind, TypeLimit, tests};

    #[test]
    fn popup_production_reasons_preserve_max_prerequisite_parking_queue_and_money_order() {
        let mut game = tests::game();
        let kind = game.type_for(0, Kind::Factory).unwrap();
        let product = game.type_for(0, Kind::Tank).unwrap();
        // The shared synthetic catalog names every type "Fixture". Native command
        // lookup uses template identity, so give this requested product its own name.
        game.catalog[product].name = "PopupProductionTank".into();
        let producer = game.spawn(kind, 0, [350.0, 250.0], true);
        game.catalog[kind].buildable_objects = vec![game.catalog[product].name.clone()];
        game.players[0].cash = 0;
        assert_eq!(
            game.production_tooltip_status(producer, product),
            Some(ProductionTooltipStatus::Money)
        );
        game.players[0].cash = 10_000;
        for _ in 0..9 {
            game.train(producer, product).unwrap();
        }
        game.players[0].cash = 0;
        let queue = game.entities[producer].queue.len();
        assert_eq!(
            game.production_tooltip_status(producer, product),
            Some(ProductionTooltipStatus::Queue)
        );
        game.catalog[product].build_rules.sciences = vec!["MissingScience".into()];
        assert_eq!(game.production_tooltip_status(producer, product), None);
        game.catalog[product].build_rules.limit = TypeLimit::Count(1);
        assert_eq!(
            game.production_tooltip_status(producer, product),
            Some(ProductionTooltipStatus::Limit)
        );
        game.entities[producer].disabled_status |= 1 << 11;
        assert_eq!(game.production_tooltip_status(producer, product), None);
        assert_eq!(game.entities[producer].queue.len(), queue);
        assert_eq!(game.players[0].cash, 0);
    }
}
