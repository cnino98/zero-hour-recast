//! `PopulatePlayerTemplateComboBox`: source order, SIDE labels and persona locks.
use super::{find, optional_value, results, translate};
use generals_assets::{
    content::{self, ContentFile},
    roster::{Eligibility, GeneralPersona, PlayerTemplate, skirmish_eligibility},
    virtual_assets::VirtualAssets,
};
use generals_sim::skirmish::Faction;
use std::{collections::BTreeMap, error::Error};

pub struct FactionChoice {
    pub faction: Faction,
    pub label: String,
    pub tooltip: String,
}

pub(super) fn load(
    assets: &VirtualAssets,
    labels: &BTreeMap<String, String>,
) -> Result<(Vec<FactionChoice>, Vec<Faction>), Box<dyn Error>> {
    let templates = content::scan(assets.read("data/ini/playertemplate.ini")?)?;
    let challenge = content::scan(assets.read("data/ini/challengemode.ini")?)?;
    choices(&templates, &challenge, labels)
}

fn choices(
    templates: &ContentFile,
    challenge: &ContentFile,
    labels: &BTreeMap<String, String>,
) -> Result<(Vec<FactionChoice>, Vec<Faction>), Box<dyn Error>> {
    let definitions: Vec<_> = templates
        .declarations
        .iter()
        .filter(|declaration| declaration.kind == "PlayerTemplate")
        .collect();
    let players = definitions
        .iter()
        .map(|declaration| {
            Ok(PlayerTemplate {
                name: declaration.name.clone(),
                side: optional_value(&declaration.lines, "Side")?
                    .unwrap_or("")
                    .into(),
                starting_building: optional_value(&declaration.lines, "StartingBuilding")?
                    .unwrap_or("")
                    .into(),
                old_faction: boolean(optional_value(&declaration.lines, "OldFaction")?)?,
            })
        })
        .collect::<Result<Vec<_>, Box<dyn Error>>>()?;
    let mut personas = Vec::new();
    let challenge = find(challenge, "ChallengeGenerals", "")?;
    for block in challenge.lines.split(|line| line.depth == Some(0)) {
        let field = |key: &str| {
            block
                .iter()
                .find(|line| line.tokens.first().is_some_and(|token| token == key))
                .and_then(|line| line.tokens.get(1))
                .map(String::as_str)
        };
        if let Some(name) = field("PlayerTemplate") {
            personas.push(GeneralPersona {
                player_template: name.into(),
                starts_enabled: boolean(field("StartsEnabled"))?,
            });
        }
    }
    let identities = [
        Faction::Usa,
        Faction::China,
        Faction::Gla,
        Faction::UsaAirForce,
        Faction::UsaLaser,
        Faction::UsaSuperweapon,
        Faction::ChinaTank,
        Faction::ChinaInfantry,
        Faction::ChinaNuke,
        Faction::GlaToxin,
        Faction::GlaDemolition,
        Faction::GlaStealth,
    ];
    let mut choices = Vec::new();
    let mut random_factions = Vec::new();
    for (player, eligibility) in players
        .iter()
        .zip(skirmish_eligibility(&players, &personas, false))
    {
        // GameLogic's random pool applies the same exclusions without GUIUtil's
        // seen-side set. Repeated source sides therefore retain their weight.
        if skirmish_eligibility(std::slice::from_ref(player), &personas, false)[0]
            != Eligibility::Selectable
        {
            continue;
        }
        let faction = identities
            .iter()
            .copied()
            .find(|faction| faction.player_template() == player.name)
            .ok_or_else(|| {
                format!(
                    "selectable PlayerTemplate has no faction identity: {}",
                    player.name
                )
            })?;
        random_factions.push(faction);
        if eligibility != Eligibility::Selectable {
            continue;
        }
        choices.push(FactionChoice {
            faction,
            label: translate(labels, &format!("SIDE:{}", player.side))?,
            tooltip: optional_value(
                &find(templates, "PlayerTemplate", &player.name)?.lines,
                "ArmyTooltip",
            )?
            .map(|tag| super::tooltips::fetch(labels, tag))
            .unwrap_or_default(),
        });
    }
    Ok((choices, random_factions))
}

fn boolean(value: Option<&str>) -> Result<bool, Box<dyn Error>> {
    match value {
        None => Ok(false),
        Some(value) if value.eq_ignore_ascii_case("Yes") => Ok(true),
        Some(value) if value.eq_ignore_ascii_case("No") => Ok(false),
        _ => Err("invalid faction eligibility boolean".into()),
    }
}

pub(super) fn display_limits(
    assets: &VirtualAssets,
) -> Result<BTreeMap<usize, usize>, Box<dyn Error>> {
    let asset = assets.read("window/menus/skirmishgameoptionsmenu.wnd")?;
    let mut limits = BTreeMap::new();
    for block in std::str::from_utf8(&asset.bytes)?
        .split("WINDOWTYPE = ")
        .skip(1)
    {
        let name = results::property(block, "NAME")?.trim_matches('"');
        let Some(slot) = name.strip_prefix("SkirmishGameOptionsMenu.wnd:ComboBoxPlayerTemplate")
        else {
            continue;
        };
        let slot = slot.parse()?;
        let data = results::property(block, "COMBOBOXDATA")?;
        let count: usize = data
            .split_once("MAXDISPLAY:")
            .ok_or("faction combo MAXDISPLAY missing")?
            .1
            .split(',')
            .next()
            .ok_or("faction combo MAXDISPLAY empty")?
            .trim()
            .parse()?;
        if count == 0 || limits.insert(slot, count).is_some() {
            return Err("invalid or duplicate faction combo display count".into());
        }
    }
    Ok(limits)
}

#[cfg(test)]
mod tests;
