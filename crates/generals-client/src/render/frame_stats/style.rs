//! Pinned `InGameUI` constructor and its INI field table.
use crate::skirmish_data::{definition, field, scalar, source_real};
use bevy::prelude::*;
use generals_assets::{
    content::{self, ContentLine},
    virtual_assets::VirtualAssets,
};
use std::{error::Error, time::Duration};

pub(super) const ANCHOR: Vec2 = Vec2::new(3.0, -1.0);
pub(super) const GAP: f32 = 6.0;

pub(super) struct DisplayString {
    pub family: String,
    pub bold: bool,
    pub position: Vec2,
    pub color: Color,
    pub shadow: Color,
}

pub struct Style {
    pub allow_player_income: bool,
    pub(super) configured_limit: u32,
    pub(super) fps: DisplayString,
    pub(super) system: DisplayString,
    pub(super) game: DisplayString,
    pub(super) players: DisplayString,
    pub(super) limit_color: Color,
    pub(super) label_color: Color,
    pub(super) player_background: Color,
    pub(super) refresh: Duration,
}

impl Style {
    pub fn load(assets: &VirtualAssets) -> Result<Self, Box<dyn Error>> {
        let file = [content::scan(assets.read("data/ini/ingameui.ini")?)?];
        let lines = &definition(&file, "InGameUI", "")?.lines;
        let number = |name, default| -> Result<u32, Box<dyn Error>> {
            field(lines, 0, name).map_or(Ok(default), |line| Ok(scalar(line)?.parse()?))
        };
        let game = [content::scan(assets.read("data/ini/gamedata.ini")?)?];
        let game = definition(&game, "GameData", "")?;
        Ok(Self {
            allow_player_income: field(&game.lines, 0, "AllowMoneyPerMinuteForPlayer")
                .map(scalar)
                .transpose()?
                .map(|value| match value.to_ascii_lowercase().as_str() {
                    "yes" | "true" | "1" => Ok(true),
                    "no" | "false" | "0" => Ok(false),
                    _ => Err(format!("invalid AllowMoneyPerMinuteForPlayer {value}")),
                })
                .transpose()?
                .unwrap_or(false),
            configured_limit: crate::skirmish_data::unsigned(
                &game.lines,
                0,
                "FramesPerSecondLimit",
            )?,
            fps: display(lines, "RenderFps", ANCHOR, "RenderFpsColor", [255, 255, 0])?,
            system: display(lines, "SystemTime", ANCHOR, "SystemTimeColor", [255; 3])?,
            game: display(lines, "GameTime", ANCHOR, "GameTimeColor", [255; 3])?,
            players: display(
                lines,
                "PlayerInfoList",
                Vec2::new(0.0, 0.5),
                "PlayerInfoListValueColor",
                [253, 251, 251],
            )?,
            limit_color: color(lines, "RenderFpsLimitColor", [119; 3])?,
            label_color: color(lines, "PlayerInfoListLabelColor", [125, 124, 122])?,
            player_background: Color::srgba_u8(
                0,
                0,
                0,
                u8::try_from(number("PlayerInfoListBackgroundAlpha", 170)?)?,
            ),
            refresh: Duration::from_millis(u64::from(number("RenderFpsRefreshMs", 1000)?)),
        })
    }
}

fn component<'a>(line: &'a ContentLine, prefix: &str) -> Option<&'a str> {
    line.tokens.iter().find_map(|s| s.strip_prefix(prefix))
}

fn color(lines: &[ContentLine], key: &str, rgb: [u8; 3]) -> Result<Color, Box<dyn Error>> {
    let Some(line) = field(lines, 0, key) else {
        return Ok(Color::srgb_u8(rgb[0], rgb[1], rgb[2]));
    };
    let channel = |prefix| -> Result<u8, Box<dyn Error>> {
        Ok(component(line, prefix)
            .ok_or_else(|| format!("missing {prefix} in {key}"))?
            .parse()?)
    };
    Ok(Color::srgba_u8(
        channel("R:")?,
        channel("G:")?,
        channel("B:")?,
        component(line, "A:")
            .map(str::parse)
            .transpose()?
            .unwrap_or(255),
    ))
}

fn display(
    lines: &[ContentLine],
    prefix: &str,
    anchor: Vec2,
    color_key: &str,
    rgb: [u8; 3],
) -> Result<DisplayString, Box<dyn Error>> {
    let get = |suffix| field(lines, 0, &format!("{prefix}{suffix}"));
    let position = if let Some(line) = get("Position") {
        Vec2::new(
            source_real(component(line, "X:").ok_or("missing HUD X")?)?,
            source_real(component(line, "Y:").ok_or("missing HUD Y")?)?,
        )
    } else {
        anchor
    };
    let family = get("Font").map_or_else(
        || "Tahoma".to_owned(),
        |line| line.tokens[1..].join(" ").trim_matches('"').to_owned(),
    );
    let bold = match get("Bold").map(scalar).transpose()? {
        Some(s) if s.eq_ignore_ascii_case("no") || s.eq_ignore_ascii_case("false") => false,
        Some(s) if !s.eq_ignore_ascii_case("yes") && !s.eq_ignore_ascii_case("true") => {
            return Err(format!("invalid {prefix}Bold").into());
        }
        _ => true,
    };
    Ok(DisplayString {
        family,
        bold,
        position,
        color: color(lines, color_key, rgb)?,
        shadow: color(lines, &format!("{prefix}DropColor"), [0; 3])?,
    })
}

pub fn income(amount: u32) -> String {
    if amount >= 10_000 {
        format!("{}k", amount / 1000)
    } else if amount >= 1000 {
        ((amount / 100) * 100).to_string()
    } else {
        ((amount / 10) * 10).to_string()
    }
}

pub fn money_label(
    data: &crate::control_bar::UiData,
    cash: u32,
    cash_per_minute: Option<u32>,
) -> String {
    cash_per_minute.map_or_else(
        || {
            data.label("GUI:ControlBarMoneyDisplay")
                .replace("%d", &cash.to_string())
                .replace("%u", &cash.to_string())
        },
        |rate| {
            let amount = if cash >= 100_000 {
                format!("{}k", cash / 1_000)
            } else {
                cash.to_string()
            };
            data.labels
                .get("gui:controlbarmoneydisplayincome")
                .map_or("$ %ls +%ls/min", String::as_str)
                .replacen("%ls", &amount, 1)
                .replacen("%ls", &income(rate), 1)
        },
    )
}
#[cfg(test)]
mod tests {
    use super::income;
    #[test]
    fn observer_income_matches_display_thresholds() {
        for (value, label) in [
            (0, "0"),
            (19, "10"),
            (999, "990"),
            (1000, "1000"),
            (2399, "2300"),
            (9999, "9900"),
            (10999, "10k"),
        ] {
            assert_eq!(income(value), label);
        }
    }
}
