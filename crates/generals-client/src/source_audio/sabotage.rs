//! Original sabotage/hijack feedback and their victim EVA checks, SH 2bfaea60.
use super::{
    SourceAudio,
    data::{ST_GLOBAL, ST_PLAYER, ST_SHROUDED},
};
use crate::content::world_data::RENDER_TO_SOURCE;
use crate::{
    playtest::Match,
    playtest_view,
    skirmish_data::{blocks, definition, field, scalar, source_numbers},
};
use bevy::prelude::Vec3;
use generals_assets::{
    content::{self, ContentLine},
    virtual_assets::VirtualAssets,
};
use generals_sim::skirmish::{Faction, sabotage::Effect};
use std::{collections::BTreeSet, error::Error, path::Path};

struct Eva {
    sounds: [Vec<String>; 3],
    priority: u32,
    checks: u32,
    expires: u32,
}
struct Check {
    kind: usize,
    triggered: u32,
    next: u32,
    played: bool,
}
const EVA_NAMES: [&str; 53] = [
    "CashStolen",
    "BuildingSabotaged",
    "VehicleStolen",
    "BuildingStolen",
    "BuildingBeingStolen",
    "SuperweaponReady_Own_ParticleCannon",
    "SuperweaponReady_Own_Nuke",
    "SuperweaponReady_Own_ScudStorm",
    "SuperweaponReady_Ally_ParticleCannon",
    "SuperweaponReady_Ally_Nuke",
    "SuperweaponReady_Ally_ScudStorm",
    "SuperweaponReady_Enemy_ParticleCannon",
    "SuperweaponReady_Enemy_Nuke",
    "SuperweaponReady_Enemy_ScudStorm",
    "SuperweaponLaunched_Own_ParticleCannon",
    "SuperweaponLaunched_Own_Nuke",
    "SuperweaponLaunched_Own_ScudStorm",
    "SuperweaponLaunched_Ally_ParticleCannon",
    "SuperweaponLaunched_Ally_Nuke",
    "SuperweaponLaunched_Ally_ScudStorm",
    "SuperweaponLaunched_Enemy_ParticleCannon",
    "SuperweaponLaunched_Enemy_Nuke",
    "SuperweaponLaunched_Enemy_ScudStorm",
    "SuperweaponLaunched_Own_GPS_Scrambler",
    "SuperweaponLaunched_Ally_GPS_Scrambler",
    "SuperweaponLaunched_Enemy_GPS_Scrambler",
    "SuperweaponLaunched_Own_Sneak_Attack",
    "SuperweaponLaunched_Ally_Sneak_Attack",
    "SuperweaponLaunched_Enemy_Sneak_Attack",
    "BaseUnderAttack",
    "AllyUnderAttack",
    "EnemyBlackLotusDetected",
    "EnemyJarmenKellDetected",
    "EnemyColonelBurtonDetected",
    "OwnBlackLotusDetected",
    "OwnJarmenKellDetected",
    "OwnColonelBurtonDetected",
    "LowPower",
    "InsufficientFunds",
    "SuperweaponDetected_Own_ParticleCannon",
    "SuperweaponDetected_Own_Nuke",
    "SuperweaponDetected_Own_ScudStorm",
    "SuperweaponDetected_Ally_ParticleCannon",
    "SuperweaponDetected_Ally_Nuke",
    "SuperweaponDetected_Ally_ScudStorm",
    "SuperweaponDetected_Enemy_ParticleCannon",
    "SuperweaponDetected_Enemy_Nuke",
    "SuperweaponDetected_Enemy_ScudStorm",
    "BuildingLost",
    "BeaconDetected",
    "UnitLost",
    "GeneralLevelUp",
    "UpgradeComplete",
];
pub(super) fn supports_eva(name: &str) -> bool {
    EVA_NAMES.contains(&name)
}

pub(super) struct State {
    sounds: [String; 5],
    eva: [Option<Eva>; EVA_NAMES.len()],
    money_volume: f32,
    seen: BTreeSet<(u64, usize)>,
    advisor_seen: std::collections::HashSet<(u64, usize, generals_sim::skirmish::advisor::Kind)>,
    checks: Vec<Check>,
    should_play: [bool; EVA_NAMES.len()],
    frame: Option<u32>,
}
impl State {
    pub(super) fn load(assets: &VirtualAssets, options: &Path) -> Result<Self, Box<dyn Error>> {
        let misc = [content::scan(assets.read("data/ini/miscaudio.ini")?)?];
        let lines = &definition(&misc, "MiscAudio", "")?.lines;
        let mut sounds = std::array::from_fn(|_| String::new());
        for (sound, key) in sounds.iter_mut().zip([
            "MoneyWithdrawSound",
            "SabotageResetTimeBuilding",
            "SabotageShutDownBuilding",
            "MoneyDepositSound",
            "RadarInfiltrationSound",
        ]) {
            *sound = field(lines, 0, key)
                .map(scalar)
                .transpose()?
                .unwrap_or_default()
                .into();
        }
        let files = [content::scan(assets.read("data/ini/eva.ini")?)?];
        let eva = EVA_NAMES
            .into_iter()
            .map(|name| {
                if files[0]
                    .declarations
                    .iter()
                    .any(|event| event.kind == "EvaEvent" && event.name == name)
                {
                    load_eva(&definition(&files, "EvaEvent", name)?.lines).map(Some)
                } else {
                    Ok(None)
                }
            })
            .collect::<Result<Vec<_>, _>>()?
            .try_into()
            .unwrap_or_else(|_| unreachable!("loaded original EVA slots"));
        let settings = [content::scan(assets.read("data/ini/audiosettings.ini")?)?];
        let settings = &definition(&settings, "AudioSettings", "")?.lines;
        // AudioSettings defaults this volume to zero for RTS_ZEROHOUR.
        let mut money_volume =
            super::data::percent(settings, "DefaultMoneyTransactionVolume", 0.0)?;
        if options.is_file() {
            for line in std::fs::read_to_string(options)?.lines() {
                if let Some((key, value)) = line.split_once('=')
                    && key.trim() == "MoneyTransactionVolume"
                {
                    money_volume = super::data::signed_number(value.trim())?.max(0.0) / 100.0;
                }
            }
        }
        Ok(Self {
            sounds,
            eva,
            money_volume,
            seen: BTreeSet::new(),
            advisor_seen: std::collections::HashSet::new(),
            checks: Vec::new(),
            should_play: [false; EVA_NAMES.len()],
            frame: None,
        })
    }
    pub(super) fn names(&self) -> impl Iterator<Item = &str> {
        self.sounds
            .iter()
            .map(String::as_str)
            .chain(std::iter::once("RadarEvent"))
            .chain(
                self.eva
                    .iter()
                    .flatten()
                    .flat_map(|eva| eva.sounds.iter().flatten().map(String::as_str)),
            )
    }
    pub(super) fn eva_name(&self, name: &str) -> bool {
        self.eva
            .iter()
            .flatten()
            .any(|eva| eva.sounds.iter().flatten().any(|sound| sound == name))
    }
    pub(super) fn reset(&mut self) {
        self.seen.clear();
        self.advisor_seen.clear();
        self.checks.clear();
        self.should_play = [false; EVA_NAMES.len()];
        self.frame = None;
    }
    fn next_eva(&mut self, frame: u32, playing: bool) -> Option<usize> {
        if frame < 2 || self.frame == Some(frame) {
            return None;
        }
        self.frame = Some(frame);
        // Native EVA enum order, retaining the existing storage indices.
        for kind in [37, 38]
            .into_iter()
            .chain(39..48)
            .chain(14..23)
            .chain(5..14)
            .chain([48, 29, 30, 49])
            .chain(31..37)
            .chain([50, 51, 2, 3, 0, 52, 4, 1])
            .chain(23..29)
        {
            if self.should_play[kind]
                && let Some(eva) = &self.eva[kind]
                && !self.checks.iter().any(|check| check.kind == kind)
            {
                self.checks.push(Check {
                    kind,
                    triggered: frame,
                    next: frame.wrapping_add(eva.checks),
                    played: false,
                });
            }
        }
        self.should_play = [false; EVA_NAMES.len()];
        self.checks.retain(|check| {
            !(check.played && check.next <= frame.wrapping_add(1)
                || !check.played
                    && check
                        .triggered
                        .wrapping_add(self.eva[check.kind].as_ref().unwrap().expires)
                        <= frame)
        });
        if playing {
            return None;
        }
        let mut chosen = None;
        let mut priority = 0;
        for (index, check) in self.checks.iter().enumerate() {
            let eva = self.eva[check.kind].as_ref().unwrap();
            if !check.played && eva.priority > priority {
                priority = eva.priority;
                chosen = Some(index);
            }
        }
        let check = &mut self.checks[chosen?];
        check.played = true;
        check.next = frame.wrapping_add(self.eva[check.kind].as_ref().unwrap().checks);
        Some(check.kind)
    }
    #[cfg(test)]
    pub(super) fn fixture() -> Self {
        Self {
            sounds: std::array::from_fn(|_| String::new()),
            eva: std::array::from_fn(|_| {
                Some(Eva {
                    sounds: std::array::from_fn(|_| Vec::new()),
                    priority: 4,
                    checks: 150,
                    expires: 150,
                })
            }),
            money_volume: 0.0,
            seen: BTreeSet::new(),
            advisor_seen: std::collections::HashSet::new(),
            checks: Vec::new(),
            should_play: [false; EVA_NAMES.len()],
            frame: None,
        }
    }
}
fn load_eva(lines: &[ContentLine]) -> Result<Eva, Box<dyn Error>> {
    let mut sounds = std::array::from_fn(|_| Vec::new());
    for side in blocks(lines, 0, "SideSounds")? {
        let index = match field(side, 1, "Side").map(scalar).transpose()? {
            Some("America") => 0,
            Some("China") => 1,
            Some("GLA") => 2,
            _ => continue,
        };
        sounds[index] =
            field(side, 1, "Sounds").map_or_else(Vec::new, |line| line.tokens[1..].to_vec());
    }
    Ok(Eva {
        sounds,
        priority: field(lines, 0, "Priority")
            .map_or(Ok(1), |line| source_numbers::unsigned(scalar(line)?))?,
        checks: field(lines, 0, "TimeBetweenChecksMS").map_or(Ok(900), |line| {
            source_numbers::duration_frames(scalar(line)?)
        })?,
        expires: field(lines, 0, "ExpirationTimeMS").map_or(Ok(150), |line| {
            source_numbers::duration_frames(scalar(line)?)
        })?,
    })
}
impl SourceAudio {
    pub(crate) const fn insufficient_funds(&mut self) {
        self.sabotage.should_play[38] = true;
    }
    pub(super) const fn upgrade_complete(&mut self) {
        self.sabotage.should_play[52] = true;
    }
    pub(super) fn stealth_detection_eva(&mut self, name: &str) {
        if let Some(index) = EVA_NAMES.iter().position(|&event| event == name) {
            self.sabotage.should_play[index] = true;
        }
    }
    pub(super) const fn structure_attack_warning(&mut self, local: bool, allied_to_viewer: bool) {
        if local {
            self.sabotage.should_play[29] = true;
        } else if allied_to_viewer {
            self.sabotage.should_play[30] = true;
        }
    }

    pub(crate) fn ready_superweapon(&mut self, relation: usize, power_type: &str) {
        if let Some(kind) = superweapon_kind(power_type) {
            self.sabotage.should_play[5 + relation * 3 + kind] = true;
        }
    }

    pub(super) fn launch_superweapon(&mut self, relation: usize, power_type: &str) {
        let index = match power_type {
            "SPECIAL_GPS_SCRAMBLER" | "SLTH_SPECIAL_GPS_SCRAMBLER" => 23 + relation,
            "SPECIAL_SNEAK_ATTACK" => 26 + relation,
            name => {
                let Some(kind) = superweapon_kind(name) else {
                    return;
                };
                14 + relation * 3 + kind
            }
        };
        self.sabotage.should_play[index] = true;
    }

    pub(super) fn ability_feedback(
        &mut self,
        event: &generals_sim::skirmish::special_ability::FeedbackEvent,
        viewer: usize,
    ) {
        use generals_sim::skirmish::special_ability::FeedbackEffect;
        if event.victim != viewer {
            return;
        }
        match &event.effect {
            FeedbackEffect::Infiltration {
                building_stolen_warning,
            } => {
                if *building_stolen_warning {
                    self.sabotage.should_play[4] = true;
                }
                self.infiltration_warning();
            }
            FeedbackEffect::BuildingStolen => self.sabotage.should_play[3] = true,
            FeedbackEffect::CashStolen(_) => self.sabotage.should_play[0] = true,
            FeedbackEffect::PowerCashStolen(_) => {
                let name = self.sabotage.sounds[0].clone();
                self.sabotage_sound(
                    &name,
                    None,
                    None,
                    Some(true),
                    true,
                    self.sabotage.money_volume,
                );
            }
            FeedbackEffect::CaptureFlash | FeedbackEffect::DisableParticles { .. } => {}
        }
    }

    pub(crate) fn money_deposit(&mut self, local: bool) {
        let name = self.sabotage.sounds[3].clone();
        self.sabotage_sound(
            &name,
            None,
            None,
            Some(local),
            true,
            self.sabotage.money_volume,
        );
    }

    pub const fn apply_money_transaction_volume(&mut self, volume: f32) {
        self.sabotage.money_volume = volume;
    }

    pub(crate) fn infiltration_warning(&mut self) {
        let sound = self.sabotage.sounds[4].clone();
        self.ui(&sound);
    }

    pub(super) fn update_sabotage(
        &mut self,
        battle: &Match,
        playing: bool,
        random: &mut impl FnMut([u32; 2]) -> u32,
    ) {
        if !battle.started {
            return;
        }
        let game = &battle.simulation;
        let viewed = battle.viewed_player();
        self.collect_advisor_events(game, viewed);
        self.sabotage.seen.retain(|&(frame, source)| {
            game.presentation
                .sabotage_events
                .iter()
                .any(|event| event.frame == frame && event.source == source)
                || game
                    .presentation
                    .hijacker_events
                    .iter()
                    .any(|event| event.frame == frame && event.source == source)
        });
        for event in &game.presentation.hijacker_events {
            if self.sabotage.seen.insert((event.frame, event.source)) && event.victim == viewed {
                self.sabotage.should_play[2] = true;
            }
        }
        for event in &game.presentation.sabotage_events {
            if !self.sabotage.seen.insert((event.frame, event.source)) {
                continue;
            }
            let source = &game.entities[event.source];
            let target = &game.entities[event.target];
            let effect = &game.catalog[source.type_index].behavior.sabotage[event.module].effect;
            let sound = match effect {
                Effect::FakeBuilding => None,
                Effect::CommandCenter | Effect::Superweapon => Some(1),
                Effect::SupplyCenter { .. } => Some(0),
                _ => Some(2),
            };
            if let Some(index) = sound {
                let name = self.sabotage.sounds[index].clone();
                let point = playtest_view::unit_position(game, event.target) * RENDER_TO_SOURCE;
                self.sabotage_sound(
                    &name,
                    None,
                    Some(point),
                    None,
                    matches!(
                        game.visibility_cell(viewed, target.position),
                        generals_sim::skirmish::visibility::Status::Clear
                    ),
                    1.0,
                );
            }
            if matches!(effect, Effect::SupplyCenter { .. }) && event.cash > 0 {
                for (index, owner) in [(0, target.owner), (3, source.owner)] {
                    let name = self.sabotage.sounds[index].clone();
                    self.sabotage_sound(
                        &name,
                        None,
                        None,
                        Some(owner == viewed),
                        true,
                        self.sabotage.money_volume,
                    );
                }
            }
            if target.owner == viewed {
                self.sabotage.should_play[usize::from(
                    !matches!(effect, Effect::SupplyCenter { .. }) || event.cash == 0,
                )] = true;
            }
        }
        if self.eva_enabled
            && let Some(kind) = self.sabotage.next_eva(game.update_frame(), playing)
        {
            let faction = match game.players.get(viewed).map(|player| player.faction) {
                Some(
                    Faction::Usa
                    | Faction::UsaAirForce
                    | Faction::UsaLaser
                    | Faction::UsaSuperweapon,
                ) => 0,
                Some(
                    Faction::China
                    | Faction::ChinaTank
                    | Faction::ChinaInfantry
                    | Faction::ChinaNuke,
                ) => 1,
                Some(
                    Faction::Gla | Faction::GlaToxin | Faction::GlaDemolition | Faction::GlaStealth,
                ) => 2,
                Some(Faction::Civilian) | None => return,
            };
            let sounds = &self.sabotage.eva[kind].as_ref().unwrap().sounds[faction];
            if !sounds.is_empty() {
                let maximum = u32::try_from(sounds.len() - 1).expect("native EVA sound count");
                let index = usize::try_from(random([0, maximum])).expect("native EVA sound index");
                let name = sounds[index].clone();
                let _ = self.queue(&name, None, None, None, false);
            }
        }
    }
    fn collect_advisor_events(&mut self, game: &generals_sim::skirmish::Skirmish, viewed: usize) {
        use generals_sim::skirmish::advisor::Kind;
        if self.sabotage.frame != Some(game.update_frame()) {
            self.sabotage.should_play[37] = game
                .players
                .get(viewed)
                .is_some_and(|player| !player.has_sufficient_power(game.tick));
        }
        self.sabotage.advisor_seen.retain(|&(frame, owner, kind)| {
            game.presentation
                .advisor_events
                .iter()
                .any(|event| event.frame == frame && event.owner == owner && event.kind == kind)
        });
        for event in &game.presentation.advisor_events {
            if !self
                .sabotage
                .advisor_seen
                .insert((event.frame, event.owner, event.kind))
            {
                continue;
            }
            match event.kind {
                Kind::SuperweaponDetected(kind) => {
                    let relation = if event.owner == viewed {
                        0
                    } else if game.enemies(viewed, event.owner) {
                        2
                    } else {
                        1
                    };
                    self.sabotage.should_play[39 + relation * 3 + usize::from(kind)] = true;
                }
                Kind::BuildingLost if event.owner == viewed => self.sabotage.should_play[48] = true,
                Kind::UnitLost if event.owner == viewed => self.sabotage.should_play[50] = true,
                Kind::GeneralLevelUp if event.owner == viewed => {
                    self.sabotage.should_play[51] = true;
                }
                _ => {}
            }
        }
    }

    fn sabotage_sound(
        &mut self,
        name: &str,
        object: Option<usize>,
        point: Option<Vec3>,
        local: Option<bool>,
        clear: bool,
        volume: f32,
    ) {
        let Some(event) = self.events.get(name) else {
            return;
        };
        if volume <= 0.0 || event.restrictions & ST_PLAYER != 0 && !local.unwrap_or(!event.world) {
            return;
        }
        let hidden = event.world
            && event.restrictions & ST_GLOBAL == 0
            && event.restrictions & ST_SHROUDED != 0
            && event.priority != 4
            && !clear;
        let count = self.requests.len();
        let _ = self.queue(name, object, point, None, false);
        if hidden {
            self.requests.truncate(count);
        } else if let Some(request) = self.requests.get_mut(count) {
            request.volume *= volume;
        }
    }
}

fn superweapon_kind(power_type: &str) -> Option<usize> {
    Some(match power_type {
        "SPECIAL_PARTICLE_UPLINK_CANNON"
        | "SUPW_SPECIAL_PARTICLE_UPLINK_CANNON"
        | "LAZR_SPECIAL_PARTICLE_UPLINK_CANNON" => 0,
        "SPECIAL_NEUTRON_MISSILE"
        | "NUKE_SPECIAL_NEUTRON_MISSILE"
        | "SUPW_SPECIAL_NEUTRON_MISSILE" => 1,
        "SPECIAL_SCUD_STORM" => 2,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/source_audio/sabotage/remaining_installed.rs"
    ));

    #[test]
    fn signed_retail_expiration_and_unsigned_eva_deadlines_match_native() {
        let line = super::ContentLine {
            line: 1,
            tokens: vec!["ExpirationTimeMS".into(), "-1".into()],
            raw: String::new(),
            assigned: true,
            depth: Some(0),
        };
        let mut state = State::fixture();
        let parsed = super::load_eva(&[line]).unwrap();
        assert_eq!(parsed.expires, 128_849_016);
        state.eva[0] = Some(parsed);
        state.should_play[0] = true;
        assert_eq!(state.next_eva(50, true), None);
        assert_eq!(state.next_eva(51, false), Some(0));
        let mut state = State::fixture();
        state.should_play[0] = true;
        assert_eq!(state.next_eva(u32::MAX - 1, true), None);
        assert!(state.checks.is_empty());
    }

    #[test]
    fn radar_structure_eva_distinguishes_local_owner_and_observed_relationship() {
        use generals_sim::skirmish::visibility::AttackKind;
        let mut audio = super::super::speech_tests::audio();
        for (owner, allied, expected) in [
            (0, false, [true, false]),
            (1, false, [false, false]),
            (1, true, [false, true]),
        ] {
            audio.sabotage.should_play = [false; super::EVA_NAMES.len()];
            audio.radar_attack_warning(&AttackKind::Structure, owner, allied);
            assert_eq!(&audio.sabotage.should_play[29..31], &expected);
        }
        audio.sabotage.should_play = [false; super::EVA_NAMES.len()];
        audio.radar_attack_warning(&AttackKind::Unit, 0, true);
        assert!(!audio.sabotage.should_play.iter().any(|value| *value));
    }
    use super::*;
    #[test]
    fn remaining_advisor_slots_keep_native_enum_order_around_existing_callbacks() {
        let mut state = State::fixture();
        state.should_play.fill(true);
        state.next_eva(2, true);
        let names: Vec<_> = state
            .checks
            .iter()
            .map(|check| EVA_NAMES[check.kind])
            .collect();
        assert_eq!(
            &names[..3],
            [
                "LowPower",
                "InsufficientFunds",
                "SuperweaponDetected_Own_ParticleCannon"
            ]
        );
        let tail: Vec<_> = names
            .iter()
            .copied()
            .filter(|name| {
                [
                    "BuildingLost",
                    "BaseUnderAttack",
                    "BeaconDetected",
                    "UnitLost",
                    "GeneralLevelUp",
                    "VehicleStolen",
                    "CashStolen",
                    "UpgradeComplete",
                    "BuildingBeingStolen",
                ]
                .contains(name)
            })
            .collect();
        assert_eq!(
            tail,
            [
                "BuildingLost",
                "BaseUnderAttack",
                "BeaconDetected",
                "UnitLost",
                "GeneralLevelUp",
                "VehicleStolen",
                "CashStolen",
                "UpgradeComplete",
                "BuildingBeingStolen"
            ]
        );
        assert_eq!(names.len(), 53);
    }

    #[test]
    fn simultaneous_native_ability_warnings_keep_eva_enum_order() {
        let mut state = State::fixture();
        state.should_play[..5].fill(true);
        state.next_eva(2, true);
        assert_eq!(
            state
                .checks
                .iter()
                .map(|check| check.kind)
                .collect::<Vec<_>>(),
            [2, 3, 0, 4, 1]
        );
        assert!(state.checks.iter().all(|check| !check.played));
        state.next_eva(2, true);
        assert_eq!(state.checks.len(), 5);
    }

    #[test]
    fn victim_eva_coalesces_and_preserves_priority_order_cooldown_and_expiration() {
        let mut state = State::fixture();
        state.should_play[..2].fill(true);
        assert_eq!(state.next_eva(2, false), Some(0));
        assert_eq!(state.next_eva(2, false), None);
        assert_eq!(state.next_eva(3, true), None);
        assert_eq!(state.next_eva(4, false), Some(1));
        state.should_play[0] = true;
        assert_eq!(state.next_eva(5, false), None);
        state.should_play[0] = true;
        assert_eq!(state.next_eva(152, false), None);
        state.should_play[0] = true;
        assert_eq!(state.next_eva(153, false), Some(0));
        let mut state = State::fixture();
        state.should_play[0] = true;
        assert_eq!(state.next_eva(2, true), None);
        assert_eq!(state.next_eva(152, false), None);
    }

    #[test]
    fn simultaneous_victim_checks_keep_native_vehicle_cash_building_enum_order() {
        let mut state = State::fixture();
        state.should_play[..3].fill(true);
        assert_eq!(state.next_eva(2, false), Some(2));
        assert_eq!(state.next_eva(2, false), None);
        assert_eq!(state.next_eva(3, false), Some(0));
        assert_eq!(state.next_eva(4, false), Some(1));
        state.should_play[2] = true;
        assert_eq!(state.next_eva(5, false), None);
    }

    #[test]
    fn unauthored_launch_announcement_does_not_enter_eva_queue() {
        let mut state = State::fixture();
        state.eva[23] = None;
        state.should_play[23] = true;
        state.should_play[25] = true;
        assert_eq!(state.next_eva(2, false), Some(25));
        assert_eq!(state.checks.len(), 1);
    }

    #[test]
    fn effect_sound_keeps_native_position_and_applies_player_and_shroud_before_output() {
        let mut audio = super::super::speech_tests::audio();
        let event = audio.events.get_mut("click").unwrap();
        event.world = true;
        event.restrictions = ST_PLAYER | ST_SHROUDED;
        let point = Vec3::new(300.0, 20.0, -400.0);
        audio.sabotage_sound("click", Some(7), Some(point), Some(false), true, 1.0);
        audio.sabotage_sound("click", Some(7), Some(point), Some(true), false, 1.0);
        assert!(audio.requests.is_empty());
        audio.sabotage_sound("click", Some(7), Some(point), Some(true), true, 0.5);
        assert_eq!(audio.requests.len(), 1);
        assert_eq!(audio.requests[0].position, Some(point));
        assert_eq!(audio.requests[0].object, Some(7));
        assert_eq!(audio.requests[0].volume.to_bits(), 0.5_f32.to_bits());
        // GameSounds exempts GLOBAL before inspecting SHROUDED. The normal
        // parser also clears this combination; retain the source boundary here.
        audio.events.get_mut("click").unwrap().restrictions |= ST_GLOBAL;
        audio.sabotage_sound("click", Some(7), Some(point), Some(true), false, 0.5);
        assert_eq!(audio.requests.len(), 2);
        audio.sabotage_sound("click", Some(7), Some(point), Some(false), false, 0.5);
        assert_eq!(audio.requests.len(), 2, "GLOBAL does not bypass PLAYER");
    }
}
