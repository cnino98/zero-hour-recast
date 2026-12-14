//! Source production and AI state audio callbacks in client event order.
use crate::skirmish::Skirmish;

#[derive(serde::Serialize, serde::Deserialize)]
pub enum Kind {
    ProducedLegacy,
    ProducedFirst,
    MoveStart { really_damaged: bool },
    MoveStop,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Event {
    pub object: usize,
    pub owner: usize,
    pub type_index: usize,
    pub position: [f32; 3],
    pub clear_cells: u16,
    pub kind: Kind,
}

impl Skirmish {
    pub(in crate::skirmish) fn sound_callback(&mut self, object: usize, kind: Kind) {
        let actor = &self.entities[object];
        let position = self.object_position(object);
        let clear_cells = (0..self.players.len()).fold(0, |mask, owner| {
            if matches!(
                self.visibility_cell(owner, [position[0], position[1]]),
                crate::skirmish::visibility::Status::Clear
            ) {
                mask | (1 << owner)
            } else {
                mask
            }
        });
        let event = Event {
            object,
            owner: actor.owner,
            type_index: actor.type_index,
            position,
            clear_cells,
            kind,
        };
        let index = self.presentation.sound_callbacks.len();
        self.presentation.sound_callbacks.push(event);
        self.presentation
            .weapon_fx
            .push(crate::skirmish::WeaponFxEvent::SoundCallback(index));
    }
    pub(in crate::skirmish) fn start_move_audio(&mut self, object: usize) {
        self.stop_move_audio(object);
        self.entities[object].ai.command.move_to.sound_active = true;
        let really_damaged = self.body_damage_state(object) > 1;
        self.sound_callback(object, Kind::MoveStart { really_damaged });
    }
    pub(in crate::skirmish) fn stop_move_audio(&mut self, object: usize) {
        if std::mem::take(&mut self.entities[object].ai.command.move_to.sound_active) {
            self.sound_callback(object, Kind::MoveStop);
        }
    }
}
