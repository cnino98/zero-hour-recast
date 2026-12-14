use super::*;

fn policy(method: &str, adjustment: &str, options: &str) -> Policy {
    let content = format!(
        "Language\n ResolutionFontSizeMethod = {method}\n ResolutionFontAdjustment = {adjustment}\nEnd\n"
    );
    let file = generals_assets::content::scan(generals_assets::virtual_assets::Asset {
        path: "data/english/language.ini".into(),
        origin: "font policy regression".into(),
        bytes: content.into_bytes(),
    })
    .unwrap();
    Policy::parse(&file.declarations[0].lines, options).unwrap()
}

#[test]
fn source_header_points_are_floored_before_fixed_dpi_rounding() {
    let policy = policy("CLASSIC_NO_CEILING", "0.7", "");
    let actual = [640.0, 800.0, 1024.0, 1280.0, 1920.0, 3600.0].map(|width| {
        policy
            .pixels(10.0, true, Vec2::new(width, 600.0), 1.0)
            .to_bits()
    });
    assert_eq!(
        actual,
        [13.0_f32, 13.0, 15.0, 19.0, 25.0, 45.0].map(f32::to_bits)
    );
    assert_eq!(
        policy
            .pixels(10.0, false, Vec2::new(3600.0, 2260.0), 1.0)
            .to_bits(),
        13.0_f32.to_bits()
    );
}

#[test]
fn language_methods_keep_their_distinct_aspect_and_ceiling_rules() {
    let render = Vec2::new(3200.0, 1200.0);
    let actual = ["CLASSIC", "CLASSIC_NO_CEILING", "STRICT", "BALANCED"].map(|method| {
        policy(method, "1.0", "")
            .pixels(10.0, true, render, 1.0)
            .to_bits()
    });
    // Classic20pt, no-ceiling40pt, strict20pt, balanced floor(23.5)=23pt.
    assert_eq!(actual, [27.0_f32, 53.0, 27.0, 31.0].map(f32::to_bits));
    assert_eq!(
        policy("BALANCED", "1.0", "")
            .pixels(12.0, true, Vec2::new(1200.0, 2400.0), 1.0)
            .to_bits(),
        28.0_f32.to_bits()
    );
}

#[test]
fn options_percent_overrides_language_and_negative_uses_language() {
    let render = Vec2::new(1600.0, 1200.0);
    for (options, expected) in [
        ("", 23.0_f32),
        ("ResolutionFontAdjustment = -1", 23.0),
        ("ResolutionFontAdjustment = 0", 13.0),
        ("ResolutionFontAdjustment = 50", 20.0),
        (
            "ResolutionFontAdjustment = 50\nResolutionFontAdjustment = -1",
            23.0,
        ),
        (
            "ResolutionFontAdjustment = -1\nResolutionFontAdjustment = 50",
            20.0,
        ),
    ] {
        assert_eq!(
            policy("CLASSIC_NO_CEILING", "0.7", options)
                .pixels(10.0, true, render, 1.0)
                .to_bits(),
            expected.to_bits()
        );
    }
}

#[test]
fn output_mapping_happens_after_point_ceiling_and_gdi_rounding() {
    let policy = policy("CLASSIC_NO_CEILING", "0.7", "");
    let render = Vec2::new(3600.0, 2260.0);
    assert_eq!(
        policy.pixels(10.0, true, render, 0.5).to_bits(),
        22.5_f32.to_bits()
    );
    assert_eq!(
        policy.pixels(1000.0, true, render, 1.0).to_bits(),
        683.0_f32.to_bits()
    );
    assert_eq!(
        policy.pixels(1000.0, false, render, 0.5).to_bits(),
        341.5_f32.to_bits()
    );
    assert_eq!(
        policy.pixels(0.0, false, render, 1.0).to_bits(),
        0.0_f32.to_bits()
    );
}
