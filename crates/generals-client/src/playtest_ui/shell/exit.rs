//! `MainMenuSystem`: windowed Exit is immediate; fullscreen uses `QuitMessageBox`.
use super::{Action, Menu};
use crate::playtest_ui::menu::Confirmation;
use bevy::{
    ecs::system::SystemParam,
    prelude::*,
    window::{PrimaryWindow, WindowMode},
};

#[derive(SystemParam)]
pub(super) struct Exit<'w, 's> {
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    messages: MessageWriter<'w, AppExit>,
    sent: Local<'s, bool>,
}

impl Exit<'_, '_> {
    pub(super) fn sent(&self) -> bool {
        *self.sent
    }

    pub(super) fn activate(&mut self, action: &Action, menu: &mut Menu) -> bool {
        match action {
            Action::ExitGame => {
                let Ok(window) = self.windows.single() else {
                    return true;
                };
                if window.mode != WindowMode::Windowed {
                    menu.confirmation = Some(Confirmation::QuitGame);
                    return true;
                }
            }
            Action::ConfirmExitGame if menu.confirmation == Some(Confirmation::QuitGame) => {}
            _ => return false,
        }
        // quitCallback's buttonPushed latch prevents further shell commands.
        if !*self.sent {
            *self.sent = true;
            self.messages.write(AppExit::Success);
        }
        true
    }
}
