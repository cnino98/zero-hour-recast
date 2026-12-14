//! `SidesList::prepareForMP_or_Skirmish` selects a single source of AI scripts and teams.
use super::{dict_text, text};
use generals_assets::{
    content::ContentFile,
    scripts::{MapScripts, ScriptBundle, ScriptList, ScriptPlayer},
    virtual_assets::VirtualAssets,
};
use std::error::Error;

pub(super) fn load(
    assets: &VirtualAssets,
    metadata: &mut MapScripts,
) -> Result<ScriptBundle, Box<dyn Error>> {
    let has_templates = metadata
        .sides
        .iter()
        .zip(&metadata.script_lists)
        .any(|(side, list)| {
            dict_text(&side.properties, "playerFaction") != "FactionCivilian"
                && !(list.scripts.is_empty() && list.groups.is_empty())
        });
    // Stock SCB lists replace only identically named map-side lists. The
    // map still supplies the faction and the order used by Player::initFromDict.
    let (teams, mut stock) = if has_templates {
        (metadata.teams.clone(), std::collections::BTreeMap::new())
    } else {
        let stock = ScriptBundle::parse(&assets.read("data/scripts/skirmishscripts.scb")?.bytes)?;
        (
            stock.teams,
            stock
                .players
                .into_iter()
                .map(|p| p.name)
                .zip(stock.lists)
                .collect(),
        )
    };
    let mut players = Vec::new();
    let mut lists = Vec::new();
    for (index, side) in metadata.sides.iter().enumerate() {
        // Live civilian callbacks are installed separately in the map world.
        // The neutral list can select the map profile without matching any army.
        let name = dict_text(&side.properties, "playerName");
        if name.is_empty() || dict_text(&side.properties, "playerFaction") == "FactionCivilian" {
            continue;
        }
        players.push(ScriptPlayer {
            name: name.to_owned(),
            properties: side.properties.clone(),
        });
        let empty = ScriptList {
            scripts: Vec::new(),
            groups: Vec::new(),
        };
        lists.push(if let Some(list) = stock.remove(name) {
            list
        } else if let Some(list) = metadata.script_lists.get_mut(index) {
            std::mem::replace(list, empty)
        } else {
            empty
        });
    }
    Ok(ScriptBundle {
        players,
        lists,
        teams,
        unparsed_chunks: Vec::new(),
    })
}

pub(super) fn player(
    bundle: &ScriptBundle,
    templates: &ContentFile,
    side: &str,
) -> Result<usize, Box<dyn Error>> {
    for (index, player) in bundle.players.iter().enumerate() {
        let template_name = dict_text(&player.properties, "playerFaction");
        if let Some(template) = templates
            .declarations
            .iter()
            .find(|d| d.kind == "PlayerTemplate" && d.name == template_name)
            && text(&template.lines, 0, "Side")? == side
        {
            return Ok(index);
        }
    }
    Err(format!("Missing skirmish script template for {side}").into())
}
