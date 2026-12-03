//! `GlobalLanguage` -> `FontLibrary` -> `FontCharsClass`, SH 2bfaea60.
use super::{FONT_POINT_LIMIT, POINTS_PER_INCH, SOURCE_FONT_DPI};
use crate::playtest_ui::{UI_DESIGN_HEIGHT, UI_DESIGN_WIDTH};
use bevy::prelude::Vec2;
use generals_assets::content::ContentLine;
use std::error::Error;

// GlobalLanguage constructor and getResolutionFontSizeScale source rules.
const DEFAULT_RESOLUTION_ADJUSTMENT: f32 = 0.7;
const CLASSIC_MAX_SCALE: f32 = 2.0;
const BALANCED_MAX_ASPECT: f32 = 1.8;
const BALANCED_MIN_ASPECT: f32 = 1.0;
const PERCENT_DENOMINATOR: f32 = 100.0;

pub enum Method {
    Classic,
    ClassicNoCeiling,
    Strict,
    Balanced,
}

pub struct Policy {
    pub method: Method,
    pub adjustment: f32,
}

impl Policy {
    pub fn parse(language: &[ContentLine], options: &str) -> Result<Self, Box<dyn Error>> {
        use crate::skirmish_data::{field, text};
        let method = field(language, 0, "ResolutionFontSizeMethod")
            .and_then(|line| line.tokens.get(1))
            .map_or("CLASSIC_NO_CEILING", String::as_str);
        let method = match method {
            "CLASSIC" => Method::Classic,
            "CLASSIC_NO_CEILING" => Method::ClassicNoCeiling,
            "STRICT" => Method::Strict,
            "BALANCED" => Method::Balanced,
            _ => return Err("unknown original font scaling method".into()),
        };
        // GlobalLanguage's constructor default, overridden by Language.ini.
        let language_adjustment = if field(language, 0, "ResolutionFontAdjustment").is_some() {
            text(language, 0, "ResolutionFontAdjustment")?.parse()?
        } else {
            DEFAULT_RESOLUTION_ADJUSTMENT
        };
        // UserPreferences replaces duplicate keys before the option is interpreted.
        let mut option = None;
        for line in options.lines() {
            if let Some((name, value)) = line.split_once('=')
                && name.trim().eq_ignore_ascii_case("ResolutionFontAdjustment")
            {
                option = Some(value.trim());
            }
        }
        // OptionPreferences stores a percentage; negative means Language.ini.
        let adjustment = match option.map(str::parse::<f32>).transpose()? {
            Some(value) if value >= 0.0 => value / PERCENT_DENOMINATOR,
            _ => language_adjustment,
        };
        if !adjustment.is_finite() {
            return Err("nonfinite original font adjustment".into());
        }
        Ok(Self { method, adjustment })
    }

    /// Input dimensions are game render pixels; `output_scale` converts those to UI units.
    /// Explicit WND FONT sizes bypass `GlobalLanguage`; `HeaderTemplate` sizes use it.
    pub fn pixels(&self, points: f32, adjusted: bool, render: Vec2, output_scale: f32) -> f32 {
        let factor = if adjusted { self.factor(render) } else { 1.0 };
        // GlobalLanguage floors before FontLibrary's 512-point glyph allocation cap.
        let points = (points * factor).floor().min(FONT_POINT_LIMIT);
        if points < 1.0 {
            return 0.0; // FontLibrary rejects this font instead of creating a zero-size face.
        }
        // Positive GDI MulDiv rounds to nearest integer at fixed 96 DPI.
        let pixels = (points * SOURCE_FONT_DPI / POINTS_PER_INCH).round();
        pixels * output_scale
    }

    fn factor(&self, render: Vec2) -> f32 {
        let scale = match self.method {
            Method::Classic | Method::ClassicNoCeiling => render.x / UI_DESIGN_WIDTH,
            Method::Strict => (render.x / UI_DESIGN_WIDTH).min(render.y / UI_DESIGN_HEIGHT),
            Method::Balanced => {
                let mut width = render.x;
                let mut height = render.y;
                let aspect = width / height;
                if aspect > BALANCED_MAX_ASPECT {
                    width = BALANCED_MAX_ASPECT * height;
                } else if aspect < BALANCED_MIN_ASPECT {
                    height = BALANCED_MIN_ASPECT * width;
                }
                (width / UI_DESIGN_WIDTH + height / UI_DESIGN_HEIGHT) * 0.5
            }
        };
        let increase = (scale - 1.0) * self.adjustment;
        let mut factor = 1.0 + increase;
        if matches!(self.method, Method::Classic) && factor > CLASSIC_MAX_SCALE {
            factor = CLASSIC_MAX_SCALE;
        }
        factor.max(1.0)
    }
}

#[cfg(test)]
mod tests;
