//! Active display-mode inventory and the original resolution confirmation dialog.
use super::{Action, Editor, Layer, Request, UiData, at, text};
use crate::playtest_ui::{menu::dialog, window_geometry::WindowRect};
use bevy::{prelude::*, window::Monitor};
#[derive(Component)]
pub(super) enum Part {
    Combo,
    Arrow,
    Confirmation,
    ConfirmationMessage,
}
pub(super) struct Selection {
    pub modes: Vec<[u32; 2]>,
    pub enabled: bool,
    pub previous: Option<([u32; 2], bevy::window::WindowMode)>,
}
impl Selection {
    pub const fn new() -> Self {
        Self {
            modes: Vec::new(),
            enabled: false,
            previous: None,
        }
    }
    pub fn load(&mut self, monitor: Option<&Monitor>, current: [u32; 2], enabled: bool) {
        self.modes.clear();
        if let Some(monitor) = monitor {
            for mode in &monitor.video_modes {
                let size = mode.physical_size.to_array();
                if size[0] >= 800 && mode.bit_depth >= 24 && !self.modes.contains(&size) {
                    self.modes.push(size);
                }
            }
        }
        // OptionsMenuInit adds the active custom size when absent from the monitor list.
        if !self.modes.contains(&current) {
            self.modes.push(current);
        }
        self.enabled = enabled;
        self.previous = None;
    }
}
pub(super) fn setup(commands: &mut Commands, data: &UiData) {
    confirmation(commands, data);
}
pub(super) fn confirmation_request(data: &UiData, point: Vec2) -> Option<Request> {
    for (name, request) in [
        ("ButtonOk", Request::KeepResolution),
        ("ButtonCancel", Request::RevertResolution),
    ] {
        if data.options.confirmation[&format!("MessageBox.wnd:{name}")].contains(point) {
            return Some(request);
        }
    }
    None
}

fn confirmation(commands: &mut Commands, data: &UiData) {
    let area = |name| data.options.confirmation[&format!("MessageBox.wnd:{name}")];
    for entity in dialog::frame(commands, data, "MessageBox.wnd", 79) {
        commands
            .entity(entity)
            .insert((Part::Confirmation, Visibility::Hidden));
    }
    for (kind, name, label, size) in [
        (
            Part::Confirmation,
            "StaticTextTitle",
            data.label("GUI:Resolution"),
            20.0,
        ),
        (Part::ConfirmationMessage, "StaticTextMessage", "", 10.0),
    ] {
        commands.spawn((
            kind,
            Visibility::Hidden,
            WindowRect(area(name)),
            at(area(name)),
            text(label, size),
            data.window_fonts.window(&format!("MessageBox.wnd:{name}")),
            ZIndex(81),
        ));
    }
    for (action, name, label) in [
        (Action::OptionsAccept, "ButtonOk", "GUI:Ok"),
        (Action::OptionsBack, "ButtonCancel", "GUI:Cancel"),
    ] {
        let entity = super::super::menu::button_at_size(
            commands,
            data,
            action,
            Layer::Options,
            area(name),
            data.label(label),
            data.window_fonts.window(&format!("MessageBox.wnd:{name}")),
        );
        commands.entity(entity).remove::<Layer>().insert((
            Part::Confirmation,
            Visibility::Hidden,
            ZIndex(82),
        ));
    }
}

pub(super) fn present(
    editor: &Editor,
    options_open: bool,
    data: &UiData,
    images: &mut Query<(&Part, &mut ImageNode)>,
    texts: &mut Query<(&Part, &mut Text, &mut TextColor)>,
    visibility: &mut Query<(&Part, &mut Visibility)>,
) {
    for (part, mut visible) in visibility {
        let confirmation = matches!(part, Part::Confirmation | Part::ConfirmationMessage);
        *visible = if options_open && confirmation == editor.display.previous.is_some() {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    for (part, mut image) in images {
        if matches!(part, Part::Arrow) {
            crate::playtest_ui::set_image(
                &mut image,
                data.image(if editor.display.enabled {
                    "VSliderDownButtonEnabled"
                } else {
                    "VSliderDownButtonDisabled"
                }),
            );
        }
    }
    for (part, mut label, mut color) in texts {
        let [width, height] = editor.draft.resolution;
        match part {
            Part::Combo => label.0 = format!("{width} x {height}"),
            Part::ConfirmationMessage => {
                label.0 = format!("{}: {width}x{height}\n", data.label("GUI:Resolution"));
            }
            Part::Arrow | Part::Confirmation => {}
        }
        color.0 = if editor.display.enabled {
            Color::WHITE
        } else {
            Color::srgb_u8(192, 192, 192)
        };
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use bevy::window::VideoMode;

    #[test]
    fn original_mode_filter_preserves_widescreen_and_active_custom_mode() {
        let monitor = Monitor {
            name: None,
            physical_width: 1920,
            physical_height: 1080,
            physical_position: IVec2::ZERO,
            refresh_rate_millihertz: None,
            scale_factor: 1.0,
            video_modes: vec![
                VideoMode {
                    physical_size: UVec2::new(640, 480),
                    bit_depth: 32,
                    refresh_rate_millihertz: 60000,
                },
                VideoMode {
                    physical_size: UVec2::new(1920, 1080),
                    bit_depth: 16,
                    refresh_rate_millihertz: 60000,
                },
                VideoMode {
                    physical_size: UVec2::new(1920, 1080),
                    bit_depth: 32,
                    refresh_rate_millihertz: 60000,
                },
                VideoMode {
                    physical_size: UVec2::new(1920, 1080),
                    bit_depth: 32,
                    refresh_rate_millihertz: 120_000,
                },
            ],
        };
        let mut selection = Selection::new();
        selection.load(Some(&monitor), [1217, 763], false);
        assert_eq!(selection.modes, vec![[1920, 1080], [1217, 763]]);
        assert!(!selection.enabled);
        assert!(selection.previous.is_none());
    }
}
