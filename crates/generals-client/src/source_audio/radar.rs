//! Player-indexed radar edge sounds from native `MiscAudio` bindings.
use super::SourceAudio;
use crate::{
    playtest::Match,
    skirmish_data::{definition, field, scalar},
};
use generals_assets::{content, virtual_assets::VirtualAssets};
use std::{collections::BTreeSet, error::Error};

pub(super) struct State {
    pub(super) sounds: [String; 2],
    seen: BTreeSet<(u64, u64)>,
    attack_sounds: [String; 2],
    detection_sounds: [String; 2],
}

impl State {
    pub(super) const fn new(sounds: [String; 2]) -> Self {
        Self {
            sounds,
            seen: BTreeSet::new(),
            attack_sounds: [String::new(), String::new()],
            detection_sounds: [String::new(), String::new()],
        }
    }
    pub(super) fn load(assets: &VirtualAssets) -> Result<Self, Box<dyn Error>> {
        let files = [content::scan(assets.read("data/ini/miscaudio.ini")?)?];
        let lines = &definition(&files, "MiscAudio", "")?.lines;
        let sound = |key| -> Result<String, Box<dyn Error>> {
            Ok(field(lines, 0, key)
                .map(scalar)
                .transpose()?
                .unwrap_or_default()
                .into())
        };
        let mut state = Self::new([
            sound("RadarNotifyOnlineSound")?,
            sound("RadarNotifyOfflineSound")?,
        ]);
        state.attack_sounds = [
            sound("RadarNotifyStructureUnderAttackSound")?,
            sound("RadarNotifyHarvesterUnderAttackSound")?,
        ];
        state.detection_sounds = [
            sound("StealthDiscoveredSound")?,
            sound("StealthNeutralizedSound")?,
        ];
        Ok(state)
    }
    pub(super) fn names(&self) -> impl Iterator<Item = &str> {
        self.sounds
            .iter()
            .chain(&self.attack_sounds)
            .chain(&self.detection_sounds)
            .map(String::as_str)
    }

    pub(super) fn reset(&mut self) {
        self.seen.clear();
    }
}

impl SourceAudio {
    pub(crate) fn radar_detection_warning(&mut self, type_index: usize, discovered: bool) {
        let index = usize::from(!discovered);
        let sound = self.radar.detection_sounds[index].clone();
        self.ui(&sound);
        let name = self.units[type_index].detection_eva[index].clone();
        self.stealth_detection_eva(&name);
    }
    pub(crate) fn radar_attack_warning(
        &mut self,
        kind: &generals_sim::skirmish::visibility::AttackKind,
        owner: usize,
        allied_to_viewer: bool,
    ) {
        use generals_sim::skirmish::visibility::AttackKind;
        let name =
            self.radar.attack_sounds[usize::from(matches!(kind, AttackKind::Harvester))].clone();
        self.ui(&name);
        if matches!(kind, AttackKind::Structure) {
            self.structure_attack_warning(owner == 0, allied_to_viewer);
        }
    }

    pub(super) fn update_radar(&mut self, battle: &Match) {
        if !battle.started {
            return;
        }
        self.queue_radar_events(
            battle.simulation.tick,
            battle.resource_owner(),
            &battle.simulation.presentation.radar_events,
        );
    }

    fn queue_radar_events(
        &mut self,
        frame: u64,
        viewed: Option<usize>,
        events: &[generals_sim::skirmish::radar_update::Event],
    ) {
        self.radar
            .seen
            .retain(|&(previous, _)| previous + 1 >= frame);
        for event in events {
            if !self.radar.seen.insert((event.frame, event.serial)) || viewed != Some(event.owner) {
                continue;
            }
            let name = self.radar.sounds[usize::from(!event.online)].clone();
            let _ = self.queue(&name, None, None, None, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use generals_sim::skirmish::radar_update::Event;

    #[test]
    fn original_ini_keys_bind_all_radar_audio_families() {
        use generals_assets::virtual_assets::{Asset, VirtualAssets};
        let assets = VirtualAssets::from_layers(Vec::new()).with_map_ini(vec![Asset {
            path: "data/ini/miscaudio.ini".into(), origin: "native radar field regression".into(),
            bytes: b"MiscAudio\n RadarNotifyOnlineSound = online\n RadarNotifyOfflineSound = offline\n RadarNotifyStructureUnderAttackSound = structure\n RadarNotifyHarvesterUnderAttackSound = harvester\n StealthDiscoveredSound = discovered\n StealthNeutralizedSound = neutralized\n RadarOnlineSound = wrong\n RadarStructureUnderAttackSound = wrong\nEnd\n".to_vec(),
        }]).unwrap();
        let state = super::State::load(&assets).unwrap();
        assert_eq!(
            state.names().collect::<Vec<_>>(),
            [
                "online",
                "offline",
                "structure",
                "harvester",
                "discovered",
                "neutralized"
            ]
        );
    }

    #[test]
    #[ignore = "requires original game installation"]
    fn installed_radar_warning_names_load_samples_and_queue_the_actual_event() {
        let (assets, battle) = crate::cleanup_verification::tests::installed();
        let mut audio = super::super::load(
            &assets,
            &battle.simulation.catalog,
            std::path::Path::new(""),
        )
        .unwrap();
        for name in [
            "RadarOn",
            "RadarOff",
            "RadarNotifyStructureUnderAttack",
            "RadarNotifyHarvesterUnderAttack",
        ] {
            let event = &audio.events[name];
            assert!(!event.sounds.is_empty());
            assert!(
                event
                    .sounds
                    .iter()
                    .all(|sample| audio.samples[sample].is_some())
            );
        }
        // Original Voice.ini declares these events with all sound fields commented out.
        for name in ["StealthDiscoveredSound", "StealthNeutralizedSound"] {
            assert!(audio.events[name].sounds.is_empty());
        }
        audio.radar_attack_warning(
            &generals_sim::skirmish::visibility::AttackKind::Structure,
            0,
            true,
        );
        let request = audio.requests.last().unwrap();
        assert_eq!(request.event, "RadarNotifyStructureUnderAttack");
        assert_eq!(request.sample_names, ["uwarning"]);
        assert!(request.object.is_none());
    }

    #[test]
    fn actual_queue_filters_owner_preserves_edges_and_resets_generation_deduplication() {
        let mut audio = super::super::speech_tests::audio();
        audio.radar = super::State::new(["first".into(), "second".into()]);
        let events = [
            Event {
                serial: 0,
                frame: 10,
                owner: 1,
                online: true,
            },
            Event {
                serial: 1,
                frame: 10,
                owner: 0,
                online: true,
            },
            Event {
                serial: 2,
                frame: 10,
                owner: 0,
                online: false,
            },
        ];
        audio.queue_radar_events(10, Some(0), &events);
        let names: Vec<_> = audio
            .requests
            .iter()
            .map(|request| request.event.as_str())
            .collect();
        assert_eq!(names, ["first", "second"]);
        assert!(
            audio
                .requests
                .iter()
                .all(|request| request.object.is_none() && request.position.is_none())
        );
        audio.queue_radar_events(10, Some(0), &events);
        assert_eq!(audio.requests.len(), 2);
        audio.radar.reset();
        audio.queue_radar_events(10, Some(0), &events);
        assert_eq!(audio.requests.len(), 4);
        // A remote edge already observed does not replay when the viewer changes.
        audio.queue_radar_events(10, Some(1), &events);
        assert_eq!(audio.requests.len(), 4);
    }
}
