//! Original `OptionsMenu` WND controls represented by the local renderer/input.
use super::window_rects;
use bevy::prelude::Rect;
use generals_assets::virtual_assets::VirtualAssets;
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
};

pub struct Label {
    pub area: Rect,
    pub text: String,
    pub name: String,
    pub font_tag: Option<String>,
}

pub struct Data {
    pub windows: BTreeMap<String, Rect>,
    pub background: Rect,
    pub confirmation: BTreeMap<String, Rect>,
    pub labels: Vec<Label>,
    pub graphics: Graphics,
    images: BTreeSet<String>,
}

pub struct Graphics {
    pub labels: BTreeMap<String, String>,
    /// Mounted local-settings chrome; the flag keeps outer title/rule in Custom.
    pub chrome: Vec<(String, super::results::Window, bool)>,
    pub windows: Vec<(String, super::results::Window, bool)>,
    pub checks: BTreeMap<String, super::results::Window>,
    pub sliders: BTreeMap<String, [i32; 2]>,
    pub max_display: BTreeMap<String, usize>,
    pub hidden_combos: BTreeSet<String>,
}

impl Data {
    pub fn load(
        assets: &VirtualAssets,
        labels: &BTreeMap<String, String>,
    ) -> Result<Self, Box<dyn Error>> {
        let asset = assets.read("window/menus/optionsmenu.wnd")?;
        let source = std::str::from_utf8(&asset.bytes)?;
        let windows = window_rects(&asset.bytes)?;
        let confirmation = window_rects(&assets.read("window/menus/messagebox.wnd")?.bytes)?;
        let root = source
            .split("WINDOWTYPE = ")
            .nth(1)
            .ok_or("options layout has no outer window")?;
        let background = super::window_area(root)?;
        let mut text = Vec::new();
        let mut images = BTreeSet::new();
        let mut graphics = Graphics {
            labels: BTreeMap::new(),
            chrome: Vec::new(),
            windows: Vec::new(),
            checks: BTreeMap::new(),
            sliders: BTreeMap::new(),
            max_display: BTreeMap::new(),
            hidden_combos: BTreeSet::new(),
        };
        let mut advanced = false;
        for block in source.split("WINDOWTYPE = ").skip(1) {
            let name = block
                .split_once("NAME = \"")
                .and_then(|(_, value)| value.split_once('"'))
                .map(|(name, _)| name)
                .ok_or("options window has no name")?;
            advanced |= name == "OptionsMenu.wnd:WinAdvancedDisplayOptions";
            read_graphics(block, name, advanced, labels, &mut graphics, &mut images)?;
            if matches!(
                name,
                "OptionsMenu.wnd:SliderMusicVolume"
                    | "OptionsMenu.wnd:SliderSFXVolume"
                    | "OptionsMenu.wnd:SliderVoiceVolume"
                    | "OptionsMenu.wnd:SliderScrollSpeed"
                    | "OptionsMenu.wnd:SliderGamma"
                    | "OptionsMenu.wnd:ComboBoxResolution"
                    | "OptionsMenu.wnd:CheckAlternateMouse"
                    | "OptionsMenu.wnd:Retaliation"
                    | "OptionsMenu.wnd:CheckDoubleClickAttackMove"
            ) {
                images.extend(
                    block
                        .split("IMAGE: ")
                        .skip(1)
                        .filter_map(|value| value.split_once(',').map(|(image, _)| image.trim()))
                        .filter(|&image| image != "NoImage")
                        .map(str::to_owned),
                );
            }
            if !advanced
                && block
                    .lines()
                    .any(|line| line.trim() == r#"TEXT = "GUI:AntiAliasing";"#)
                && !super::results::property(block, "STATUS")?
                    .split('+')
                    .any(|flag| flag == "HIDDEN")
            {
                text.push(Label {
                    area: super::window_area(block)?,
                    text: super::tooltips::fetch(labels, "GUI:AntiAliasing"),
                    name: name.to_owned(),
                    font_tag: Some("GUI:AntiAliasing".into()),
                });
            }
            if !matches!(
                name,
                "OptionsMenu.wnd:MusicVolumeLabel"
                    | "OptionsMenu.wnd:SFXVolumeLabel"
                    | "OptionsMenu.wnd:VoiceVolumeLabel"
                    | "OptionsMenu.wnd:ScrollSpeedLabel"
                    | "OptionsMenu.wnd:GammaLabel"
                    | "OptionsMenu.wnd:ResolutionLabel"
                    | "OptionsMenu.wnd:DetailLabel"
            ) {
                continue;
            }
            let tag = block
                .split_once("TEXT = \"")
                .and_then(|(_, value)| value.split_once('"'))
                .map(|(tag, _)| tag)
                .ok_or("options label has no text")?;
            text.push(Label {
                area: windows[name],
                text: labels
                    .get(&tag.to_ascii_lowercase())
                    .ok_or_else(|| format!("missing options label {tag}"))?
                    .clone(),
                name: name.to_owned(),
                font_tag: None,
            });
        }
        Ok(Self {
            windows,
            confirmation,
            background,
            labels: text,
            graphics,
            images,
        })
    }

    pub fn area(&self, name: &str) -> Rect {
        self.windows[&format!("OptionsMenu.wnd:{name}")]
    }

    pub fn images(&self) -> impl Iterator<Item = &str> {
        self.images.iter().map(String::as_str)
    }
}

fn read_graphics(
    block: &str,
    name: &str,
    advanced: bool,
    labels: &BTreeMap<String, String>,
    graphics: &mut Graphics,
    images: &mut BTreeSet<String>,
) -> Result<(), Box<dyn Error>> {
    let short = name.split_once(':').map_or(name, |(_, short)| short);
    let tag = block.lines().map(str::trim).find_map(|line| {
        line.strip_prefix("TEXT = ")
            .and_then(|value| value.split('"').nth(1))
    });
    if !advanced {
        read_chrome(block, short, tag, labels, graphics)?;
    }
    if advanced || matches!(short, "ComboBoxDetail" | "ComboBoxAntiAliasing") {
        images.extend(
            block
                .split("IMAGE: ")
                .skip(1)
                .filter_map(|value| value.split_once(',').map(|(image, _)| image.trim()))
                .filter(|&image| image != "NoImage")
                .map(str::to_owned),
        );
    }
    if advanced && (block.starts_with("USER;") || block.starts_with("STATICTEXT;")) {
        let tag = block
            .lines()
            .map(str::trim)
            .find_map(|line| line.strip_prefix("TEXT = "))
            .and_then(|value| value.split('"').nth(1))
            .unwrap_or("");
        graphics.windows.push((
            tag.to_owned(),
            super::results::window(block, labels)?,
            // W3DGameWinDefaultDraw always reserves its one-pixel border;
            // USER windows do not require WIN_STATUS_BORDER to draw it.
            block.starts_with("USER;"),
        ));
    }
    if advanced && block.starts_with("CHECKBOX;") {
        graphics
            .checks
            .insert(short.to_owned(), super::results::window(block, labels)?);
    }
    if matches!(
        short,
        "ComboBoxResolution" | "ComboBoxDetail" | "ComboBoxAntiAliasing"
    ) {
        if super::results::property(block, "STATUS")?
            .split('+')
            .any(|flag| flag == "HIDDEN")
        {
            graphics.hidden_combos.insert(short.to_owned());
        }
        let config = super::results::property(block, "COMBOBOXDATA")?;
        let maximum = config
            .split_once("MAXDISPLAY:")
            .ok_or("combo lacks source MAXDISPLAY")?
            .1
            .split(',')
            .next()
            .ok_or("combo MAXDISPLAY value")?
            .trim()
            .parse::<usize>()?;
        // Pinned OptionsMenuInit overrides retail Detail MAXDISPLAY under ENABLE_GUI_HACKS=1.
        graphics.max_display.insert(
            short.to_owned(),
            if short == "ComboBoxDetail" {
                4
            } else {
                maximum
            },
        );
    }
    if matches!(short, "LowResSlider" | "ParticleCapSlider") {
        let bounds = super::results::property(block, "SLIDERDATA")?;
        let number = |key| -> Result<i32, Box<dyn Error>> {
            Ok(bounds
                .split_once(key)
                .ok_or("graphics slider lacks native bound")?
                .1
                .split(',')
                .next()
                .ok_or("graphics slider bound")?
                .trim()
                .parse()?)
        };
        graphics.sliders.insert(
            short.to_owned(),
            [number("MINVALUE:")?, number("MAXVALUE:")?],
        );
    }
    if let Some(label) = block.lines().map(str::trim).find_map(|line| {
        line.strip_prefix("TEXT = ")
            .and_then(|s| s.split('"').nth(1))
    }) {
        let short = name.split_once(':').map_or(name, |(_, short)| short);
        graphics.labels.insert(
            short.to_owned(),
            labels
                .get(&label.to_ascii_lowercase())
                .cloned()
                .unwrap_or_else(|| format!("MISSING: '{label}'")),
        );
    }
    Ok(())
}

fn read_chrome(
    block: &str,
    short: &str,
    tag: Option<&str>,
    labels: &BTreeMap<String, String>,
    graphics: &mut Graphics,
) -> Result<(), Box<dyn Error>> {
    if (block.starts_with("USER;")
        && matches!(
            short,
            "VideoParent" | "ScrollParent" | "AudioParent" | "Line" | "Line1" | "Line2" | "Line3"
        ))
        || (block.starts_with("STATICTEXT;")
            && matches!(
                tag,
                Some(
                    "GUI:Options"
                        | "GUI:DisplayOptions"
                        | "GUI:AudioOptions"
                        | "GUI:ControlOptions"
                )
            ))
    {
        graphics.chrome.push((
            tag.unwrap_or(short).to_owned(),
            super::results::window(block, labels)?,
            short == "Line" || tag == Some("GUI:Options"),
        ));
    }
    Ok(())
}
