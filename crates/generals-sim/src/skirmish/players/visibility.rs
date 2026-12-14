//! Original partition looker counts, discrete reveal circles and object fog memory.
use crate::skirmish::CELL_SIZE;
use crate::skirmish::MAX_PLAYER_COUNT;

use std::collections::{BTreeSet, VecDeque};

use crate::collision_geometry::{Body, coverage};
use crate::skirmish::Skirmish;

mod circle;
mod clear_region;
pub use clear_region::ClearRegion;
#[cfg(test)]
mod record_tests;
#[cfg(test)]
mod tests;

#[derive(serde::Serialize, serde::Deserialize)]
pub enum Status {
    Clear,
    Partial,
    Fogged,
    Shrouded,
}

#[derive(serde::Serialize)]
pub enum RadarPriority {
    None,
    Unit,
    LocalUnit,
    Structure,
}

#[derive(serde::Serialize)]
pub struct Sight {
    pub clearing_range: f32,
    pub reveal_to_all_range: f32,
    pub reveal_to_all: bool,
    pub immobile: bool,
    pub mine: bool,
    pub radar_priority: RadarPriority,
}

impl Sight {
    #[must_use]
    pub const fn new(clearing_range: f32) -> Self {
        Self {
            clearing_range,
            reveal_to_all_range: 0.0,
            reveal_to_all: false,
            immobile: false,
            mine: false,
            radar_priority: RadarPriority::None,
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct VisibilityRules {
    pub enable_player_observer: bool,
    pub cell_size: f32,
    pub unlook_persist_frames: u64,
    pub use_shroud: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub enum AttackKind {
    Unit,
    Harvester,
    Structure,
    Other,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct AttackWarning {
    pub frame: u64,
    pub serial: u64,
    pub owner: usize,
    pub position: [f32; 3],
    pub kind: AttackKind,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Look {
    center: [i32; 2],
    radius: i32,
    owners: Vec<usize>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Pending {
    look: Look,
    deadline: u64,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Record {
    center: [i32; 2],
    range: f32,
    reveal_range: f32,
    owner: usize,
    spy_mask: u16,
    look: Option<Look>,
    reveal: Option<Look>,
    seen: Vec<bool>,
    statuses: Vec<Status>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(in crate::skirmish) struct Visibility {
    rules: VisibilityRules,
    dimensions: [u16; 2],
    cells: Vec<Vec<i32>>,
    permanent: Vec<bool>,
    cell_changes: Vec<Vec<u64>>,
    change_sequence: u64,
    records: Vec<Option<Record>>,
    record_ids: BTreeSet<usize>,
    pending: VecDeque<Pending>,
}

impl Visibility {
    pub(in crate::skirmish) fn for_map(
        layout: &crate::skirmish::MapLayout,
        extent: [f32; 2],
        players: usize,
    ) -> Self {
        Self::new(
            VisibilityRules {
                enable_player_observer: false,
                cell_size: layout.partition_cell_size,
                unlook_persist_frames: 30,
                use_shroud: true,
            },
            extent,
            players,
        )
    }

    pub(in crate::skirmish) fn new(
        rules: VisibilityRules,
        world_size: [f32; 2],
        players: usize,
    ) -> Self {
        let inverse = 1.0 / rules.cell_size;
        let dimensions = world_size.map(|size| dimension((size * inverse).ceil()));
        let initial = i32::from(rules.use_shroud);
        Self {
            rules,
            dimensions,
            cells: vec![
                vec![initial; usize::from(dimensions[0]) * usize::from(dimensions[1])];
                players
            ],
            permanent: vec![false; players],
            cell_changes: vec![
                vec![0; usize::from(dimensions[0]) * usize::from(dimensions[1])];
                players
            ],
            change_sequence: 0,
            records: Vec::new(),
            record_ids: BTreeSet::new(),
            pending: VecDeque::new(),
        }
    }

    pub(in crate::skirmish) fn reset(&mut self, players: usize) {
        self.records.clear();
        self.record_ids.clear();
        self.pending.clear();
        self.permanent = vec![false; players];
        self.cell_changes =
            vec![
                vec![0; usize::from(self.dimensions[0]) * usize::from(self.dimensions[1])];
                players
            ];
        self.change_sequence = 0;
        self.cells.resize_with(players, || {
            vec![1; usize::from(self.dimensions[0]) * usize::from(self.dimensions[1])]
        });
        for cells in &mut self.cells {
            cells.fill(i32::from(self.rules.use_shroud));
        }
    }

    fn center(&self, point: [f32; 2]) -> [i32; 2] {
        cell_center(self.rules.cell_size, point)
    }

    fn look(&mut self, center: [i32; 2], range: f32, owners: Vec<usize>) -> Option<Look> {
        if range <= 0.0 || owners.is_empty() {
            return None;
        }
        let radius = integer((range * (1.0 / self.rules.cell_size)).ceil()).max(1);
        let look = Look {
            center,
            radius,
            owners,
        };
        self.change(&look, true);
        Some(look)
    }

    fn change(&mut self, look: &Look, add: bool) {
        let indices = circle::cells(look.center, look.radius, self.dimensions);
        for &owner in &look.owners {
            for &index in &indices {
                let count = &mut self.cells[owner][index];
                let old_status = cell_status_code(*count);
                if add {
                    *count = (*count - 1).min(-1);
                } else if *count == -1 {
                    *count = 0;
                } else {
                    assert!(*count < 0, "unbalanced native shroud looker");
                    *count += 1;
                }
                if cell_status_code(*count) != old_status {
                    self.change_sequence += 1;
                    self.cell_changes[owner][index] = self.change_sequence;
                }
            }
        }
    }

    fn unlook(&mut self, look: Option<Look>, tick: u64) {
        if let Some(look) = look {
            self.pending.push_back(Pending {
                look,
                deadline: tick + self.rules.unlook_persist_frames,
            });
        }
    }

    fn expire(&mut self, tick: u64) {
        while self
            .pending
            .front()
            .is_some_and(|item| item.deadline < tick)
        {
            let pending = self.pending.pop_front().expect("pending looker");
            self.change(&pending.look, false);
        }
    }

    fn cell(&self, owner: usize, point: [f32; 2]) -> Status {
        let scaled = point.map(|axis| axis * (1.0 / self.rules.cell_size));
        // PartitionManager returns SHROUDED for a missing cell. Check the
        // domain before converting coordinates to the source integer format.
        if owner >= self.cells.len()
            || scaled
                .iter()
                .zip(self.dimensions)
                .any(|(axis, limit)| !axis.is_finite() || *axis < 0.0 || *axis >= f32::from(limit))
        {
            return Status::Shrouded;
        }
        let [x, y] = scaled.map(|axis| integer(axis.floor()));
        let Ok(x) = u16::try_from(x) else {
            return Status::Shrouded;
        };
        let Ok(y) = u16::try_from(y) else {
            return Status::Shrouded;
        };
        if x >= self.dimensions[0] || y >= self.dimensions[1] {
            return Status::Shrouded;
        }
        let index = usize::from(y) * usize::from(self.dimensions[0]) + usize::from(x);
        match self.cells[owner][index] {
            1 => Status::Shrouded,
            0 => Status::Fogged,
            _ => Status::Clear,
        }
    }
}

impl Skirmish {
    pub(in crate::skirmish) fn radar_attack_warning(
        &mut self,
        target: usize,
        source_player_mask: u16,
        damage_type: crate::skirmish::DamageType,
    ) {
        let actor = &self.entities[target];
        let unit = &self.catalog[actor.type_index];
        if matches!(
            damage_type,
            crate::skirmish::DamageType::Penalty | crate::skirmish::DamageType::Healing
        ) || source_player_mask & (1_u16 << actor.owner) != 0
            || matches!(unit.sight.radar_priority, RadarPriority::None)
            || unit.kind_of.iter().any(|kind| kind == "NO_ATTACK_WARNING")
        {
            return;
        }
        let has = |kind| unit.kind_of.iter().any(|flag| flag == kind);
        let kind = if has("INFANTRY") || has("VEHICLE") {
            if has("HARVESTER") {
                AttackKind::Harvester
            } else {
                AttackKind::Unit
            }
        } else if has("STRUCTURE") && has("MP_COUNT_FOR_VICTORY") {
            AttackKind::Structure
        } else {
            AttackKind::Other
        };
        self.presentation.radar_attack_events.push(AttackWarning {
            frame: self.tick,
            serial: self.radar_event_serial,
            owner: actor.owner,
            position: self.object_position(target),
            kind,
        });
        self.radar_event_serial += 1;
    }

    pub(in crate::skirmish) fn particle_uplink_reveal(
        &mut self,
        owner: usize,
        point: [f32; 2],
        radius: f32,
    ) {
        let center = self.visibility.center(point);
        // ParticleUplinkCannonUpdate passes only the owner's mask and calls
        // undoShroudReveal immediately, leaving explored fog rather than a looker.
        if let Some(look) = self.visibility.look(center, radius, vec![owner]) {
            self.visibility.change(&look, false);
        }
    }

    pub(in crate::skirmish) fn reveal_defeated_player(&mut self, owner: usize) {
        // VictoryConditions::update calls the permanent reveal only after frame 1.
        if self.tick > 1 {
            self.reveal_script_player(owner);
        }
    }

    pub(in crate::skirmish) fn reveal_script_player(&mut self, owner: usize) {
        if !self.visibility.permanent[owner] {
            self.visibility.permanent[owner] = true;
            for (index, cell) in self.visibility.cells[owner].iter_mut().enumerate() {
                let old_status = cell_status_code(*cell);
                *cell = (*cell - 1).min(-1);
                if cell_status_code(*cell) != old_status {
                    self.visibility.change_sequence += 1;
                    self.visibility.cell_changes[owner][index] = self.visibility.change_sequence;
                }
            }
        }
    }

    /// Read-only, permanently revealed `ReplayObserver` view. This index is not a
    /// player or a map slot and must never be used as an object or command owner.
    #[must_use]
    pub const fn observer_viewer(&self) -> usize {
        self.players.len()
    }

    /// Presentation events store only combat-player visibility bits. The permanent
    /// observer sees these effects without changing any player's event snapshot.
    #[must_use]
    pub const fn presentation_visible(&self, mask: u16, viewer: usize) -> bool {
        viewer == self.observer_viewer() || mask & (1_u16 << viewer) != 0
    }

    #[must_use]
    pub const fn player_observer_enabled(&self) -> bool {
        self.visibility.rules.enable_player_observer
    }

    /// Latest effective cell transition, for the source radar's inclusive overwrites.
    #[must_use]
    pub const fn visibility_revision(&self) -> u64 {
        self.visibility.change_sequence
    }

    /// Row-major cells and the ordinal of their last effective shroud change.
    /// Replaying only each cell's final write preserves opaque shared-edge pixels.
    ///
    /// # Panics
    /// Panics if `owner` does not name a configured player.
    pub fn visibility_cells(
        &self,
        owner: usize,
    ) -> impl Iterator<Item = ([u16; 2], Status, u64)> + '_ {
        let width = usize::from(self.visibility.dimensions[0]);
        let observer = owner == self.observer_viewer();
        let grid_owner = if observer { 0 } else { owner };
        self.visibility.cells[grid_owner]
            .iter()
            .zip(&self.visibility.cell_changes[grid_owner])
            .enumerate()
            .map(move |(index, (&count, &revision))| {
                let status = match if observer { 0 } else { cell_status_code(count) } {
                    0 => Status::Clear,
                    1 => Status::Fogged,
                    _ => Status::Shrouded,
                };
                (
                    [
                        u16::try_from(index % width).expect("partition column"),
                        u16::try_from(index / width).expect("partition row"),
                    ],
                    status,
                    if observer { 0 } else { revision },
                )
            })
    }

    /// Installs source partition size and delayed-unlook timing.
    ///
    /// # Errors
    /// Rejects a nonfinite or nonpositive partition cell size.
    pub fn configure_visibility(&mut self, rules: VisibilityRules) -> Result<(), &'static str> {
        if !rules.cell_size.is_finite() || rules.cell_size < 1.0 {
            return Err("invalid visibility partition size");
        }
        self.visibility = Visibility::new(
            rules,
            [
                f32::from(self.grid.width()) * CELL_SIZE,
                f32::from(self.grid.height()) * CELL_SIZE,
            ],
            self.players.len(),
        );
        for id in 0..self.entities.len() {
            self.observe_visibility(id);
        }
        self.update_visibility();
        Ok(())
    }

    pub(in crate::skirmish) fn observe_visibility(&mut self, id: usize) {
        self.visibility
            .records
            .resize_with(self.entities.len(), || None);
        if !self.entities[id].exists() {
            self.retire_visibility(id);
            return;
        }
        let actor = &self.entities[id];
        let unit = &self.catalog[actor.type_index];
        let center = self.visibility.center(actor.position);
        // Object::look permits garrison occupants to reveal from their current
        // fire point; other enclosed transports suppress both kinds of looking.
        let can_look = actor.exists()
            && !self.update_objects[actor.update_owner].destroy_requested
            && !actor.is_effectively_dead()
            && actor
                .contained_by()
                .is_none_or(|host| self.is_garrison(host));
        let range = if !can_look {
            0.0
        } else if actor.under_construction() {
            crate::skirmish::movement::bounding_radius(
                &unit.footprint(actor.position, actor.facing),
            )
        } else {
            actor.shroud_range(unit)
        };
        let concealed = actor.stealthed() && !actor.detected() && !actor.has_native_disguise();
        let reveal_range = if can_look && !actor.under_construction() && !concealed {
            unit.sight.reveal_to_all_range
        } else {
            0.0
        };
        let spy_mask = actor.vision_spy_mask();
        let prior = self.visibility.records[id].take();
        if prior.is_none() {
            self.visibility.record_ids.insert(id);
        }
        if let Some(record) = prior.as_ref()
            && record.center == center
            && record.range.to_bits() == range.to_bits()
            && record.reveal_range.to_bits() == reveal_range.to_bits()
            && record.owner == actor.owner
            && record.spy_mask == spy_mask
        {
            self.visibility.records[id] = prior;
            return;
        }
        let owners: Vec<_> = (0..self.players.len())
            .filter(|&owner| {
                unit.sight.reveal_to_all
                    || self.allied(actor.owner, owner)
                    || spy_mask & (1 << owner) != 0
            })
            .collect();
        let other_owners: Vec<_> = (0..self.players.len())
            .filter(|&owner| !self.allied(actor.owner, owner))
            .collect();
        let mut record = prior.unwrap_or_else(|| Record {
            center,
            range,
            reveal_range,
            owner: actor.owner,
            spy_mask,
            look: None,
            reveal: None,
            seen: vec![false; self.players.len()],
            statuses: (0..self.players.len()).map(|_| Status::Shrouded).collect(),
        });
        self.visibility.unlook(record.look.take(), self.tick);
        self.visibility.unlook(record.reveal.take(), self.tick);
        record.center = center;
        record.range = range;
        record.reveal_range = reveal_range;
        record.owner = actor.owner;
        record.spy_mask = spy_mask;
        record.look = self.visibility.look(center, range, owners);
        record.reveal = self.visibility.look(center, reveal_range, other_owners);
        self.visibility.records[id] = Some(record);
    }

    fn retire_visibility(&mut self, id: usize) {
        let Some(mut record) = self.visibility.records[id].take() else {
            return;
        };
        self.visibility.unlook(record.look.take(), self.tick);
        self.visibility.unlook(record.reveal.take(), self.tick);
        // PartitionManager::unRegisterObject retains only an orphaned fog memory.
        // Once orphaned, seen tracks the owners whose snapshots still need reveal.
        let immobile = self.catalog[self.entities[id].type_index].sight.immobile;
        for (seen, status) in record.seen.iter_mut().zip(&record.statuses) {
            *seen = *seen && immobile && matches!(status, Status::Fogged);
        }
        if record.seen.iter().any(|&seen| seen) {
            self.visibility.records[id] = Some(record);
        } else {
            self.visibility.record_ids.remove(&id);
        }
    }

    pub(in crate::skirmish) fn update_visibility(&mut self) {
        self.visibility.expire(self.tick);
        // PartitionData::getShroudedStatus uses the viewing Player's relationship
        // to the object's team, including separate authored civilian Players.
        let mut neutral_relationships = [[false; MAX_PLAYER_COUNT]; MAX_PLAYER_COUNT];
        for (viewer, relations) in neutral_relationships
            .iter_mut()
            .enumerate()
            .take(self.players.len())
        {
            for (owner, neutral) in relations.iter_mut().enumerate().take(self.players.len()) {
                *neutral = !self.allied(viewer, owner) && !self.enemies(viewer, owner);
            }
        }
        let player_count = self.players.len();
        let entities = &self.entities;
        let catalog = &self.catalog;
        let visibility = &mut self.visibility;
        // PartitionData remains registered for live bodies and orphaned fog
        // memories. Visit exactly those records, in the original source ID order.
        visibility.record_ids.retain(|&id| {
            let actor = &entities[id];
            let Some(record) = visibility.records.get_mut(id).and_then(Option::as_mut) else {
                return false;
            };
            let orphan = !actor.exists();
            let unit = &catalog[actor.type_index];
            let body = Body {
                geometry: &unit.geometry,
                position: [actor.position[0], actor.position[1], 0.0],
                angle: actor.facing,
            };
            let cells = coverage(
                &body,
                unit.geometry.is_small,
                visibility.rules.cell_size,
                visibility.dimensions,
            );
            for (owner, relations) in neutral_relationships.iter().enumerate().take(player_count) {
                if orphan && !record.seen[owner] {
                    record.statuses[owner] = Status::Shrouded;
                    continue;
                }
                // Native getShroudedStatus counts both classes in one COI pass.
                let (shrouded, fogged) = cells.iter().fold((0, 0), |(shrouded, fogged), [x, y]| {
                    match visibility.cells[owner]
                        [usize::from(*y) * usize::from(visibility.dimensions[0]) + usize::from(*x)]
                    {
                        1 => (shrouded + 1, fogged),
                        0 => (shrouded, fogged + 1),
                        _ => (shrouded, fogged),
                    }
                });
                record.statuses[owner] = if cells.is_empty() || shrouded == cells.len() {
                    record.seen[owner] = false;
                    Status::Shrouded
                } else if shrouded + fogged == cells.len() {
                    if orphan
                        || (unit.sight.immobile
                            && (relations[actor.owner] || record.seen[owner])
                            && !unit.sight.mine)
                    {
                        Status::Fogged
                    } else {
                        Status::Shrouded
                    }
                } else {
                    record.seen[owner] = !orphan;
                    if shrouded + fogged == 0 {
                        Status::Clear
                    } else {
                        Status::Partial
                    }
                };
            }
            if orphan && !record.seen.iter().any(|&seen| seen) {
                visibility.records[id] = None;
                return false;
            }
            true
        });
    }

    #[must_use]
    pub fn visibility_status(&self, owner: usize, id: usize) -> &Status {
        if owner == self.observer_viewer() && self.entities.get(id).is_some() {
            return &Status::Clear;
        }
        self.visibility
            .records
            .get(id)
            .and_then(Option::as_ref)
            .and_then(|record| record.statuses.get(owner))
            .unwrap_or(&Status::Shrouded)
    }

    /// Native human automatic acquisition requires every covered cell clear.
    #[must_use]
    pub fn visible_to(&self, owner: usize, id: usize) -> bool {
        matches!(self.visibility_status(owner, id), Status::Clear)
    }

    /// Moving projectile footprints follow flight physics, including launch jitter.
    #[must_use]
    pub fn projectile_visibility(&self, owner: usize, id: usize) -> Option<Status> {
        let actor = self.entities.get(id)?;
        let (position, axes) = actor.projectile_transform()?;
        let body = Body {
            geometry: &self.catalog[actor.type_index].geometry,
            position,
            angle: axes[0][1].atan2(axes[0][0]),
        };
        Some(self.visibility_footprint(owner, &body))
    }

    /// Partition coverage status before the immobile-object ghost policy.
    #[must_use]
    pub fn visibility_footprint(&self, owner: usize, body: &Body<'_>) -> Status {
        if owner == self.observer_viewer() {
            return Status::Clear;
        }
        let cells = coverage(
            body,
            body.geometry.is_small,
            self.visibility.rules.cell_size,
            self.visibility.dimensions,
        );
        let values = cells.iter().map(|[x, y]| {
            self.visibility.cells[owner]
                [usize::from(*y) * usize::from(self.visibility.dimensions[0]) + usize::from(*x)]
        });
        let shrouded = values.clone().filter(|&value| value == 1).count();
        let fogged = values.filter(|&value| value == 0).count();
        if cells.is_empty() || shrouded == cells.len() {
            Status::Shrouded
        } else if shrouded + fogged == cells.len() {
            Status::Fogged
        } else if shrouded + fogged == 0 {
            Status::Clear
        } else {
            Status::Partial
        }
    }

    #[must_use]
    pub fn map_object(&self, index: usize) -> Option<&crate::skirmish::MapWorldObject> {
        self.layout.world_objects.get(index)
    }

    /// Native map Objects share the partition grid without synthetic Entity instances.
    #[must_use]
    pub fn map_object_visibility(&self, owner: usize, index: usize) -> Option<(Status, bool)> {
        let object = self.map_object(index)?;
        if !object.kind_of.iter().any(|kind| kind == "IMMOBILE") {
            return None;
        }
        let body = Body {
            geometry: &object.geometry,
            position: object.position,
            angle: object.angle,
        };
        let status = self.visibility_footprint(owner, &body);
        let neutral = self.placed_player_relationship(owner, &object.original_team) == 1;
        Some((status, neutral))
    }

    #[must_use]
    pub fn visibility_cell(&self, owner: usize, point: [f32; 2]) -> Status {
        if owner == self.observer_viewer() {
            Status::Clear
        } else {
            self.visibility.cell(owner, point)
        }
    }

    #[must_use]
    pub const fn visibility_dimensions(&self) -> [u16; 2] {
        self.visibility.dimensions
    }

    #[must_use]
    pub const fn visibility_cell_size(&self) -> f32 {
        self.visibility.rules.cell_size
    }

    /// `RadarUpgrade` contributes immediately when its creation upgrade executes.
    #[must_use]
    pub fn has_radar(&self, owner: usize) -> bool {
        // The local elimination callback forces radar on independently of providers.
        if owner == self.observer_viewer() || owner == 0 && self.defeated[owner] {
            return true;
        }
        self.players
            .get(owner)
            .is_some_and(|player| player.radar.available())
    }
}

fn cell_center(cell_size: f32, point: [f32; 2]) -> [i32; 2] {
    let inverse = 1.0 / cell_size;
    point.map(|value| integer((value * inverse).floor()))
}

fn integer(value: f32) -> i32 {
    // Source map cell coordinates fit signed 16 bits. Binary conversion avoids
    // changing floor/ceil behavior through a saturating, lossy float cast.
    assert!(value.is_finite() && (f32::from(i16::MIN)..=f32::from(i16::MAX)).contains(&value));
    let (mut low, mut high) = (i32::from(i16::MIN), i32::from(i16::MAX));
    while low < high {
        let middle = low + (high - low) / 2;
        let real = f32::from(i16::try_from(middle).expect("bounded cell conversion"));
        if real < value {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    low
}

fn dimension(value: f32) -> u16 {
    u16::try_from(integer(value)).expect("bounded map partition")
}

impl Skirmish {
    pub(in crate::skirmish) fn set_shroud_clearing_range(&mut self, id: usize, range: f32) {
        let actor = &self.entities[id];
        if actor
            .shroud_range(&self.catalog[actor.type_index])
            .partial_cmp(&range)
            != Some(std::cmp::Ordering::Equal)
        {
            self.entities[id].shroud_range_override = Some(range);
            if self
                .object_position(id)
                .iter()
                .any(|coordinate| *coordinate != 0.0)
            {
                self.observe_visibility(id);
            }
        }
    }
}

const fn cell_status_code(count: i32) -> u8 {
    match count {
        1 => 2,
        0 => 1,
        _ => 0,
    }
}

impl Visibility {
    pub(in crate::skirmish) fn validate_persistence(
        &self,
        players: usize,
        actors: usize,
    ) -> Result<(), &'static str> {
        let cells = usize::from(self.dimensions[0]) * usize::from(self.dimensions[1]);
        if cells == 0
            || !self.rules.cell_size.is_finite()
            || self.rules.cell_size <= 0.0
            || self.cells.len() != players
            || self.permanent.len() != players
            || self.cell_changes.len() != players
            || self.cells.iter().any(|row| row.len() != cells)
            || self.cell_changes.iter().any(|row| row.len() != cells)
            || self.records.len() > actors
            || self
                .record_ids
                .iter()
                .any(|&id| self.records.get(id).is_none_or(Option::is_none))
        {
            return Err("Invalid saved fog storage or object references");
        }
        for record in self.records.iter().flatten() {
            if record.owner >= players
                || record.seen.len() != players
                || record.statuses.len() != players
                || record
                    .look
                    .iter()
                    .chain(&record.reveal)
                    .any(|look| look.owners.iter().any(|&owner| owner >= players))
            {
                return Err("Invalid saved fog owner or looker");
            }
        }
        if self
            .pending
            .iter()
            .any(|pending| pending.look.owners.iter().any(|&owner| owner >= players))
        {
            return Err("Invalid saved deferred shroud looker");
        }
        Ok(())
    }
}
