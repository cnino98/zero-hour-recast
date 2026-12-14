//! Result/civilian script continuation, without serializing platform audio sinks.
use crate::{
    playtest::Match,
    source_audio::{SourceAudio, music_scripts},
};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub struct Saved {
    program: Option<music_scripts::saved::Saved>,
    frame: Option<u64>,
}

impl SourceAudio {
    pub(crate) const fn reset_saved_scripts(&mut self) {
        // Old views did not contain this state. Preserve their documented fresh
        // program semantics even when restored into a world of the same generation.
        self.music.generation = None;
        self.music.frame = None;
    }

    pub(crate) fn capture_scripts(&self, battle: &Match) -> Saved {
        let current = self.music.generation == Some(battle.generation);
        Saved {
            program: self
                .music
                .scripts
                .as_ref()
                .map(|program| program.capture(current)),
            frame: current.then_some(self.music.frame).flatten(),
        }
    }

    pub(crate) fn validate_scripts(&self, saved: &Saved, frame: u64) -> Result<(), String> {
        if saved.frame.is_some_and(|saved| saved > frame) {
            return Err("Invalid saved result script frame".into());
        }
        match (&self.music.scripts, &saved.program) {
            (Some(program), Some(saved)) => program.validate_saved(saved),
            (None, None) => Ok(()),
            _ => Err("Saved result script program differs from mounted rules".into()),
        }
    }

    pub(crate) fn restore_scripts(&mut self, saved: Saved, generation: u32) {
        if let (Some(program), Some(state)) = (&mut self.music.scripts, saved.program) {
            program.restore(state);
        }
        self.music.frame = saved.frame;
        self.music.generation = Some(generation);
        self.music.pending.clear();
        self.music.reset_requested = true;
        self.music.score_started = false;
    }
}

#[cfg(test)]
mod tests {
    use super::Saved;
    use crate::source_audio::speech_tests;

    #[test]
    fn restore_rebinds_script_generation_before_first_logic_tick_and_legacy_resets() {
        let mut audio = speech_tests::audio();
        let saved = Saved {
            program: Some(audio.music.scripts.as_ref().unwrap().capture(true)),
            frame: Some(90),
        };
        audio.validate_scripts(&saved, 90).unwrap();
        assert!(audio.validate_scripts(&saved, 89).is_err());
        audio.restore_scripts(saved, 4);
        assert!(!audio.music.begin_scripts_frame(4, 90, true));
        assert!(!audio.music.begin_scripts_frame(4, 91, false));
        assert!(audio.music.begin_scripts_frame(4, 91, true));
        assert!(!audio.music.begin_scripts_frame(4, 91, true));
        audio.reset_saved_scripts();
        assert!(audio.music.begin_scripts_frame(4, 91, true));
        assert!(!audio.music.begin_scripts_frame(4, 91, true));
    }
}
