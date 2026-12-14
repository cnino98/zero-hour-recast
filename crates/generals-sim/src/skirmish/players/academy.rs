//! Native `AcademyStats` event counters and ordered post-match advice candidates.
use crate::skirmish::Skirmish;
mod advice;
pub(in crate::skirmish) mod production;
pub(in crate::skirmish) mod timing;

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum AcademyEvent {
    DragSelect,
    ControlGroup,
    DoubleClickAttackMove,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(in crate::skirmish) struct Actions {
    pub drag_selections: u32,
    pub control_groups: u32,
    pub double_click_orders: u32,
    pub generals_points: u32,
    pub garrisons: u32,
    pub upgrades: u32,
    pub guard: u32,
    pub salvage: u32,
    pub cleared_garrisons: u32,
    pub vehicles_recovered: u32,
    pub vehicles_sniped: u32,
    pub vehicles_disguised: u32,
    pub firestorms: u32,
    pub mines: u32,
}

impl Skirmish {
    /// # Errors
    /// Rejects an absent or unoccupied counter owner.
    pub fn record_academy_input(
        &mut self,
        owner: usize,
        event: AcademyEvent,
    ) -> Result<(), &'static str> {
        if owner >= self.slots.len() || !self.slots[owner].occupied {
            return Err("Invalid academy input owner");
        }
        let actions = &mut self.players[owner].academy.actions;
        let counter = match event {
            AcademyEvent::DragSelect => &mut actions.drag_selections,
            AcademyEvent::ControlGroup => &mut actions.control_groups,
            AcademyEvent::DoubleClickAttackMove => &mut actions.double_click_orders,
        };
        *counter = counter.wrapping_add(1);
        Ok(())
    }
}

impl Actions {
    pub const fn new() -> Self {
        Self {
            drag_selections: 0,
            control_groups: 0,
            double_click_orders: 0,
            generals_points: 0,
            garrisons: 0,
            upgrades: 0,
            guard: 0,
            salvage: 0,
            cleared_garrisons: 0,
            vehicles_recovered: 0,
            vehicles_sniped: 0,
            vehicles_disguised: 0,
            firestorms: 0,
            mines: 0,
        }
    }
}

#[cfg(test)]
mod tests;
