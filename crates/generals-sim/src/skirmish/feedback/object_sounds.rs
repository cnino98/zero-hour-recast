//! Native object-bound audio callbacks preserve ordering with weapon and object FX.
use crate::skirmish::{Skirmish, WeaponFxEvent, visibility::Status};

#[derive(serde::Serialize, serde::Deserialize)]
pub enum Action {
    Play,
    PlayAtPosition,
    PlayAtPositionUnowned,
    PlayLoop(usize),
    PlayOrbitalLoop(usize),
    StopLoop(usize),
    Stop,
    StopAmbient,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Event {
    pub volume: Option<f32>,
    pub object: usize,
    pub position: [f32; 3],
    pub owner: usize,
    pub clear_cells: u16,
    pub name: String,
    pub action: Action,
}

impl Skirmish {
    pub(in crate::skirmish) fn object_sound(
        &mut self,
        object: usize,
        name: String,
        action: Action,
    ) {
        let position = self.object_position(object);
        self.sound_at(object, name, position, action);
    }

    pub(in crate::skirmish) fn position_sound(
        &mut self,
        object: usize,
        name: String,
        position: [f32; 3],
    ) {
        self.sound_at(object, name, position, Action::PlayAtPosition);
    }

    pub(in crate::skirmish) fn sound_at(
        &mut self,
        object: usize,
        name: String,
        position: [f32; 3],
        action: Action,
    ) {
        if !matches!(action, Action::StopAmbient)
            && (name.is_empty() || name.eq_ignore_ascii_case("NoSound"))
        {
            return;
        }
        let clear_cells = (0..self.players.len()).fold(0, |mask, owner| {
            if matches!(
                self.visibility_cell(owner, [position[0], position[1]]),
                Status::Clear
            ) {
                mask | (1 << owner)
            } else {
                mask
            }
        });
        self.presentation.weapon_fx.push(WeaponFxEvent::ObjectSound(
            self.presentation.object_sounds.len(),
        ));
        self.presentation.object_sounds.push(Event {
            volume: None,
            object,
            position,
            owner: self.entities[object].owner,
            clear_cells,
            name,
            action,
        });
    }

    pub(in crate::skirmish) fn railroad_sound(
        &mut self,
        object: usize,
        name: String,
        position: [f32; 3],
        owner: usize,
        volume: f32,
    ) {
        let index = self.presentation.object_sounds.len();
        self.sound_at(object, name, position, Action::PlayAtPosition);
        if let Some(event) = self.presentation.object_sounds.get_mut(index) {
            event.volume = Some(volume);
            event.owner = owner;
        }
    }
}
