//! Resolve the original UI typefaces through the local system font inventory.
mod coverage;
mod layout;
mod raster;
mod sentence;
pub use coverage::NativeFont;
mod metrics;
pub use layout::configure;
pub use layout::measure_file_rows;
mod policy;
use bevy::prelude::Font;
#[cfg(test)]
use generals_assets::content::ContentLine;
pub use metrics::{Metrics, extra_overlap, native_features};
pub use policy::Policy;
#[cfg(test)]
use std::error::Error;
use std::{io, sync::OnceLock};

// FontLibrary::getFont caps the adjusted point size before glyph allocation.
pub const FONT_POINT_LIMIT: f32 = 512.0;
pub const FONT_POINT_LIMIT_INTEGER: u16 = 512;

// FontCharsClass::Create_GDI_Font always uses 96 DPI and 72 points per inch.
pub const SOURCE_FONT_DPI: f32 = 96.0;
pub const POINTS_PER_INCH: f32 = 72.0;

#[cfg(test)]
pub fn resolution_adjustment(language: &[ContentLine]) -> Result<f32, Box<dyn Error>> {
    Ok(Policy::parse(language, "")?.adjustment)
}

#[cfg(test)]
pub fn display_pixels(point_size: f32, width: f32, resolution_adjustment: f32) -> f32 {
    Policy {
        method: policy::Method::ClassicNoCeiling,
        adjustment: resolution_adjustment,
    }
    .pixels(
        point_size,
        true,
        bevy::prelude::Vec2::new(width, crate::playtest_ui::UI_DESIGN_HEIGHT),
        1.0,
    )
}

pub fn load(family: &str, bold: bool) -> io::Result<Font> {
    static DATABASE: OnceLock<fontdb::Database> = OnceLock::new();
    let database = DATABASE.get_or_init(|| {
        let mut database = fontdb::Database::new();
        database.load_system_fonts();
        database
    });
    let weight = if bold {
        fontdb::Weight::BOLD
    } else {
        fontdb::Weight::NORMAL
    };
    let id = database.query(&fontdb::Query {
        families: &[fontdb::Family::Name(family)],
        weight,
        ..fontdb::Query::default()
    }).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound,
        format!("Original UI font {family} (bold={bold}) is not installed; install that font locally")))?;
    let face = database
        .face(id)
        .ok_or_else(|| io::Error::other("system font disappeared"))?;
    if face.weight != weight || face.style != fontdb::Style::Normal {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("Original UI font {family} (bold={bold}) has no matching installed face"),
        ));
    }
    if face.index != 0 {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!(
                "Original UI font {family} is in a font collection; a standalone TTF or OTF is required"
            ),
        ));
    }
    database
        .with_face_data(id, |bytes, _| Font::from_bytes(bytes.to_vec()))
        .ok_or_else(|| io::Error::other(format!("Unable to read original UI font {family}")))
}

#[cfg(test)]
mod tests {
    use super::display_pixels;

    #[test]
    fn stock_arial_countdown_adjusts_by_width_then_rounds_native_points() {
        let widths = [640.0, 800.0, 1024.0, 1280.0, 1920.0];
        assert_eq!(
            widths.map(|width| display_pixels(10.0, width, 0.7).to_bits()),
            [13.0_f32, 13.0, 15.0, 19.0, 25.0].map(f32::to_bits)
        );
    }
}

#[cfg(all(test, local_validation))]
pub mod installed {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/fonts/installed.rs"
    ));
}
