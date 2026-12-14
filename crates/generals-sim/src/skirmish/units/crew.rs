//! Independent native `DISABLED_UNMANNED` and `OBJECT_STATUS_HIJACKED` states.
use crate::skirmish::Entity;

mod pilot;

#[cfg(test)]
mod tests;

/// Original `MiscAudio` pilot-splatter callback, emitted at the victim before defection.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct PilotEvent {
    pub frame: u64,
    pub object: usize,
    pub position: [f32; 3],
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(in crate::skirmish) struct State {
    pub(in crate::skirmish) unmanned: bool,
    pub(in crate::skirmish) hijacked: bool,
    pub(in crate::skirmish) hijackers: Vec<crate::skirmish::hijacker::State>,
    pub(in crate::skirmish) sight: Option<[f32; 2]>,
    pub(in crate::skirmish) parachuting: bool,
}

impl State {
    pub(in crate::skirmish) const fn new() -> Self {
        Self {
            unmanned: false,
            hijacked: false,
            hijackers: Vec::new(),
            sight: None,
            parachuting: false,
        }
    }
}

impl Entity {
    #[must_use]
    pub const fn unmanned(&self) -> bool {
        self.crew.unmanned
    }

    #[must_use]
    pub const fn hijacked(&self) -> bool {
        self.crew.hijacked
    }
}
