//! ScoreScreen1146–1278 honors and1360–1410 challenge medals.
use super::{OpponentDifficulty, Records, Skirmish};

impl Records {
    pub(super) fn honors(&mut self, game: &Skirmish, map: &str) {
        let score = &game.players[0].statistics;
        let mut bits = self.number("Honors");
        if self.number("WinStreak") >= 5 {
            bits |= 0x2;
        }
        for (field, templates) in [
            (
                "SCUD",
                &[
                    "GLAScudStorm",
                    "Boss_GLAScudStorm",
                    "Chem_GLAScudStorm",
                    "Slth_GLAScudStorm",
                    "Demo_GLAScudStorm",
                ][..],
            ),
            (
                "PPC",
                &[
                    "AmericaParticleCannonUplink",
                    "AirF_AmericaParticleCannonUplink",
                    "Lazr_AmericaParticleCannonUplink",
                    "SupW_AmericaParticleCannonUplink",
                    "Boss_ParticleCannonUplink",
                ][..],
            ),
            (
                "Nuke",
                &[
                    "ChinaNuclearMissileLauncher",
                    "Boss_NuclearMissileLauncher",
                    "Infa_ChinaNuclearMissileLauncher",
                    "Nuke_ChinaNuclearMissileLauncher",
                    "Tank_ChinaNuclearMissileLauncher",
                ][..],
            ),
        ] {
            if templates.iter().any(|name| {
                score
                    .objects_built
                    .get(*name)
                    .is_some_and(|&count| count > 0)
            }) {
                self.fields.insert(field.into(), "yes".into());
            }
        }
        if ["SCUD", "PPC", "Nuke"]
            .iter()
            .all(|field| self.text(field).eq_ignore_ascii_case("yes"))
        {
            bits |= 0x2_0000;
        }
        let mut vehicles = 0_u32;
        let mut aircraft = 0_u32;
        for unit in &game.catalog {
            let count = score.objects_built.get(&unit.name).copied().unwrap_or(0);
            if unit.kind_of.iter().any(|kind| kind == "AIRCRAFT") {
                aircraft += count;
            } else if unit.kind_of.iter().any(|kind| kind == "VEHICLE") {
                vehicles += count;
            }
        }
        if vehicles >= 50 {
            bits |= 0x80;
        }
        if aircraft >= 20 {
            bits |= 0x100;
        }
        if game.update_frame() / 30 / 60 < 5 {
            bits |= 0x4000;
        }
        if game.update_frame() / 30 / 60 < 10 {
            bits |= 0x8000;
        }
        if self.number("LoyalGames") >= 20 {
            bits |= match game.players[0].side.as_deref() {
                Some("America") => 0x20,
                Some("China") => 0x40,
                Some("GLA") => 0x200,
                _ => 0,
            };
        }
        self.set("Honors", bits);
        self.endurance(game, map);
    }

    fn endurance(&mut self, game: &Skirmish, map: &str) {
        let mut counts = [0_u32; 3];
        let mut helpers = false;
        for (owner, slot) in game.slots.iter().enumerate() {
            let Some(difficulty) = slot.difficulty else {
                continue;
            };
            if game.allied(0, owner) {
                helpers = true;
                continue;
            }
            let index = match difficulty {
                OpponentDifficulty::Easy => 0,
                OpponentDifficulty::Normal => 1,
                OpponentDifficulty::Hard => 2,
            };
            counts[index] += 1;
        }
        // The source intentionally permits endurance records with allied AI.
        for index in 0..3 {
            if counts[index] == 0 {
                continue;
            }
            let field = format!("{map}_{}", index + 2);
            let defeated = counts[index..].iter().sum();
            self.set(&field, self.number(&field).max(defeated));
        }
        if !helpers && counts[2] > 0 {
            self.set(
                "Challenge",
                self.number("Challenge") | (1 << (counts[2] - 1)),
            );
        }
    }
}
