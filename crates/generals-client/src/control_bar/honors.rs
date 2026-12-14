//! Authored skirmish career statistics and six-column battle-honors list.
use super::results;
use bevy::prelude::*;
use generals_assets::virtual_assets::VirtualAssets;
use std::{collections::BTreeMap, error::Error};

pub struct Label {
    pub name: String,
    pub window: results::Window,
    pub field: Option<&'static str>,
}

pub struct Data {
    pub labels: Vec<Label>,
    pub list: Rect,
    pub columns: Vec<u16>,
}

pub const IMAGES: &[&str] = &[
    "ChinaCampaign_G",
    "ChinaCampaign_S",
    "ChinaCampaign_B",
    "GLACampaign_G",
    "GLACampaign_S",
    "GLACampaign_B",
    "USACampaign_G",
    "USACampaign_S",
    "USACampaign_B",
    "Challenge_Gold",
    "Challenge_Silver",
    "Challenge_Bronz",
    "HonorAirWing",
    "HonorBattleTank",
    "Endurance_G",
    "Endurance_S",
    "Endurance_B",
    "Apocalypse",
    "HonorBlitz5",
    "HonorBlitz10",
    "HonorStreak_1000",
    "HonorStreak_500",
    "HonorStreak_100",
    "HonorStreak_G",
    "HonorStreak_S",
    "HonorStreak_B",
    "Domination_10000",
    "Domination_1000",
    "Domination_500",
    "Domination_100",
    "Ultimate",
    "Star-Bronze",
    "Star-Silver",
    "Star-Gold",
    "RedYell_Star",
];

pub fn load(
    assets: &VirtualAssets,
    strings: &BTreeMap<String, String>,
) -> Result<Data, Box<dyn Error>> {
    let asset = assets.read("window/menus/skirmishgameoptionsmenu.wnd")?;
    let source = std::str::from_utf8(&asset.bytes)?;
    let mut labels = Vec::new();
    let mut list = None;
    for block in source.split("WINDOWTYPE = ").skip(1) {
        let name = results::quoted(results::property(block, "NAME")?)?;
        if name == "SkirmishGameOptionsMenu.wnd:ListboxInfo" {
            let columns = results::property(block, "LISTBOXDATA")?
                .split("COLUMNSWIDTH:")
                .skip(1)
                .map(|tail| {
                    tail.split(',')
                        .next()
                        .ok_or("missing honor column width")?
                        .trim()
                        .parse::<u16>()
                        .map_err(Into::into)
                })
                .collect::<Result<Vec<_>, Box<dyn Error>>>()?;
            if columns.is_empty() || columns.iter().sum::<u16>() != 100 {
                return Err("native honor list columns differ".into());
            }
            list = Some((super::window_area(block)?, columns));
        }
        let Some(suffix) = name.strip_prefix("SkirmishGameOptionsMenu.wnd:StaticText") else {
            continue;
        };
        let (field, accepted) = match suffix {
            "Wins" | "Losses" | "Streak" | "BestStreak" => (None, true),
            "WinsValue" => (Some("Wins"), true),
            "LossesValue" => (Some("Losses"), true),
            "StreakValue" => (Some("WinStreak"), true),
            "BestStreakValue" => (Some("BestWinStreak"), true),
            _ => (None, false),
        };
        if accepted {
            labels.push(Label {
                name: name.to_owned(),
                window: results::window(block, strings)?,
                field,
            });
        }
    }
    if labels.len() != 8 {
        return Err("missing authored skirmish statistics fields".into());
    }
    let (list, columns) = list.ok_or("missing authored battle honors list")?;
    Ok(Data {
        labels,
        list,
        columns,
    })
}
