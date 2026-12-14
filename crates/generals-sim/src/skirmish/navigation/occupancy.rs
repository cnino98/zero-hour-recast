//! Ground-cell claims from `AIPathfind.cpp` `updateGoal`, `updatePos`,
//! `removeGoal`, `setGoalUnit` and `setPosUnit` at the pinned source revision.
//! One position/goal owner per cell is intentional; fixed occupants retain their
//! position claim when another object crosses their cell.

mod claims;
mod info;
mod snap;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::grid::{CellInfo, LayerCell, RouteUnits};
use crate::skirmish::movement::grid_coordinate;
use crate::skirmish::{CELL_SIZE, Cell, GroupKind, MovementSurface, Order, Skirmish, startup};

#[derive(serde::Serialize, serde::Deserialize)]
pub(in crate::skirmish) struct Occupancy {
    claims: claims::Claims,
    infos: Arc<BTreeMap<LayerCell, CellInfo>>,
    // Preserve canonical iteration; owner mutations also update direct cell slots.
    goals: BTreeMap<LayerCell, usize>,
    positions: BTreeMap<LayerCell, usize>,
    aircraft_goals: BTreeMap<Cell, usize>,
    goal_cells: Vec<Option<LayerCell>>,
    position_cells: Vec<Option<LayerCell>>,
}

impl crate::grid::occupancy::ActorOccupancy<'_> {
    pub(crate) fn cell_index(&self, cell: Cell) -> Option<usize> {
        self.game.grid.contains(cell).then(|| {
            usize::from(cell.y) * usize::from(self.game.grid.width()) + usize::from(cell.x)
        })
    }

    pub(crate) fn compute_cell_flags(&self, cell: Cell) -> u8 {
        use crate::grid::occupancy::{
            FIXED_ALLY, FIXED_ENEMY, GOAL, IDLE_POSITION, MOVING_ALLY, TRANSIENT_ALLY,
            TRANSIENT_ENEMY, WIDTH_BLOCKER,
        };
        let game = self.game;
        let node = LayerCell {
            cell,
            layer: self.layer,
        };
        let [position, goal] = game.occupancy.claims.at(node);
        let mut flags = if goal.is_some() && goal != position {
            GOAL
        } else {
            0
        };
        let Some(other) = position else {
            return flags;
        };
        let unit = &game.entities[other];
        // Width and idle policy includes the actor and ignored/dead claimants
        // exactly as the original independent cell-info scans did.
        if goal == position
            && unit.alive()
            && game.catalog[unit.type_index].crush.crushable_level > 0
        {
            flags |= WIDTH_BLOCKER;
        }
        if matches!(unit.ai.order, Order::Idle) {
            flags |= IDLE_POSITION;
        }
        let actor = &game.entities[self.actor];
        if other == self.actor || Some(other) == actor.ai.ignored_producer || !unit.alive() {
            return flags;
        }
        let ally = game.allied(actor.owner, unit.owner);
        let transient = goal != position;
        if transient && ally {
            flags |= MOVING_ALLY;
        }
        // AIPathfind.h enables INFANTRY_MOVES_THROUGH_INFANTRY. The source
        // records the moving-ally flag before applying that exemption.
        if matches!(
            game.catalog[actor.type_index].group_kind,
            GroupKind::Infantry
        ) && matches!(
            game.catalog[unit.type_index].group_kind,
            GroupKind::Infantry
        ) {
            return flags;
        }
        if transient && ally {
            flags |= TRANSIENT_ALLY;
        } else if transient && !game.can_crush(self.actor, other) {
            flags |= TRANSIENT_ENEMY;
        } else if ally {
            flags |= FIXED_ALLY;
        } else if !transient && !game.can_crush(self.actor, other) {
            flags |= FIXED_ENEMY;
        }
        flags
    }
}

impl Occupancy {
    pub(in crate::skirmish) fn new() -> Self {
        Self {
            claims: claims::Claims::new(),
            infos: Arc::new(BTreeMap::new()),
            goals: BTreeMap::new(),
            positions: BTreeMap::new(),
            aircraft_goals: BTreeMap::new(),
            goal_cells: Vec::new(),
            position_cells: Vec::new(),
        }
    }

    pub(in crate::skirmish) fn goal_cell(&self, id: usize) -> Option<Cell> {
        self.goal_cells
            .get(id)
            .copied()
            .flatten()
            .map(|node| node.cell)
    }

    pub(in crate::skirmish) fn position_owner_on(&self, node: LayerCell) -> Option<usize> {
        self.claims.at(node)[0]
    }

    fn goal_owner_on(&self, node: LayerCell) -> Option<usize> {
        self.claims.at(node)[1]
    }

    fn set_position_owner(&mut self, node: LayerCell, owner: Option<usize>) {
        if let Some(owner) = owner {
            self.positions.insert(node, owner);
        } else {
            self.positions.remove(&node);
        }
        let goal = self.goal_owner_on(node);
        self.claims.set(node, [owner, goal]);
    }

    fn set_goal_owner(&mut self, node: LayerCell, owner: Option<usize>) {
        if let Some(owner) = owner {
            self.goals.insert(node, owner);
        } else {
            self.goals.remove(&node);
        }
        let position = self.position_owner_on(node);
        self.claims.set(node, [position, owner]);
    }

    pub(in crate::skirmish) fn landing_claimed(&self, cell: Cell) -> bool {
        self.goal_owner_on(LayerCell { cell, layer: 1 }).is_some()
    }

    pub(in crate::skirmish) fn clear(&mut self) {
        Arc::make_mut(&mut self.infos).clear();
        self.goals.clear();
        self.positions.clear();
        self.claims.clear();
        self.aircraft_goals.clear();
        self.goal_cells.clear();
        self.position_cells.clear();
    }

    fn claim_info(&mut self, node: LayerCell) -> bool {
        if self.infos.contains_key(&node) {
            return true;
        }
        if self.infos.len() == crate::grid::CELL_INFO_CAPACITY {
            eprintln!("Original pathfinder INFO pool exhausted: 30000 retained cells");
            return false;
        }
        Arc::make_mut(&mut self.infos).insert(node, CellInfo::new(node));
        true
    }

    fn release_info(&mut self, node: LayerCell, obstacle: bool) {
        if !obstacle
            && self.claims.at(node) == [None; 2]
            && (node.layer != 1 || !self.aircraft_goals.contains_key(&node.cell))
        {
            Arc::make_mut(&mut self.infos).remove(&node);
        }
    }
}

impl Skirmish {
    pub(in crate::skirmish) fn refresh_occupancy(&mut self) {
        self.occupancy.goal_cells.resize(self.entities.len(), None);
        self.occupancy
            .position_cells
            .resize(self.entities.len(), None);
        for id in 0..self.entities.len() {
            // Finalized native Objects have left GameLogic's object list.
            if !self.entities[id].exists() {
                continue;
            }
            self.update_position_claim(id);
            if self.entities[id].alive()
                && matches!(self.entities[id].ai.order, Order::Idle)
                && self.entities[id].ai.blocking.temporary_goal().is_none()
            {
                self.reserve_goal(id, self.entities[id].position);
            }
        }
    }

    fn ground_mobile(&self, id: usize) -> bool {
        let actor = &self.entities[id];
        let unit = &self.catalog[actor.type_index];
        actor.alive()
            && !actor.containment.nested_removed
            && !actor.disabled_held()
            && !actor.masked()
            && unit.speed > 0.0
            && (matches!(unit.movement_surface, MovementSurface::Ground) || actor.landed())
    }

    pub(in crate::skirmish) fn movement_cell(&self, id: usize, point: [f32; 2]) -> Option<Cell> {
        let unit = &self.catalog[self.entities[id].type_index];
        let (_, centered) = startup::radius_and_center(&unit.footprint(point, 0.0));
        let offset = if centered { 0.0 } else { 0.5 };
        Some(Cell {
            x: grid_coordinate(offset + point[0] / CELL_SIZE, self.grid.width())?,
            y: grid_coordinate(offset + point[1] / CELL_SIZE, self.grid.height())?,
        })
    }

    pub(in crate::skirmish) fn body_cells(&self, id: usize, center: Cell) -> Vec<Cell> {
        self.body_cells_for(id, center, false)
    }

    /// Aircraft branch of `Pathfinder::checkDestination`; every footprint cell
    /// must exist, but only another aircraft's destination prevents placement.
    pub(in crate::skirmish) fn aircraft_destination_unclaimed(
        &self,
        id: usize,
        center: Cell,
    ) -> bool {
        let unit = &self.catalog[self.entities[id].type_index];
        let (radius, centered) = startup::radius_and_center(&unit.footprint([0.0, 0.0], 0.0));
        let above = radius + i32::from(centered);
        for x in i32::from(center.x) - radius..i32::from(center.x) + above {
            for y in i32::from(center.y) - radius..i32::from(center.y) + above {
                let (Ok(x), Ok(y)) = (u16::try_from(x), u16::try_from(y)) else {
                    return false;
                };
                let cell = Cell { x, y };
                if !self.grid.contains(cell)
                    || self
                        .occupancy
                        .aircraft_goals
                        .get(&cell)
                        .is_some_and(|owner| *owner != id)
                {
                    return false;
                }
            }
        }
        true
    }

    fn body_cells_for(&self, id: usize, center: Cell, remove_goal: bool) -> Vec<Cell> {
        let unit = &self.catalog[self.entities[id].type_index];
        let (mut radius, centered) = startup::radius_and_center(&unit.footprint([0.0, 0.0], 0.0));
        if remove_goal && radius == 0 {
            radius = 1;
        }
        let above = radius + i32::from(centered);
        let mut result = Vec::new();
        for x in i32::from(center.x) - radius..i32::from(center.x) + above {
            for y in i32::from(center.y) - radius..i32::from(center.y) + above {
                if let (Ok(x), Ok(y)) = (u16::try_from(x), u16::try_from(y)) {
                    let cell = Cell { x, y };
                    if self.grid.contains(cell) {
                        result.push(cell);
                    }
                }
            }
        }
        result
    }

    fn claim_nodes(
        &self,
        id: usize,
        center: LayerCell,
        ground: bool,
        remove_goal: bool,
    ) -> Vec<LayerCell> {
        let mut nodes = Vec::new();
        for cell in self.body_cells_for(id, center.cell, remove_goal) {
            nodes.push(self.navigation.resolve_layer(LayerCell {
                cell,
                layer: center.layer,
            }));
            if ground && center.layer != 1 {
                nodes.push(LayerCell { cell, layer: 1 });
            }
        }
        nodes
    }

    pub(in crate::skirmish) fn remove_goal(&mut self, id: usize) {
        let Some(center) = self.occupancy.goal_cells.get_mut(id).and_then(Option::take) else {
            return;
        };
        for node in self.claim_nodes(id, center, true, true) {
            if self.occupancy.goal_owner_on(node) == Some(id) {
                self.occupancy.set_goal_owner(node, None);
            }
            if node.layer == 1 && self.occupancy.aircraft_goals.get(&node.cell) == Some(&id) {
                self.occupancy.aircraft_goals.remove(&node.cell);
            }
            self.occupancy
                .release_info(node, self.navigation.layer_obstacle(node));
        }
    }

    pub(in crate::skirmish) fn remove_position(&mut self, id: usize) {
        let Some(center) = self
            .occupancy
            .position_cells
            .get_mut(id)
            .and_then(Option::take)
        else {
            return;
        };
        for node in self.claim_nodes(id, center, true, false) {
            if self.occupancy.position_owner_on(node) == Some(id) {
                self.occupancy.set_position_owner(node, None);
                self.occupancy
                    .release_info(node, self.navigation.layer_obstacle(node));
            }
        }
    }

    fn aircraft_goal(&self, id: usize) -> bool {
        let actor = &self.entities[id];
        let unit = &self.catalog[actor.type_index];
        actor.alive()
            && !actor.containment.nested_removed
            && !actor.masked()
            && !matches!(unit.ai.update, crate::skirmish::UnitAiUpdate::Absent)
            && actor.active_locomotor(unit).ground.is_none()
            && actor.active_locomotor(unit).flight.is_some()
    }

    fn reserve_aircraft_goal(&mut self, id: usize, point: [f32; 2]) {
        self.remove_goal(id);
        if !self.aircraft_goal(id) {
            return;
        }
        let Some(cell) = self.movement_cell(id, point) else {
            return;
        };
        self.occupancy.goal_cells.resize(self.entities.len(), None);
        self.occupancy.goal_cells[id] = Some(LayerCell { cell, layer: 1 });
        for cell in self.body_cells(id, cell) {
            if self.occupancy.claim_info(LayerCell { cell, layer: 1 }) {
                self.occupancy.aircraft_goals.insert(cell, id);
            }
        }
    }

    pub(in crate::skirmish) fn reserve_goal(&mut self, id: usize, point: [f32; 2]) {
        let layer = self.entities[id]
            .ai
            .path
            .optimized
            .back()
            .map_or(self.entities[id].layer, |node| node.layer);
        self.reserve_goal_on(id, point, layer);
    }

    pub(in crate::skirmish) fn reserve_goal_on(&mut self, id: usize, point: [f32; 2], layer: u8) {
        if !self.ground_mobile(id) {
            self.reserve_aircraft_goal(id, point);
            return;
        }
        let Some(cell) = self.movement_cell(id, point) else {
            return;
        };
        let node = LayerCell { cell, layer };
        self.occupancy.goal_cells.resize(self.entities.len(), None);
        if self.occupancy.goal_cells[id] == Some(node) {
            return;
        }
        self.remove_goal(id);
        self.occupancy.goal_cells[id] = Some(node);
        let ground = self.movement_terrain.bridge_end_interacts(
            layer,
            self.object_position(id),
            self.catalog[self.entities[id].type_index].geometry.minor,
        );
        for node in self.claim_nodes(id, node, ground, false) {
            if self.occupancy.claim_info(node) {
                self.occupancy.set_goal_owner(node, Some(id));
            }
        }
    }

    pub(in crate::skirmish) fn update_position_claim(&mut self, id: usize) {
        self.notify_terrain_movement(id);
        self.occupancy
            .position_cells
            .resize(self.entities.len(), None);
        if !self.ground_mobile(id) {
            if !self.entities[id].alive()
                || self.entities[id].masked()
                || self.entities[id].containment.nested_removed
                || self.entities[id].disabled_held()
            {
                self.remove_goal(id);
            }
            self.remove_position(id);
            return;
        }
        let Some(cell) = self.movement_cell(id, self.entities[id].position) else {
            return;
        };
        let node = LayerCell {
            cell,
            layer: self.entities[id].layer,
        };
        if self.occupancy.position_cells[id] == Some(node) {
            return;
        }
        self.remove_position(id);
        self.occupancy.position_cells[id] = Some(node);
        let ground = self.movement_terrain.bridge_end_interacts(
            node.layer,
            self.object_position(id),
            self.catalog[self.entities[id].type_index].geometry.minor,
        );
        for claimed in self.claim_nodes(id, node, ground, false) {
            // PathfindCell::setPosUnit never overwrites an already fixed owner.
            let [existing, goal] = self.occupancy.claims.at(claimed);
            if existing.is_some() && existing == goal {
                continue;
            }
            if self.occupancy.claim_info(claimed) {
                self.occupancy.set_position_owner(claimed, Some(id));
            }
        }
    }

    /// Selected `Object::canCrushOrSquish(TEST_CRUSH_OR_SQUISH)` branch.
    pub(in crate::skirmish) fn can_crush(&self, id: usize, other: usize) -> bool {
        self.can_squish_only(id, other) || self.can_crush_only(id, other)
    }

    pub(in crate::skirmish) fn can_squish_only(&self, id: usize, other: usize) -> bool {
        !self.entities[id].unmanned()
            && self.object_relationship(id, other) != 2
            && self.catalog[self.entities[id].type_index]
                .crush
                .crusher_level
                > 0
            && self.catalog[self.entities[other].type_index]
                .crush
                .squish_module
                .is_some()
    }

    pub(in crate::skirmish) fn can_crush_only(&self, id: usize, other: usize) -> bool {
        let actor = &self.entities[id];
        let victim = &self.entities[other];
        let level = self.catalog[actor.type_index].crush.crusher_level;
        !actor.unmanned()
            && self.object_relationship(id, other) != 2
            && level != 0
            && level > self.catalog[victim.type_index].crush.crushable_level
    }

    /// `checkForMovement` checks claim identity, not velocity or the UI order.
    /// A position with the same goal owner is fixed even during an active task.
    pub(in crate::skirmish) fn route_units(&self, id: usize) -> RouteUnits<'_> {
        self.route_units_on(id, self.entities[id].layer)
    }

    pub(in crate::skirmish) fn route_units_on(&self, id: usize, layer: u8) -> RouteUnits<'_> {
        let actor = &self.entities[id];
        let mut result: RouteUnits<'_> = self.path_info_on(layer);
        result.actor = Some(crate::grid::occupancy::ActorOccupancy::new(self, id, layer));
        result.downhill_only = actor
            .active_locomotor(&self.catalog[actor.type_index])
            .ground
            .as_ref()
            .is_some_and(|rules| rules.downhill_only);
        if self.catalog[actor.type_index]
            .kind_of
            .iter()
            .any(|kind| kind == "DOZER")
        {
            result.dozer_obstacles = self
                .navigation_obstacles
                .obstacle_owners()
                .filter_map(|(node, owner)| {
                    let friendly = match owner.id {
                        crate::skirmish::movement::obstacles::OwnerId::Actor(other) => {
                            self.object_relationship(id, other) != 0
                        }
                        crate::skirmish::movement::obstacles::OwnerId::Static(_)
                        | crate::skirmish::movement::obstacles::OwnerId::Neutral(_) => {
                            !self.enemies(actor.owner, owner.player)
                        }
                        crate::skirmish::movement::obstacles::OwnerId::Fence(_) => false,
                    };
                    (node.layer == layer && friendly).then_some(node.cell)
                })
                .collect();
        }
        result.can_path_through_units = actor.ai.blocking.path_through_units;
        result
    }

    /// Fresh retained INFO for source hierarchy/path-cost queries, which do not
    /// inspect actor-relative collision classes or unavailable destinations.
    pub(in crate::skirmish) fn layer_path_info(&self) -> BTreeMap<u8, RouteUnits<'static>> {
        std::iter::once(1)
            .chain(self.movement_terrain.path_layers())
            .map(|layer| (layer, self.path_info_on(layer)))
            .collect()
    }

    fn path_info_on(&self, layer: u8) -> RouteUnits<'static> {
        let mut result = RouteUnits::new();
        result.info_available = crate::grid::CELL_INFO_CAPACITY - self.occupancy.infos.len();
        // Searches share the current authoritative INFO; no per-layer copy or cache.
        result.shared_info = Some((layer, Arc::clone(&self.occupancy.infos)));
        result
    }

    /// The fixed-unit branch of native checkForMovement for line callbacks.
    /// Query the current cell claims rather than materializing every map cell's
    /// actor-relative flags for each retained-route sample.
    pub(in crate::skirmish) fn fixed_unit_blocks(&self, id: usize, cell: Cell) -> bool {
        self.fixed_unit_blocks_on(
            id,
            LayerCell {
                cell,
                layer: self.entities[id].layer,
            },
        )
    }

    pub(in crate::skirmish) fn fixed_unit_blocks_on(&self, id: usize, cell: LayerCell) -> bool {
        let cell = self.navigation.resolve_layer(cell);
        let [position, goal] = self.occupancy.claims.at(cell);
        let Some(other) = position else {
            return false;
        };
        let actor = &self.entities[id];
        let target = &self.entities[other];
        if other == id
            || Some(other) == actor.ai.ignored_producer
            || !target.alive()
            || goal != Some(other)
        {
            return false;
        }
        let infantry = |index: usize| matches!(self.catalog[index].group_kind, GroupKind::Infantry);
        !(infantry(actor.type_index) && infantry(target.type_index))
            && (self.allied(actor.owner, target.owner) || !self.can_crush(id, other))
    }

    pub(in crate::skirmish) fn destination_unclaimed_on(&self, id: usize, node: LayerCell) -> bool {
        let actor = &self.entities[id];
        self.body_cells(id, node.cell).into_iter().all(|cell| {
            let cell = self.navigation.resolve_layer(LayerCell {
                cell,
                layer: node.layer,
            });
            let [position, goal] = self.occupancy.claims.at(cell);
            let Some(owner) = goal else {
                return true;
            };
            owner == id
                || Some(owner) == actor.ai.ignored_producer
                || !self.entities[owner].alive()
                || (!self.allied(actor.owner, self.entities[owner].owner)
                    && (position != Some(owner) || self.can_crush(id, owner)))
        })
    }

    pub(in crate::skirmish) fn unavailable_goals(&self, id: usize) -> BTreeSet<Cell> {
        self.unavailable_goals_on(id, self.entities[id].layer)
    }

    pub(in crate::skirmish) fn unavailable_goals_on(&self, id: usize, layer: u8) -> BTreeSet<Cell> {
        let actor = &self.entities[id];
        let unit = &self.catalog[actor.type_index];
        let (radius, centered) = startup::radius_and_center(&unit.footprint(actor.position, 0.0));
        let above = radius + i32::from(centered);
        let mut result = Vec::new();
        for (&node, &owner) in &self.occupancy.goals {
            if node.layer != layer {
                continue;
            }
            let cell = node.cell;
            if owner == id
                || Some(owner) == actor.ai.ignored_producer
                || !self.entities[owner].alive()
                || (!self.allied(actor.owner, self.entities[owner].owner)
                    && (self.occupancy.position_owner_on(node) != Some(owner)
                        || self.can_crush(id, owner)))
            {
                continue;
            }
            for x in i32::from(cell.x) - above + 1..=i32::from(cell.x) + radius {
                for y in i32::from(cell.y) - above + 1..=i32::from(cell.y) + radius {
                    if let (Ok(x), Ok(y)) = (u16::try_from(x), u16::try_from(y)) {
                        let cell = Cell { x, y };
                        if self.grid.contains(cell) {
                            result.push(cell);
                        }
                    }
                }
            }
        }
        result.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Arc, LayerCell, MovementSurface};
    use crate::grid::occupancy as claims;
    use crate::skirmish::{Kind, tests::game};

    fn any_claim(game: &super::Skirmish, actor: usize, flag: u8) -> bool {
        let units = game.route_units(actor);
        game.occupancy
            .positions
            .keys()
            .chain(game.occupancy.goals.keys())
            .any(|node| {
                node.layer == game.entities[actor].layer && units.cell_flags(node.cell) & flag != 0
            })
    }

    #[test]
    fn global_infos_are_bounded_shared_by_claims_and_distinct_between_layers() {
        let mut occupancy = super::Occupancy::new();
        for y in 0..150 {
            for x in 0..200 {
                let node = crate::grid::LayerCell {
                    cell: super::Cell { x, y },
                    layer: 1,
                };
                assert!(occupancy.claim_info(node));
                occupancy.set_position_owner(node, Some(0));
            }
        }
        let ground = crate::grid::LayerCell {
            cell: super::Cell { x: 0, y: 0 },
            layer: 1,
        };
        let upper = crate::grid::LayerCell {
            cell: ground.cell,
            layer: 2,
        };
        assert!(occupancy.claim_info(ground));
        assert!(!occupancy.claim_info(upper));
        assert_eq!(occupancy.claims.at(upper), [None; 2]);
        occupancy.set_goal_owner(ground, Some(1));
        occupancy.set_position_owner(ground, None);
        occupancy.release_info(ground, false);
        assert!(!occupancy.claim_info(upper));
        occupancy.set_goal_owner(ground, None);
        occupancy.release_info(ground, false);
        assert!(occupancy.claim_info(upper));
        assert_eq!(occupancy.infos.len(), crate::grid::CELL_INFO_CAPACITY);
        assert_eq!(occupancy.claims.at(ground), [None; 2]);
        assert_eq!(occupancy.claims.at(upper), [None; 2]);
    }

    #[test]
    fn obstacle_info_retains_its_original_coordinates_until_actual_clear_cell_release() {
        let mut occupancy = super::Occupancy::new();
        let node = LayerCell {
            cell: super::Cell { x: 4, y: 5 },
            layer: 1,
        };
        let shifted = LayerCell {
            cell: super::Cell { x: 3, y: 4 },
            layer: 1,
        };
        assert!(occupancy.claim_info(node));
        Arc::make_mut(&mut occupancy.infos).insert(node, crate::grid::CellInfo::new(shifted));
        occupancy.set_position_owner(node, Some(7));
        occupancy.set_position_owner(node, None);
        occupancy.release_info(node, true);
        assert!(occupancy.claim_info(node));
        assert!(
            occupancy
                .infos
                .get(&node)
                .is_some_and(|info| info.coordinate == shifted)
        );
        // removeObstacle at the pinned allocation guard does not release INFO.
        // Only a later releaseInfo on the now-clear cell frees the record.
        assert_eq!(occupancy.infos.len(), 1);
        occupancy.release_info(node, false);
        assert!(occupancy.infos.is_empty());
    }

    #[test]
    fn bridge_end_claims_both_layers_and_removal_releases_both() {
        let mut game = game();
        for id in 0..game.entities.len() {
            game.destroy_maintenance_object(id);
        }
        game.process_update_destruction();
        assert!(game.entities.iter().all(|actor| !actor.exists()));
        assert!(game.occupancy.positions.is_empty());
        assert!(game.occupancy.goals.is_empty());
        let layer = game
            .movement_terrain
            .add_bridge(
                crate::terrain::BridgeGeometry {
                    from: [120.0, 100.0, 20.0],
                    to: [280.0, 100.0, 20.0],
                    corners: [
                        [120.0, 70.0, 20.0],
                        [120.0, 130.0, 20.0],
                        [280.0, 70.0, 20.0],
                        [280.0, 130.0, 20.0],
                    ],
                },
                |_| 0.0,
            )
            .unwrap();
        game.rebuild_navigation();
        let tank = game.type_for(0, Kind::Tank).unwrap();
        let actor = game.spawn(tank, 0, [125.0, 105.0], true);
        game.entities[actor].layer = layer;
        game.update_position_claim(actor);
        game.reserve_goal_on(actor, [125.0, 105.0], layer);
        let cell = game.movement_cell(actor, [125.0, 105.0]).unwrap();
        for node in [LayerCell { cell, layer: 1 }, LayerCell { cell, layer }] {
            assert_eq!(game.occupancy.position_owner_on(node), Some(actor));
            assert_eq!(game.occupancy.goals.get(&node), Some(&actor));
            assert_eq!(game.occupancy.claims.at(node), [Some(actor); 2]);
        }
        game.remove_goal(actor);
        game.remove_position(actor);
        assert!(game.occupancy.goals.is_empty());
        assert!(game.occupancy.positions.is_empty());
        assert!(game.occupancy.infos.is_empty());
        for node in [LayerCell { cell, layer: 1 }, LayerCell { cell, layer }] {
            assert_eq!(game.occupancy.claims.at(node), [None; 2]);
        }
        // A retained upper layer beyond its allocated rectangle uses getCell's
        // native ground fallback for every position and goal footprint cell.
        game.entities[actor].position = [25.0, 105.0];
        game.update_position_claim(actor);
        game.reserve_goal_on(actor, [25.0, 105.0], layer);
        assert!(game.occupancy.infos.keys().all(|node| node.layer == 1));
        assert!(
            game.occupancy.position_owner_on(LayerCell {
                cell: game.movement_cell(actor, [25.0, 105.0]).unwrap(),
                layer: 1
            }) == Some(actor)
        );
    }

    #[test]
    fn aircraft_goal_info_survives_airborne_position_update_and_ground_owner_removal() {
        let mut game = game();
        for id in 0..game.entities.len() {
            game.destroy_maintenance_object(id);
        }
        game.process_update_destruction();
        assert!(game.entities.iter().all(|actor| !actor.exists()));
        let tank = game.type_for(0, Kind::Tank).unwrap();
        let ground = game.spawn(tank, 0, [255.0, 155.0], true);
        game.catalog[tank].locomotor.ground = None;
        game.catalog[tank].locomotor.flight = Some(crate::skirmish::flight::tests::rules(
            crate::skirmish::flight::Appearance::Hover,
        ));
        game.catalog[tank].movement_surface = MovementSurface::Air;
        let aircraft = game.spawn(tank, 0, [105.0, 105.0], true);
        game.reserve_goal(aircraft, [255.0, 155.0]);
        let cell = game.movement_cell(aircraft, [255.0, 155.0]).unwrap();
        game.update_position_claim(aircraft);
        assert_eq!(game.occupancy.aircraft_goals.get(&cell), Some(&aircraft));
        game.remove_goal(ground);
        game.remove_position(ground);
        assert!(
            game.occupancy
                .infos
                .contains_key(&LayerCell { cell, layer: 1 })
        );
        assert!(game.destination_unclaimed_on(
            aircraft,
            crate::grid::LayerCell {
                cell,
                layer: game.entities[aircraft].layer
            }
        ));
        game.remove_goal(aircraft);
        assert!(game.occupancy.aircraft_goals.is_empty());
        assert!(game.occupancy.infos.is_empty());
    }

    #[test]
    fn bulk_context_preserves_overlapping_claims_and_direct_destination_admission() {
        for width in [5.0, 10.0, 16.0] {
            let mut game = game();
            let tank = game.type_for(0, Kind::Tank).unwrap();
            game.catalog[tank].geometry.major = width;
            game.catalog[tank].geometry.minor = width;
            let ids: Vec<_> = (0..12_u16)
                .map(|index| {
                    game.spawn(
                        tank,
                        usize::from(index % 3 == 0),
                        [
                            5.0 + f32::from(index % 4) * 12.0,
                            5.0 + f32::from(index / 4) * 12.0,
                        ],
                        true,
                    )
                })
                .collect();
            for round in 0..4 {
                for (index, &id) in ids.iter().enumerate() {
                    if index % 3 == round {
                        game.reserve_goal(id, [85.0, 35.0]);
                    }
                }
                game.entities[ids[1]].health = if round == 1 { 0.0 } else { 100.0 };
                game.catalog[tank].crush.crusher_level = u8::try_from(round).unwrap();
                game.slots[0].team = (round == 3).then_some(1);
                game.slots[1].team = (round == 3).then_some(1);
                for &id in &ids {
                    game.entities[id].ai.ignored_producer = (round == 2).then_some(ids[0]);
                    assert_context(&game, id);
                }
            }
        }
    }

    fn assert_context(game: &super::Skirmish, id: usize) {
        let flags = game.route_units(id);
        let unavailable = game.unavailable_goals(id);
        for x in 0..20 {
            for y in 0..20 {
                let cell = super::Cell { x, y };
                let position = game
                    .occupancy
                    .positions
                    .get(&crate::grid::LayerCell { cell, layer: 1 });
                let goal = game
                    .occupancy
                    .goals
                    .get(&crate::grid::LayerCell { cell, layer: 1 });
                assert_eq!(flags.has_info(cell), position.is_some() || goal.is_some());
                assert_eq!(
                    flags.cell_flags(cell) & claims::GOAL != 0,
                    goal.is_some() && goal != position
                );
                assert_eq!(
                    flags.cell_flags(cell) & claims::IDLE_POSITION != 0,
                    position.is_some_and(|&owner| {
                        matches!(game.entities[owner].ai.order, super::Order::Idle)
                    })
                );
                assert_eq!(
                    unavailable.contains(&cell),
                    !game.destination_unclaimed_on(
                        id,
                        crate::grid::LayerCell {
                            cell,
                            layer: game.entities[id].layer
                        }
                    )
                );
            }
        }
    }

    #[test]
    fn moving_and_retiring_claims_match_full_owner_removal_with_overlaps() {
        let mut game = game();
        let tank = game.type_for(0, Kind::Tank).unwrap();
        game.catalog[tank].geometry.major = 16.0;
        game.catalog[tank].geometry.minor = 16.0;
        let ids: Vec<_> = (0..64_u16)
            .map(|index| {
                game.spawn(
                    tank,
                    0,
                    [
                        100.0 + f32::from(index % 8) * 8.0,
                        100.0 + f32::from(index / 8) * 8.0,
                    ],
                    true,
                )
            })
            .collect();
        game.refresh_occupancy();
        for id in ids.into_iter().rev() {
            let mut goals = game.occupancy.goals.clone();
            goals.retain(|_, owner| *owner != id);
            game.remove_goal(id);
            assert!(game.occupancy.goals == goals);
            assert!(game.occupancy.goal_cell(id).is_none());
            let mut positions = game.occupancy.positions.clone();
            positions.retain(|_, owner| *owner != id);
            game.entities[id].health = 0.0;
            game.update_position_claim(id);
            assert!(game.occupancy.positions == positions);
            // A repeated retired-object update must preserve other owners.
            game.update_position_claim(id);
            assert!(game.occupancy.positions == positions);
            assert!(game.occupancy.goals == goals);
        }
    }

    #[test]
    fn live_fixed_cell_queries_match_materialized_actor_flags() {
        let mut game = game();
        let tank = game.type_for(0, Kind::Tank).unwrap();
        let infantry = game.type_for(0, Kind::Infantry).unwrap();
        let ids: Vec<_> = (0..24_u16)
            .map(|index| {
                let kind = if index % 2 == 0 { tank } else { infantry };
                game.spawn(
                    kind,
                    usize::from(index % 3 == 0),
                    [
                        100.0 + f32::from(index % 8) * 15.0,
                        100.0 + f32::from(index / 8) * 15.0,
                    ],
                    true,
                )
            })
            .collect();
        for round in 0..4 {
            for (index, &id) in ids.iter().enumerate() {
                if index % 3 == round {
                    game.reserve_goal(id, [450.0, game.entities[id].position[1]]);
                }
            }
            game.catalog[tank].crush.crusher_level = u8::try_from(round).unwrap();
            game.catalog[infantry].crush.squish_module = (round > 1).then_some(0);
            game.slots[0].team = (round == 3).then_some(1);
            game.slots[1].team = (round == 3).then_some(1);
            for &id in &ids {
                game.entities[id].ai.ignored_producer = (round == 2).then_some(ids[0]);
                let flags = game.route_units(id);
                for x in 8..26 {
                    for y in 8..18 {
                        let cell = super::Cell { x, y };
                        assert_eq!(
                            game.fixed_unit_blocks(id, cell),
                            flags.cell_flags(cell) & claims::FIXED_ALLY != 0
                                || flags.cell_flags(cell) & claims::FIXED_ENEMY != 0
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn another_players_allied_goal_is_not_crushable_or_available() {
        let mut game = game();
        for id in 0..game.entities.len() {
            game.destroy_maintenance_object(id);
        }
        game.process_update_destruction();
        assert!(game.entities.iter().all(|actor| !actor.exists()));
        game.slots[0].team = Some(1);
        game.slots[1].team = Some(1);
        let tank = game.type_for(0, Kind::Tank).unwrap();
        game.catalog[tank].crush.crusher_level = 9;
        game.catalog[tank].crush.crushable_level = 0;
        let mover = game.spawn(tank, 0, [55.0, 85.0], true);
        let ally = game.spawn(tank, 1, [155.0, 85.0], true);
        game.refresh_occupancy();
        let cell = game
            .movement_cell(ally, game.entities[ally].position)
            .unwrap();
        assert!(!game.can_crush(mover, ally));
        assert!(!game.destination_unclaimed_on(
            mover,
            crate::grid::LayerCell {
                cell,
                layer: game.entities[mover].layer
            }
        ));
        assert!(game.unavailable_goals(mover).contains(&cell));
        assert!(game.route_units(mover).cell_flags(cell) & claims::FIXED_ALLY != 0);
        assert!(!any_claim(&game, mover, claims::FIXED_ENEMY));
    }

    #[test]
    fn fixed_infantry_can_be_crossed_but_keeps_its_final_goal_and_moving_cost() {
        let mut game = game();
        for id in 0..game.entities.len() {
            game.destroy_maintenance_object(id);
        }
        game.process_update_destruction();
        assert!(game.entities.iter().all(|actor| !actor.exists()));
        game.rebuild_navigation();
        let infantry = game.type_for(0, Kind::Infantry).unwrap();
        let mover = game.spawn(infantry, 0, [55.0, 85.0], true);
        let ally = game.spawn(infantry, 0, [155.0, 85.0], true);
        game.refresh_occupancy();
        let cell = game
            .movement_cell(ally, game.entities[ally].position)
            .unwrap();
        assert!(!any_claim(&game, mover, claims::FIXED_ALLY));
        assert!(!game.destination_unclaimed_on(
            mover,
            crate::grid::LayerCell {
                cell,
                layer: game.entities[mover].layer
            }
        ));
        game.reserve_goal(ally, [255.0, 85.0]);
        assert!(game.route_units(mover).cell_flags(cell) & claims::MOVING_ALLY != 0);
        assert!(game.destination_unclaimed_on(
            mover,
            crate::grid::LayerCell {
                cell,
                layer: game.entities[mover].layer
            }
        ));
    }

    #[test]
    fn source_crush_levels_and_squish_module_control_fixed_enemy_goal_admission() {
        let mut game = game();
        for id in 0..game.entities.len() {
            game.destroy_maintenance_object(id);
        }
        game.process_update_destruction();
        assert!(game.entities.iter().all(|actor| !actor.exists()));
        game.rebuild_navigation();
        let tank = game.type_for(0, Kind::Tank).unwrap();
        let infantry = game.type_for(0, Kind::Infantry).unwrap();
        let mover = game.spawn(tank, 0, [55.0, 85.0], true);
        let victim = game.spawn(infantry, 1, [155.0, 85.0], true);
        game.refresh_occupancy();
        let cell = game
            .movement_cell(victim, game.entities[victim].position)
            .unwrap();
        assert!(!game.destination_unclaimed_on(
            mover,
            crate::grid::LayerCell {
                cell,
                layer: game.entities[mover].layer
            }
        ));
        assert!(game.route_units(mover).cell_flags(cell) & claims::FIXED_ENEMY != 0);
        assert!(!any_claim(&game, mover, claims::FIXED_ALLY));
        game.entities[mover].ai.ignored_producer = Some(victim);
        assert!(!any_claim(&game, mover, claims::FIXED_ENEMY));
        assert!(game.destination_unclaimed_on(
            mover,
            crate::grid::LayerCell {
                cell,
                layer: game.entities[mover].layer
            }
        ));
        game.entities[mover].ai.ignored_producer = None;
        game.catalog[tank].crush.crusher_level = 1;
        game.catalog[infantry].crush.crushable_level = 1;
        assert!(!game.can_crush(mover, victim));
        game.catalog[tank].crush.crusher_level = 2;
        assert!(game.can_crush(mover, victim));
        assert!(game.destination_unclaimed_on(
            mover,
            crate::grid::LayerCell {
                cell,
                layer: game.entities[mover].layer
            }
        ));
        assert!(!any_claim(&game, mover, claims::FIXED_ENEMY));
        game.catalog[infantry].crush.crushable_level = 255;
        game.catalog[infantry].crush.squish_module = Some(0);
        assert!(game.can_crush(mover, victim));
        game.catalog[tank].crush.crusher_level = 0;
        assert!(!game.can_crush(mover, victim));
        game.catalog[tank].crush.crusher_level = 2;
        game.entities[victim].owner = 0;
        assert!(!game.can_crush(mover, victim));
        assert!(!game.destination_unclaimed_on(
            mover,
            crate::grid::LayerCell {
                cell,
                layer: game.entities[mover].layer
            }
        ));
    }
}

#[cfg(test)]
mod info_context_tests;

#[cfg(test)]
mod eager_tests;

#[cfg(test)]
mod lazy_tests;

impl Occupancy {
    pub(in crate::skirmish) fn validate_persistence(
        &self,
        actors: usize,
        grid: &crate::Grid,
    ) -> Result<(), &'static str> {
        let cell = |node: &LayerCell| {
            grid.contains(node.cell) && usize::from(node.layer) < crate::terrain::PATH_LAYER_COUNT
        };
        if !self
            .claims
            .validate_persistence(actors, grid.width(), grid.height())
            || self
                .goals
                .iter()
                .chain(&self.positions)
                .any(|(node, &id)| !cell(node) || id >= actors)
            || self
                .aircraft_goals
                .iter()
                .any(|(&node, &id)| !grid.contains(node) || id >= actors)
            || self.goal_cells.len() > actors
            || self.position_cells.len() > actors
            || self
                .goal_cells
                .iter()
                .chain(&self.position_cells)
                .flatten()
                .any(|node| !cell(node))
            || self
                .infos
                .iter()
                .any(|(node, info)| !cell(node) || !cell(&info.coordinate))
        {
            return Err("Invalid saved path occupancy or claimant");
        }
        Ok(())
    }
}
