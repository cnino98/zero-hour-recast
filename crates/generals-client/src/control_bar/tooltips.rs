//! Native Mouse.INI tooltip timing/style and authored menu tooltip text.
use super::{find, results, value, window_area};
use bevy::prelude::*;
use generals_assets::{
    content::{self, ContentLine},
    virtual_assets::VirtualAssets,
};
use std::{collections::BTreeMap, error::Error, time::Duration};

pub struct WindowTip {
    pub name: String,
    pub area: Rect,
    pub text: String,
    pub delay: Option<Duration>,
}

pub struct Data {
    pub ready_font: Option<Font>,
    pub handle: Handle<Font>,
    pub metrics: crate::render::fonts::Metrics,
    pub points: f32,
    pub delay: Duration,
    pub fill: Duration,
    pub width: f32,
    pub text: Color,
    pub shadow: Color,
    pub highlight: Color,
    pub border: Color,
    pub background: Color,
    pub windows: Vec<WindowTip>,
}

pub fn load(
    assets: &VirtualAssets,
    labels: &BTreeMap<String, String>,
) -> Result<Data, Box<dyn Error>> {
    let source = content::scan(assets.read("data/ini/mouse.ini")?)?;
    let lines = &find(&source, "Mouse", "")?.lines;
    let language = content::scan(assets.read("data/english/language.ini")?)?;
    let language = find(&language, "Language", "")?;
    let override_font = language.lines.iter().find(|line| {
        line.tokens
            .first()
            .is_some_and(|key| key == "TooltipFontName")
    });
    let (family, points, bold) =
        if let Some(line) = override_font.filter(|line| line.tokens.len() >= 4) {
            let end = line.tokens.len();
            (
                line.tokens[1..end - 2]
                    .join(" ")
                    .trim_matches('"')
                    .to_owned(),
                line.tokens[end - 2].parse()?,
                line.tokens[end - 1].eq_ignore_ascii_case("yes"),
            )
        } else {
            (
                value(lines, 0, "TooltipFontName")?.to_owned(),
                value(lines, 0, "TooltipFontSize")?.parse()?,
                value(lines, 0, "TooltipFontIsBold")?.eq_ignore_ascii_case("yes"),
            )
        };
    let font = crate::render::fonts::load(&family, bold)?;
    Ok(Data {
        metrics: crate::render::fonts::Metrics::read(&font)?,
        ready_font: Some(font),
        handle: Handle::default(),
        points,
        delay: Duration::from_millis(value(lines, 0, "TooltipDelayTime")?.parse()?),
        fill: Duration::from_millis(value(lines, 0, "TooltipFillTime")?.parse()?),
        width: value(lines, 0, "TooltipWidth")?
            .trim_end_matches('%')
            .parse::<f32>()?
            / 100.0,
        text: color(lines, "TooltipTextColor")?,
        shadow: color(lines, "TooltipShadowColor")?,
        highlight: color(lines, "TooltipHighlightColor")?,
        border: color(lines, "TooltipBorderColor")?,
        background: color(lines, "TooltipBackgroundColor")?,
        windows: window_tips(assets, labels)?,
    })
}

fn color(lines: &[ContentLine], key: &str) -> Result<Color, Box<dyn Error>> {
    let line = lines
        .iter()
        .find(|line| line.tokens.first().is_some_and(|token| token == key))
        .ok_or("missing mouse tooltip color")?;
    rgba(line)
}

pub(super) fn hotkey_color(lines: &[ContentLine]) -> Result<Color, Box<dyn Error>> {
    // GlobalData constructs the yellow hotkey overlay before applying GameData.ini.
    crate::skirmish_data::field(lines, 0, "HotKeyTextColor")
        .map_or_else(|| Ok(Color::srgb_u8(255, 255, 0)), rgba)
}

fn rgba(line: &ContentLine) -> Result<Color, Box<dyn Error>> {
    let parts = line.tokens[1..]
        .iter()
        .flat_map(|token| token.split(':'))
        .filter(|part| !part.is_empty());
    let channel = |key: &str| -> Result<u8, Box<dyn Error>> {
        let mut tokens = parts.clone();
        if tokens.any(|name| name.eq_ignore_ascii_case(key)) {
            Ok(tokens.next().ok_or("missing UI color value")?.parse()?)
        } else if key == "A" {
            Ok(255) // INI::parseColorInt permits an omitted alpha.
        } else {
            Err(format!("missing UI color channel {key}").into())
        }
    };
    Ok(Color::srgba_u8(
        channel("R")?,
        channel("G")?,
        channel("B")?,
        channel("A")?,
    ))
}

fn window_tips(
    assets: &VirtualAssets,
    labels: &BTreeMap<String, String>,
) -> Result<Vec<WindowTip>, Box<dyn Error>> {
    let mut windows = Vec::new();
    for file in [
        "mainmenu",
        "skirmishgameoptionsmenu",
        "skirmishmapselectmenu",
        "optionsmenu",
    ] {
        let asset = assets.read(&format!("window/menus/{file}.wnd"))?;
        for block in std::str::from_utf8(&asset.bytes)?
            .split("WINDOWTYPE = ")
            .skip(1)
        {
            let Ok(tag) = results::property(block, "TOOLTIPTEXT") else {
                continue;
            };
            let tag = results::quoted(tag)?;
            if tag.is_empty() || tag == "[None]" {
                continue;
            }
            let delay: i64 = results::property(block, "TOOLTIPDELAY")?.trim().parse()?;
            windows.push(WindowTip {
                name: results::quoted(results::property(block, "NAME")?)?.to_owned(),
                area: window_area(block)?,
                text: fetch(labels, tag),
                delay: u64::try_from(delay).ok().map(Duration::from_millis),
            });
        }
    }
    Ok(windows)
}

/// `GameText::fetch` returns a diagnostic display string for an absent label.
pub fn fetch(labels: &BTreeMap<String, String>, tag: &str) -> String {
    labels
        .get(&tag.to_ascii_lowercase())
        .cloned()
        .unwrap_or_else(|| format!("MISSING: '{tag}'"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn command_hotkey_color_uses_global_default_or_mounted_rgba() {
        let mounted = content::scan(generals_assets::virtual_assets::Asset {
            path: "gamedata.ini".into(),
            origin: "test".into(),
            bytes: b"GameData\n HotKeyTextColor = R:20 G:40 B:60 A:80\nEnd\n".to_vec(),
        })
        .unwrap();
        assert_eq!(hotkey_color(&[]).unwrap(), Color::srgb_u8(255, 255, 0));
        assert_eq!(
            hotkey_color(&mounted.declarations[0].lines).unwrap(),
            Color::srgba_u8(20, 40, 60, 80)
        );
    }

    #[test]
    fn absent_optional_wnd_tooltip_matches_native_fetch_without_failing_menu_load() {
        assert_eq!(
            fetch(&BTreeMap::new(), "GUI:LanguageFilter"),
            "MISSING: 'GUI:LanguageFilter'"
        );
        let labels = BTreeMap::from([("tooltip:sample".into(), "Cash & carry".into())]);
        assert_eq!(fetch(&labels, "TOOLTIP:Sample"), "Cash & carry");
    }
    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/control_bar/tooltips/installed.rs"
    ));
}
