use super::*;

#[test]
fn native_slider_scalar_clips_display_two_pixels_before_thumb_and_keeps_programmatic_top() {
    // Five15px text cells advance16px; Combo MAXDISPLAY4 reserves72px.
    let mut list = List {
        open: Some(Combo::Detail),
        count: 5,
        geometry: Some((Rect::new(100.0, 200.0, 300.0, 272.0), 16.0)),
        ..Default::default()
    };
    assert_eq!(list.maximum().to_bits(), 11.0_f32.to_bits());
    list.scroll_to(11.0);
    assert_eq!(list.position(16.0).to_bits(), 9.0_f32.to_bits());
    assert_eq!(list.thumb_position.unwrap().to_bits(), 11.0_f32.to_bits());
    assert_eq!(list.first, 0);
    // adjustDisplay(updateSlider=TRUE) keeps native row+1 overscroll;
    // only the scrollbar child clamps, not the programmed display position.
    list.position = None;
    list.first = 1;
    assert_eq!(list.position(16.0).to_bits(), 17.0_f32.to_bits());
    list.first = 4;
    assert_eq!(list.position(16.0).to_bits(), 65.0_f32.to_bits());
}
