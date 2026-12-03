use super::*;

#[test]
fn source_skinny_border_uses_full_half_tiles_and_corner_last_overlap() {
    let parts = pieces(Rect::new(100.0, 200.0, 113.0, 211.0));
    assert_eq!(
        parts,
        vec![
            ("FrameT", Rect::new(102.0, 197.0, 107.0, 202.0)),
            ("FrameB", Rect::new(102.0, 207.0, 107.0, 212.0)),
            ("FrameT", Rect::new(107.0, 197.0, 109.0, 202.0)),
            ("FrameB", Rect::new(107.0, 207.0, 109.0, 212.0)),
            ("FrameL", Rect::new(97.0, 202.0, 102.0, 207.0)),
            ("FrameR", Rect::new(109.0, 202.0, 114.0, 207.0)),
            ("FrameCornerUL", Rect::new(97.0, 197.0, 102.0, 202.0)),
            ("FrameCornerUR", Rect::new(109.0, 197.0, 114.0, 202.0)),
            ("FrameCornerLL", Rect::new(97.0, 207.0, 102.0, 212.0)),
            ("FrameCornerLR", Rect::new(109.0, 207.0, 114.0, 212.0)),
        ]
    );
    let adjusted = pieces(Rect::new(100.0, 200.0, 114.0, 211.0));
    assert_eq!(
        adjusted[4],
        ("FrameT", Rect::new(109.0, 197.0, 111.0, 202.0))
    );
    assert_eq!(
        adjusted[5],
        ("FrameB", Rect::new(109.0, 207.0, 111.0, 212.0))
    );
    assert_eq!(
        adjusted[adjusted.len() - 3],
        ("FrameCornerUR", Rect::new(110.0, 197.0, 115.0, 202.0))
    );
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/playtest_ui/preview_border/tests/installed_items.rs"
));
