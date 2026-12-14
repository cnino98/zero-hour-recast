//! `SkirmishGameOptionsMenu::populateSkirmishBattleHonors` in insertion order.
use super::Records;
use crate::content::map_selection::MapSelection;

pub struct Honor {
    pub image: &'static str,
    pub enabled: bool,
}

impl Records {
    pub fn honors_view(&self, maps: Option<&MapSelection>) -> Vec<Honor> {
        let bits = self.number("Honors");
        let mut result = vec![
            self.campaign(
                "CHINACampaign",
                ["ChinaCampaign_B", "ChinaCampaign_S", "ChinaCampaign_G"],
                bits & 0x1000 != 0,
            ),
            self.campaign(
                "GLACampaign",
                ["GLACampaign_B", "GLACampaign_S", "GLACampaign_G"],
                bits & 0x2000 != 0,
            ),
            self.campaign(
                "USACampaign",
                ["USACampaign_B", "USACampaign_S", "USACampaign_G"],
                bits & 0x800 != 0,
            ),
        ];
        let challenge = (0..9)
            .flat_map(|general| (0..3).map(move |difficulty| (general, difficulty)))
            .filter_map(|(general, difficulty)| {
                (self.number(&format!("ChallengeCampaign{general}_{difficulty}")) != 0)
                    .then_some(difficulty)
            })
            .max();
        result.push(Honor {
            image: ["Challenge_Bronz", "Challenge_Silver", "Challenge_Gold"]
                [challenge.unwrap_or(0)],
            enabled: challenge.is_some(),
        });
        result.push(Honor {
            image: "HonorAirWing",
            enabled: bits & 0x100 != 0,
        });
        result.push(Honor {
            image: "HonorBattleTank",
            enabled: bits & 0x80 != 0,
        });
        let official: Vec<_> = maps
            .into_iter()
            .flat_map(|maps| &maps.maps)
            .filter(|map| map.path.starts_with("maps/"))
            .collect();
        let difficulty = (2..=4).rev().find(|difficulty| {
            !official.is_empty()
                && official.iter().all(|map| {
                    (*difficulty..=4).any(|higher| {
                        self.number(&format!("{}_{}", map.path.replace('/', "\\"), higher)) > 0
                    })
                })
        });
        result.push(Honor {
            image: match difficulty {
                Some(4) => "Endurance_G",
                Some(3) => "Endurance_S",
                _ => "Endurance_B",
            },
            enabled: difficulty.is_some(),
        });
        result.push(Honor {
            image: "Apocalypse",
            enabled: bits & 0x2_0000 != 0,
        });
        result.push(Honor {
            image: if bits & 0x4000 != 0 {
                "HonorBlitz5"
            } else {
                "HonorBlitz10"
            },
            enabled: bits & 0xc000 != 0,
        });
        result.push(tier(
            self.number("BestWinStreak"),
            &[
                (3, "HonorStreak_B"),
                (10, "HonorStreak_S"),
                (25, "HonorStreak_G"),
                (100, "HonorStreak_100"),
                (500, "HonorStreak_500"),
                (1000, "HonorStreak_1000"),
            ],
        ));
        result.push(tier(
            self.number("Wins"),
            &[
                (100, "Domination_100"),
                (500, "Domination_500"),
                (1000, "Domination_1000"),
                (10000, "Domination_10000"),
            ],
        ));
        result.push(Honor {
            image: "Ultimate",
            enabled: !official.is_empty()
                && official.iter().all(|map| {
                    self.number(&format!("{}_4", map.path.replace('/', "\\")))
                        >= u32::try_from(map.capacity - 1).expect("source map capacity")
                }),
        });
        result
    }

    fn campaign(&self, field: &str, images: [&'static str; 3], legacy: bool) -> Honor {
        let difficulty = (0..3)
            .rev()
            .find(|difficulty| self.number(&format!("{field}_{difficulty}")) != 0);
        Honor {
            image: images[difficulty.unwrap_or(0)],
            enabled: difficulty.is_some() || legacy,
        }
    }
}

fn tier(value: u32, tiers: &[(u32, &'static str)]) -> Honor {
    let selected = tiers
        .iter()
        .rev()
        .find(|(threshold, _)| value >= *threshold);
    Honor {
        image: selected.unwrap_or(&tiers[0]).1,
        enabled: selected.is_some(),
    }
}

impl Records {
    pub fn honor_tooltip(&self, index: usize, enabled: bool) -> String {
        let base = match index {
            0 => "CampaignChina",
            1 => "CampaignGLA",
            2 => "CampaignUSA",
            3 => "CampaignChallenge",
            4 => "AirWing",
            5 => "BattleTank",
            6 => "Endurance",
            7 => "Apocalypse",
            8 => "Blitz",
            9 => "Streak",
            10 => "Domination",
            _ => "Ultimate",
        };
        let suffix = if enabled {
            match index {
                8 => if self.number("Honors") & 0x4000 != 0 {
                    "5"
                } else {
                    "10"
                }
                .to_owned(),
                9 => [1000, 500, 100, 25, 10, 3]
                    .into_iter()
                    .find(|threshold| self.number("BestWinStreak") >= *threshold)
                    .unwrap_or(3)
                    .to_string(),
                10 => [10000, 1000, 500, 100]
                    .into_iter()
                    .find(|threshold| self.number("Wins") >= *threshold)
                    .unwrap_or(100)
                    .to_string(),
                _ => String::new(),
            }
        } else {
            "Disabled".to_owned()
        };
        format!("TOOLTIP:BattleHonor{base}{suffix}")
    }
}
