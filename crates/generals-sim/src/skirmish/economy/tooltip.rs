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
mod tests;
