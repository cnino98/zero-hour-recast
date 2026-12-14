//! Font units used by the native GDI cell and explicit average-width request.
use bevy::{
    prelude::Font,
    text::{FontFeatureTag, FontFeatures},
};
use std::io;

pub struct Metrics {
    ascent: f32,
    descent: f32,
    average_width: Option<f32>,
}

impl Metrics {
    pub fn read(font: &Font) -> io::Result<Self> {
        Self::from_data(font.data.as_ref(), 0)
    }

    pub(super) fn from_data(data: &[u8], index: u32) -> io::Result<Self> {
        let face = ttf_parser::Face::parse(data, index).map_err(io::Error::other)?;
        let em = f32::from(face.units_per_em());
        let (ascent, descent) = face.tables().os2.map_or_else(
            || (face.ascender(), face.descender()),
            |table| (table.windows_ascender(), table.windows_descender()),
        );
        let average_width = face
            .raw_face()
            .table(ttf_parser::Tag::from_bytes(b"OS/2"))
            .and_then(|table| table.get(2..4))
            .map(|bytes| f32::from(i16::from_be_bytes([bytes[0], bytes[1]])) / em)
            .filter(|width| *width > 0.0);
        Ok(Self {
            ascent: f32::from(ascent) / em,
            descent: -f32::from(descent) / em,
            average_width,
        })
    }

    pub(super) fn baseline(&self, pixel_em: f32) -> f32 {
        (self.ascent * pixel_em).round()
    }

    pub fn cell_height(&self, pixel_em: f32) -> f32 {
        (self.ascent * pixel_em).round() + (self.descent * pixel_em).round()
    }

    pub fn validate_generals_width(&self) -> io::Result<()> {
        self.average_width.map(|_| ()).ok_or_else(|| {
            io::Error::other("Generals font lacks a positive OS/2 average character width")
        })
    }

    pub fn generals_scale(&self, pixel_em: f32) -> io::Result<f32> {
        let average = self.average_width.ok_or_else(|| {
            io::Error::other("Generals font lacks a positive OS/2 average character width")
        })?;
        // FontCharsClass::Create_GDI_Font assigns Real pixel_em*0.40f to
        // integer lfWidth. Scale actual glyph drawing, not font-face selection.
        let requested = (pixel_em * 0.40).trunc();
        Ok(if requested == 0.0 {
            1.0
        } else {
            requested / (average * pixel_em)
        })
    }
}

/// `FontCharsClass::Create_GDI_Font`'s physical-pixel glyph overlap.
#[must_use]
pub fn extra_overlap(pixel_em: f32) -> f32 {
    (pixel_em / 8.0).floor().clamp(0.0, 4.0)
}

pub fn native_features() -> FontFeatures {
    // Store_GDI_Char calls ExtTextOutW for one WCHAR. Never form a pair kern
    // or multi-character ligature while arranging the source glyph cache.
    FontFeatures::builder()
        .set(FontFeatureTag::new(b"kern"), 0)
        .set(FontFeatureTag::STANDARD_LIGATURES, 0)
        .set(FontFeatureTag::CONTEXTUAL_LIGATURES, 0)
        .set(FontFeatureTag::DISCRETIONARY_LIGATURES, 0)
        .set(FontFeatureTag::CONTEXTUAL_ALTERNATES, 0)
        .build()
}

#[cfg(test)]
mod tests {
    use super::Metrics;

    #[test]
    fn native_cell_rounds_each_metric_and_generals_truncates_requested_width() {
        let metrics = Metrics {
            ascent: 0.94,
            descent: 0.24,
            average_width: Some(0.5),
        };
        assert_eq!(metrics.cell_height(13.0).to_bits(), 15.0_f32.to_bits());
        assert_eq!(
            metrics.generals_scale(13.0).unwrap().to_bits(),
            (5.0_f32 / 6.5).to_bits()
        );
        assert_eq!(
            metrics.generals_scale(20.0).unwrap().to_bits(),
            0.8_f32.to_bits()
        );
    }
}
