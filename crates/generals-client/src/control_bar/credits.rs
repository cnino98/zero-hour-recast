//! `CreditsManager` appends localized lines and pairs successive COLUMN entries.
use super::{
    find,
    font_data::{Data as Fonts, WindowFont},
};
use bevy::prelude::Color;
use generals_assets::{content, virtual_assets::VirtualAssets};
use std::{collections::BTreeMap, error::Error};

pub struct Line {
    pub face: usize,
    pub text: String,
    pub second: Option<String>,
    pub column: bool,
}
pub struct Data {
    pub fonts: [WindowFont; 3],
    pub colors: [Color; 3],
    pub rate: i32,
    pub frames: u32,
    pub down: bool,
    pub lines: Vec<Line>,
}
impl Data {
    pub fn load(
        assets: &VirtualAssets,
        labels: &BTreeMap<String, String>,
        fonts: &mut Fonts,
    ) -> Result<Self, Box<dyn Error>> {
        let language = content::scan(assets.read("data/english/language.ini")?)?;
        let settings = find(&language, "Language", "")?;
        let mut load = |key| -> Result<_, Box<dyn Error>> {
            let line = settings
                .lines
                .iter()
                .find(|line| line.tokens.first().is_some_and(|k| k == key))
                .ok_or_else(|| format!("missing {key}"))?;
            let parts = line
                .tokens
                .get(1..)
                .filter(|v| v.len() >= 3)
                .ok_or("invalid credits language font")?;
            let (family, styles) = parts.split_at(parts.len() - 2);
            fonts.display_font(
                family.join(" "),
                styles[0].parse()?,
                styles[1].eq_ignore_ascii_case("yes"),
            )
        };
        let mut data = Self {
            fonts: [
                load("CreditsTitleFont")?,
                load("CreditsMinorTitleFont")?,
                load("CreditsNormalFont")?,
            ],
            colors: [Color::WHITE; 3],
            rate: 1,
            frames: 1,
            down: true,
            lines: Vec::new(),
        };
        let mut files = vec!["data/ini/credits.ini".to_owned()];
        let mut extra = assets.list("data/ini/credits/")?;
        extra.retain(|path| {
            path.rsplit_once('.')
                .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("ini"))
        });
        extra.sort();
        files.extend(extra);
        for path in files {
            let parsed = content::scan(assets.read(&path)?)?;
            data.append(find(&parsed, "Credits", "")?, labels)?;
        }
        Ok(data)
    }
    fn append(
        &mut self,
        entry: &content::Declaration,
        labels: &BTreeMap<String, String>,
    ) -> Result<(), Box<dyn Error>> {
        let mut face = 2;
        let mut column = false;
        for line in &entry.lines {
            let Some(key) = line.tokens.first() else {
                continue;
            };
            let value = line.tokens.get(1).map_or("", String::as_str);
            match key.as_str() {
                "ScrollRate" => self.rate = value.parse::<i32>()?.max(1),
                "ScrollRateEveryFrames" => self.frames = value.parse::<u32>()?.max(1),
                "ScrollDown" => self.down = value.eq_ignore_ascii_case("yes"),
                "TitleColor" | "MinorTitleColor" | "NormalColor" => {
                    let rgba = line.tokens[1..]
                        .iter()
                        .map(|s| {
                            s.split_once(':')
                                .ok_or("missing credits color channel")
                                .and_then(|(_, v)| {
                                    v.parse::<u8>().map_err(|_| "invalid credits color")
                                })
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    let [r, g, b, a] = rgba.as_slice() else {
                        return Err("invalid credits color".into());
                    };
                    let slot = match key.as_str() {
                        "TitleColor" => 0,
                        "MinorTitleColor" => 1,
                        _ => 2,
                    };
                    self.colors[slot] = Color::srgba_u8(*r, *g, *b, *a);
                }
                "Style" => {
                    face = match value.to_ascii_uppercase().as_str() {
                        "TITLE" => 0,
                        "MINORTITLE" => 1,
                        "NORMAL" | "COLUMN" => 2,
                        _ => return Err(format!("unknown credits style {value}").into()),
                    };
                    column = value.eq_ignore_ascii_case("COLUMN");
                }
                "Blank" => self.lines.push(Line {
                    face: 2,
                    text: String::new(),
                    second: None,
                    column: false,
                }),
                "Text" => {
                    let value = line.tokens[1..].join(" ").trim_matches('"').to_owned();
                    let text = if value == "<BLANK>" {
                        String::new()
                    } else if value.contains(':') {
                        labels
                            .get(&value.to_ascii_lowercase())
                            .cloned()
                            .unwrap_or(value)
                    } else {
                        value
                    };
                    if column
                        && let Some(last) = self
                            .lines
                            .last_mut()
                            .filter(|last| last.column && last.second.is_none())
                    {
                        last.second = Some(text);
                    } else {
                        self.lines.push(Line {
                            face,
                            text,
                            second: None,
                            column,
                        });
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}
