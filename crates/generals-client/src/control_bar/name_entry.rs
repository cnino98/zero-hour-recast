//! Original skirmish name gadget properties.
use super::results;
use bevy::prelude::*;
use generals_assets::virtual_assets::VirtualAssets;
use std::{collections::BTreeMap, error::Error};

pub struct Entry {
    pub window: results::Window,
    pub max_length: usize,
    pub hilite: Color,
    pub hilite_border: Color,
}

#[derive(Clone, Copy)]
pub struct Style {
    pub capacity: usize,
    pub hilite: Color,
    pub hilite_border: Color,
}
impl Style {
    pub(super) fn read(block: &str) -> Result<Self, Box<dyn Error>> {
        let colors = results::property(block, "TEXTCOLOR")?;
        Ok(Self {
            capacity: capacity(block)?,
            hilite: results::color(colors, "HILITE:")?,
            hilite_border: results::color(colors, "HILITEBORDER:")?,
        })
    }
}

pub(super) fn load(
    assets: &VirtualAssets,
    labels: &BTreeMap<String, String>,
) -> Result<Entry, Box<dyn Error>> {
    let bytes = assets.read("window/menus/skirmishgameoptionsmenu.wnd")?;
    let source = std::str::from_utf8(&bytes.bytes)?;
    let block = source
        .split("WINDOWTYPE = ")
        .find(|block| block.contains("NAME = \"SkirmishGameOptionsMenu.wnd:TextEntryPlayerName\";"))
        .ok_or("missing native name entry")?;
    let style = Style::read(block)?;
    Ok(Entry {
        window: results::window(block, labels)?,
        max_length: style.capacity,
        hilite: style.hilite,
        hilite_border: style.hilite_border,
    })
}

pub(super) fn capacity(block: &str) -> Result<usize, Box<dyn Error>> {
    let max_length = results::property(block, "TEXTENTRYDATA")?
        .strip_prefix("MAXLEN: ")
        .and_then(|value| value.split_once(','))
        .ok_or("missing name entry maximum")?
        .0
        .trim()
        .parse()?;
    if max_length == 0 {
        return Err("empty name entry capacity".into());
    }
    Ok(max_length)
}
