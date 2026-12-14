//! `GameAudio::setVolume` keeps user preferences and script gains independent.
use super::SourceAudio;

#[derive(Clone, Copy)]
pub(super) enum Channel {
    Music,
    Sound,
    Speech,
}

// Native AudioManager channel order: music, 2D sound, 3D sound, speech.
pub(super) struct Volumes {
    system: [f32; 4],
    script: [f32; 4],
}

impl Volumes {
    pub(super) const fn new(music: f32, sound: f32, world: f32, speech: f32) -> Self {
        Self {
            system: [music, sound, world, speech],
            script: [1.0; 4],
        }
    }
}

impl SourceAudio {
    pub const fn apply_volumes(&mut self, music: f32, sound: f32, world: f32, voice: f32) {
        self.volumes.system = [music, sound, world, voice];
        self.refresh_volumes();
    }

    pub(super) const fn script_volume(&mut self, channel: Channel, gain: f32) {
        match channel {
            Channel::Music => self.volumes.script[0] = gain,
            Channel::Sound => {
                self.volumes.script[1] = gain;
                self.volumes.script[2] = gain;
            }
            Channel::Speech => self.volumes.script[3] = gain,
        }
        self.refresh_volumes();
    }

    pub(super) const fn reset_volumes(&mut self) {
        // GameAudio::reset restores preferences; it never changes their values.
        self.volumes.script = [1.0; 4];
        self.refresh_volumes();
    }

    pub(super) const fn refresh_volumes(&mut self) {
        let [music, sound, world, speech] = self.volumes.system;
        let script = &self.volumes.script;
        self.music.set_volume(script[0] * music);
        self.settings.sound_volume = script[1] * sound;
        self.settings.world_volume = script[2] * world;
        self.settings.speech_volume = script[3] * speech;
    }
}

#[cfg(test)]
mod tests {
    use crate::source_audio::{Sequence, SourceAudio, data, playback, speech_tests};
    use bevy::prelude::*;
    use generals_sim::skirmish::map_scripts::Presentation;

    fn shell_mix(audio: &mut SourceAudio, percent: f32) {
        for action in [
            Presentation::MusicVolume(percent),
            Presentation::SoundVolume(percent),
            Presentation::SpeechVolume(percent),
        ] {
            audio.shell_script_audio(&action);
        }
    }

    #[test]
    fn scripted_mix_preserves_user_mute_and_ui_changes_reach_queued_players() {
        let mut audio = speech_tests::audio();
        let mut world_event = audio.events["click"].clone();
        world_event.name = "world".into();
        world_event.world = true;
        world_event.priority = 4; // Native critical event survives effective-volume retirement.
        world_event.restrictions = data::ST_GLOBAL;
        audio.events.insert("world".into(), world_event);
        audio.apply_volumes(0.0, 0.0, 0.0, 0.0);
        shell_mix(&mut audio, 70.0);
        audio.ui("click");
        audio.speech("first", true);
        audio.fx("world", [0.0; 3], true);
        let mut app = App::new();
        app.insert_resource(audio)
            .init_resource::<Assets<Sequence>>()
            .add_systems(Update, playback::update);
        for (user, expected) in [
            ([0.0; 4], [0.0_f32; 3]),
            ([0.5, 0.25, 0.5, 0.75], [0.175, 0.35, 0.525]),
            ([0.0; 4], [0.0; 3]),
        ] {
            let [music, sound, world, speech] = user;
            app.world_mut()
                .resource_mut::<SourceAudio>()
                .apply_volumes(music, sound, world, speech);
            app.update();
            let world = app.world_mut();
            let mut count = 0;
            for (playing, settings) in world
                .query::<(&playback::Playing, &PlaybackSettings)>()
                .iter(world)
            {
                let expected = match playing.event.as_str() {
                    "click" => expected[0],
                    "world" => expected[1],
                    "first" => expected[2],
                    _ => panic!("unrequested sound"),
                };
                assert_eq!(settings.volume.to_linear().to_bits(), expected.to_bits());
                count += 1;
            }
            assert_eq!(count, 3);
        }
    }

    #[test]
    fn script_channels_are_independent_and_reset_retains_system_preferences() {
        let mut audio = speech_tests::audio();
        audio.apply_volumes(0.5, 0.25, 0.75, 0.5);
        shell_mix(&mut audio, 100.0);
        audio.shell_script_audio(&Presentation::SoundVolume(50.0));
        assert_eq!(audio.settings.sound_volume.to_bits(), 0.125_f32.to_bits());
        assert_eq!(audio.settings.world_volume.to_bits(), 0.375_f32.to_bits());
        assert_eq!(audio.settings.speech_volume.to_bits(), 0.5_f32.to_bits());
        audio.shell_script_audio(&Presentation::SpeechVolume(20.0));
        assert_eq!(audio.settings.speech_volume.to_bits(), 0.1_f32.to_bits());
        audio.reset_volumes();
        assert_eq!(audio.settings.sound_volume.to_bits(), 0.25_f32.to_bits());
        assert_eq!(audio.settings.world_volume.to_bits(), 0.75_f32.to_bits());
        assert_eq!(audio.settings.speech_volume.to_bits(), 0.5_f32.to_bits());
        audio.apply_volumes(0.0, 0.0, 0.0, 0.0);
        shell_mix(&mut audio, 100.0);
        assert_eq!(audio.settings.sound_volume.to_bits(), 0.0_f32.to_bits());
        assert_eq!(audio.settings.world_volume.to_bits(), 0.0_f32.to_bits());
        assert_eq!(audio.settings.speech_volume.to_bits(), 0.0_f32.to_bits());
    }
}
