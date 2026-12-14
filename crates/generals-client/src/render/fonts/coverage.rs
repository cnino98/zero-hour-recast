//! `FontCharsClass::Store_GDI_Char` stores A4R4G4B4 coverage, not eight-bit alpha.
use bevy::prelude::Component;

#[derive(Component)]
pub struct NativeFont;

pub(super) const fn native_pixel(coverage: u8) -> [u8; 4] {
    let color = if coverage == 0 { 0 } else { 255 };
    [color, color, color, (coverage >> 4) * 17]
}

#[cfg(test)]
mod tests {
    use super::native_pixel;

    #[test]
    fn glyph_surface_keeps_native_four_bit_alpha_and_nonzero_intensity_rgb() {
        assert_eq!(native_pixel(0), [0; 4]);
        assert_eq!(native_pixel(1), [255, 255, 255, 0]);
        assert_eq!(native_pixel(15), [255, 255, 255, 0]);
        assert_eq!(native_pixel(16), [255, 255, 255, 17]);
        assert_eq!(native_pixel(127), [255, 255, 255, 119]);
        assert_eq!(native_pixel(128), [255, 255, 255, 136]);
        assert_eq!(native_pixel(254), [255; 4]);
    }
}
