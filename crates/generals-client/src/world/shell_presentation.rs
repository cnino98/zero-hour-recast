//! Shell script presentation switches from `ScriptActions` and `W3DDisplay`.
use bevy::prelude::Resource;
use generals_sim::skirmish::map_scripts::Presentation;

pub enum Switch {
    BorderShroud,
    Radar,
    Occlusion,
    SpecialPowerDisplay,
    DynamicLod,
}

#[derive(Resource)]
pub struct Settings([bool; 5]);

impl Default for Settings {
    fn default() -> Self {
        Self([true; 5])
    }
}
impl Settings {
    pub(crate) const fn set(&mut self, switch: Switch, enabled: bool) {
        self.0[switch as usize] = enabled;
    }
    pub(crate) const fn enabled(&self, switch: Switch) -> bool {
        self.0[switch as usize]
    }
}

pub fn apply(
    action: &Presentation,
    settings: &mut Settings,
    audio: &mut crate::source_audio::SourceAudio,
) {
    match action {
        Presentation::CameraMove { .. } | Presentation::CameraLookToward(_) => {}
        Presentation::BorderShroud(enabled) => settings.set(Switch::BorderShroud, *enabled),
        Presentation::RadarEnabled(enabled) => settings.set(Switch::Radar, *enabled),
        Presentation::OcclusionEnabled(enabled) => settings.set(Switch::Occlusion, *enabled),
        Presentation::SpecialPowerDisplay(enabled) => {
            settings.set(Switch::SpecialPowerDisplay, *enabled);
        }
        // OPTIONS_SET_PARTICLE_CAP_MODE dispatches to doSetDynamicLODMode.
        Presentation::ParticleCap(enabled) => settings.set(Switch::DynamicLod, *enabled),
        other => audio.shell_script_audio(other),
    }
}
