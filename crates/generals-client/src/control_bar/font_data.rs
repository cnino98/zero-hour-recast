//! Installed WND font descriptors, including `HeaderTemplate` overrides.
use super::{find, results, value};
use bevy::prelude::*;
use generals_assets::{content, virtual_assets::VirtualAssets};
use std::{collections::BTreeMap, error::Error, path::Path};

/// Authored RGBA bytes: enabled, highlighted and disabled foreground/drop colors.
pub type ButtonTextPalette = [[[u8; 4]; 2]; 3];

#[derive(Component, Clone, Copy)]
pub struct WindowFont {
    pub points: f32,
    face: usize,
    adjusted: bool,
    pub static_centered: Option<bool>,
    pub static_wrap_centered: bool,
    pub static_draw: Option<StaticDrawStates>,
    /// Authored RGBA bytes for enabled, highlighted and disabled foreground/drop colors.
    pub button_text: Option<ButtonTextPalette>,
}

#[derive(Clone, Copy)]
pub struct StaticDrawStates {
    pub enabled: StaticDraw,
    pub disabled: StaticDraw,
    pub initially_enabled: bool,
}

impl StaticDrawStates {
    pub fn colors(self, enabled: Option<bool>) -> StaticDraw {
        if enabled.unwrap_or(self.initially_enabled) {
            self.enabled
        } else {
            self.disabled
        }
    }
}

#[derive(Clone, Copy)]
pub struct StaticDraw {
    pub background: Color,
    pub border: Color,
    pub text: Color,
    pub text_border: Color,
}

struct Face {
    family: String,
    bold: bool,
    metrics: crate::render::fonts::Metrics,
    loaded: Option<Font>,
    handle: Handle<Font>,
}

pub struct Data {
    pub policy: crate::render::fonts::Policy,
    pub hard_wrap: bool,
    windows: BTreeMap<String, WindowFont>,
    command_popup_hotkey_face: usize,
    faces: Vec<Face>,
    labels: BTreeMap<(String, String), WindowFont>,
}

struct Authored {
    family: String,
    points: f32,
    bold: bool,
    adjusted: bool,
}

impl Data {
    pub(super) fn load(assets: &VirtualAssets, options: &Path) -> Result<Self, Box<dyn Error>> {
        let language = content::scan(assets.read("data/english/language.ini")?)?;
        let language = find(&language, "Language", "")?;
        let options = match std::fs::read_to_string(options) {
            Ok(source) => source,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(error.into()),
        };
        let templates = content::scan(assets.read("data/english/headertemplate.ini")?)?;
        let headers = headers(&templates)?;
        let mut data = Self {
            policy: crate::render::fonts::Policy::parse(&language.lines, &options)?,
            hard_wrap: hard_wrap(&language.lines)?,
            windows: BTreeMap::new(),
            command_popup_hotkey_face: 0,
            faces: Vec::new(),
            labels: BTreeMap::new(),
        };
        for path in super::MENU_WINDOW_FILES.iter().copied().chain([
            "window/menus/optionsmenu.wnd",
            "window/menus/multiplayerloadscreen.wnd",
            "window/menus/scorescreen.wnd",
            "window/menus/victorious.wnd",
            "window/menus/defeat.wnd",
            "window/menus/localdefeat.wnd",
            "window/menus/observerquit.wnd",
            "window/replaycontrol.wnd",
        ]) {
            let asset = assets.read(path)?;
            for block in std::str::from_utf8(&asset.bytes)?
                .split("WINDOWTYPE = ")
                .skip(1)
            {
                let name = results::property(block, "NAME")?.trim_matches('"');
                let authored = parse(block, &headers)?;
                let face = data.face(&authored)?;
                let font = WindowFont {
                    points: authored.points,
                    face,
                    adjusted: authored.adjusted,
                    static_centered: static_centered(block)?,
                    static_draw: static_draw(block)?,
                    button_text: button_text(block)?,
                    static_wrap_centered: results::property(block, "STATUS")?
                        .split('+')
                        .any(|flag| flag.trim() == "WRAP_CENTERED"),
                };
                data.windows.insert(name.to_owned(), font);
                if let Some(label) = label_key(block) {
                    let file = name.split_once(':').ok_or("WND name has no file")?.0;
                    data.labels
                        .insert((file.to_owned(), label.to_owned()), font);
                }
            }
        }
        let title = data.window("ControlBarPopupDescription.wnd:StaticTextName");
        data.command_popup_hotkey_face = data.face(&Authored {
            family: data.faces[title.face].family.clone(),
            points: title.points,
            bold: true,
            adjusted: title.adjusted,
        })?;
        Ok(data)
    }

    pub(super) fn display_font(
        &mut self,
        family: String,
        points: f32,
        bold: bool,
    ) -> Result<WindowFont, Box<dyn Error>> {
        let face = self.face(&Authored {
            family,
            points,
            bold,
            adjusted: true,
        })?;
        Ok(WindowFont {
            face,
            points,
            adjusted: true,
            static_centered: None,
            static_wrap_centered: false,
            static_draw: None,
            button_text: None,
        })
    }

    fn face(&mut self, authored: &Authored) -> Result<usize, Box<dyn Error>> {
        if let Some(index) = self
            .faces
            .iter()
            .position(|face| face.family == authored.family && face.bold == authored.bold)
        {
            return Ok(index);
        }
        // FontCharsClass aliases Generals to Arial; retain its authored family
        // so the draw backend can apply the separate integer width request.
        let family = if authored.family == "Generals" {
            "Arial"
        } else {
            &authored.family
        };
        let loaded = crate::render::fonts::load(family, authored.bold)?;
        let metrics = crate::render::fonts::Metrics::read(&loaded)?;
        if authored.family == "Generals" {
            metrics.validate_generals_width()?;
        }
        self.faces.push(Face {
            family: authored.family.clone(),
            bold: authored.bold,
            metrics,
            loaded: Some(loaded),
            handle: Handle::default(),
        });
        Ok(self.faces.len() - 1)
    }

    pub fn window(&self, name: &str) -> WindowFont {
        self.windows[name]
    }

    /// `W3DDisplayString::setFont` draws the hotkey with the title's bold face.
    pub fn command_popup_hotkey(&self) -> WindowFont {
        WindowFont {
            face: self.command_popup_hotkey_face,
            static_centered: None,
            static_wrap_centered: false,
            static_draw: None,
            ..self.window("ControlBarPopupDescription.wnd:StaticTextName")
        }
    }

    pub fn label(&self, file: &str, label: &str) -> WindowFont {
        self.labels[&(file.to_owned(), label.to_owned())]
    }

    pub fn register(&mut self, assets: &mut Assets<Font>) {
        for face in &mut self.faces {
            if let Some(font) = face.loaded.take() {
                face.handle = assets.add(font);
            }
        }
    }

    pub fn apply(
        &self,
        source: &WindowFont,
        render: Vec2,
        output_scale: f32,
        font: &mut TextFont,
        line: &mut bevy::text::LineHeight,
    ) {
        let (handle, pixels) = self.presentation(source, render, 1.0);
        let handle = bevy::text::FontSource::Handle(handle);
        if font.font != handle {
            font.font = handle;
        }
        let size = FontSize::Px(pixels * output_scale);
        if font.font_size != size {
            font.font_size = size;
        }
        let features = crate::render::fonts::native_features();
        if font.font_features != features {
            font.font_features = features;
        }
        let height = bevy::text::LineHeight::Px(self.line_height(source, render, output_scale));
        if *line != height {
            *line = height;
        }
    }

    pub fn line_height(&self, source: &WindowFont, render: Vec2, output_scale: f32) -> f32 {
        let pixels = self
            .policy
            .pixels(source.points, source.adjusted, render, 1.0);
        self.faces[source.face].metrics.cell_height(pixels) * output_scale
    }

    pub fn horizontal_scale(&self, source: &WindowFont, render: Vec2) -> f32 {
        let face = &self.faces[source.face];
        if face.family != "Generals" {
            return 1.0;
        }
        let pixels = self
            .policy
            .pixels(source.points, source.adjusted, render, 1.0);
        face.metrics
            .generals_scale(pixels)
            .expect("validated source font width")
    }

    pub fn presentation(
        &self,
        font: &WindowFont,
        render: Vec2,
        output_scale: f32,
    ) -> (Handle<Font>, f32) {
        (
            self.faces[font.face].handle.clone(),
            self.policy
                .pixels(font.points, font.adjusted, render, output_scale),
        )
    }
}

fn hard_wrap(lines: &[content::ContentLine]) -> Result<bool, Box<dyn Error>> {
    let Some(line) = crate::skirmish_data::field(lines, 0, "UseHardWordWrap") else {
        return Ok(false); // GlobalLanguage constructor default.
    };
    match crate::skirmish_data::scalar(line)? {
        value if value.eq_ignore_ascii_case("Yes") => Ok(true),
        value if value.eq_ignore_ascii_case("No") => Ok(false),
        _ => Err("Invalid original UseHardWordWrap".into()),
    }
}

fn static_centered(block: &str) -> Result<Option<bool>, Box<dyn Error>> {
    if !block.starts_with("STATICTEXT;") {
        return Ok(None);
    }
    let value = results::property(block, "STATICTEXTDATA")?;
    let centered = value
        .strip_prefix("CENTERED:")
        .ok_or("WND static text centering missing")?
        .trim();
    match centered {
        "0" => Ok(Some(false)),
        "1" => Ok(Some(true)),
        _ => Err("Invalid WND static text centering".into()),
    }
}

fn button_text(block: &str) -> Result<Option<ButtonTextPalette>, Box<dyn Error>> {
    if !block.starts_with("PUSHBUTTON;") {
        return Ok(None);
    }
    let value = results::property(block, "TEXTCOLOR")?;
    Ok(Some([
        [
            results::rgba(value, "ENABLED:")?,
            results::rgba(value, "ENABLEDBORDER:")?,
        ],
        [
            results::rgba(value, "HILITE:")?,
            results::rgba(value, "HILITEBORDER:")?,
        ],
        [
            results::rgba(value, "DISABLED:")?,
            results::rgba(value, "DISABLEDBORDER:")?,
        ],
    ]))
}

fn static_draw(block: &str) -> Result<Option<StaticDrawStates>, Box<dyn Error>> {
    if !block.starts_with("STATICTEXT;") {
        return Ok(None);
    }
    let status = results::property(block, "STATUS")?;
    if status.split('+').any(|flag| flag.trim() == "IMAGE") {
        return Ok(None);
    }
    let initially_enabled = status.split('+').any(|flag| flag.trim() == "ENABLED");
    let colors = |field, text, border| -> Result<StaticDraw, Box<dyn Error>> {
        let draw = results::property(block, field)?;
        Ok(StaticDraw {
            background: results::color(draw, "COLOR:")?,
            border: results::color(draw, "BORDERCOLOR:")?,
            text: results::color(results::property(block, "TEXTCOLOR")?, text)?,
            text_border: results::color(results::property(block, "TEXTCOLOR")?, border)?,
        })
    };
    Ok(Some(StaticDrawStates {
        enabled: colors("ENABLEDDRAWDATA", "ENABLED:", "ENABLEDBORDER:")?,
        disabled: colors("DISABLEDDRAWDATA", "DISABLED:", "DISABLEDBORDER:")?,
        initially_enabled,
    }))
}

fn label_key(block: &str) -> Option<&str> {
    // Match the complete WND field: TOOLTIPTEXT must not shadow TEXT.
    block.lines().find_map(|line| {
        line.trim_start()
            .strip_prefix("TEXT = ")
            .and_then(|value| value.split_once(';'))
            .map(|(value, _)| value.trim().trim_matches('"'))
    })
}

fn headers(file: &content::ContentFile) -> Result<BTreeMap<String, Authored>, Box<dyn Error>> {
    let mut headers = BTreeMap::new();
    for template in &file.declarations {
        if template.kind != "HeaderTemplate" {
            continue;
        }
        // HeaderTemplate uses INI::parseQuotedAsciiString, not a scalar token.
        let tokens = super::field(&template.lines, 0, "Font")?;
        let first = tokens.first().ok_or("HeaderTemplate font name missing")?;
        let family = if first.starts_with('"') {
            let line = template
                .lines
                .iter()
                .find(|line| {
                    line.depth == Some(0) && line.tokens.first().is_some_and(|key| key == "Font")
                })
                .ok_or("HeaderTemplate font line missing")?;
            line.raw
                .split_once('"')
                .and_then(|(_, value)| value.split_once('"'))
                .ok_or("HeaderTemplate font name is not quoted completely")?
                .0
                .to_owned()
        } else {
            first.clone()
        };
        headers.insert(
            template.name.clone(),
            Authored {
                family,
                points: value(&template.lines, 0, "Point")?.parse()?,
                bold: value(&template.lines, 0, "Bold")?.eq_ignore_ascii_case("Yes"),
                adjusted: true,
            },
        );
    }
    Ok(headers)
}

fn parse(block: &str, headers: &BTreeMap<String, Authored>) -> Result<Authored, Box<dyn Error>> {
    if let Ok(name) = results::property(block, "HEADERTEMPLATE")
        && let Some(header) = headers.get(name.trim_matches('"'))
    {
        return Ok(Authored {
            family: header.family.clone(),
            points: header.points,
            bold: header.bold,
            adjusted: true,
        });
    }
    let font = results::property(block, "FONT")?;
    let family = font
        .split_once('"')
        .and_then(|(_, value)| value.split_once('"'))
        .ok_or("WND font family missing")?
        .0
        .to_owned();
    let points = font
        .split_once("SIZE:")
        .and_then(|(_, value)| value.split_once(','))
        .ok_or("WND font point size missing")?
        .0
        .trim()
        .parse()?;
    let bold = font
        .split_once("BOLD:")
        .ok_or("WND font weight missing")?
        .1
        .trim()
        == "1";
    Ok(Authored {
        family,
        points,
        bold,
        adjusted: false,
    })
}

#[cfg(test)]
mod tests;
