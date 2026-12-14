use super::*;

#[test]
fn scroll_uses_each_wrapped_rows_physical_extent() {
    let mut scroll = pointer::Scroll::new();
    scroll.configure(Rect::new(0., 0., 120., 65.), vec![20., 39., 20., 58.]);
    assert_eq!(scroll.top(2).to_bits(), 59.0_f32.to_bits());
    scroll.set_row(1);
    assert_eq!(scroll.first(), 1);
    scroll.reveal(0);
    assert_eq!(scroll.display().to_bits(), 0.0_f32.to_bits());
    scroll.reveal(3);
    assert_eq!(scroll.first(), 2);
    scroll.set_row(0);
    assert_eq!(scroll.first(), 0);
}

#[test]
fn list_activation_uses_release_and_modal_enter_never_reactivates_the_list() {
    let mut browser = Browser::new(Mode::SaveLoad);
    for key in [KeyCode::Enter, KeyCode::Space] {
        browser.navigate(key, true, false);
        assert!(browser.pending.is_empty());
        browser.navigate(key, false, false);
        assert!(matches!(browser.pending.pop_front(), Some(Action::Load)));
    }
    browser.dialog = Some(Dialog::Description);
    browser.navigate(KeyCode::Enter, true, true);
    assert!(matches!(browser.pending.pop_front(), Some(Action::Confirm)));
    browser.dialog = None;
    browser.navigate(KeyCode::Enter, false, false);
    assert!(browser.pending.is_empty());
}

#[test]
fn rapid_file_click_uses_the_keyboard_highlight_at_release() {
    use std::time::Duration;
    let mut world = World::new();
    world.init_resource::<Time<Real>>();
    world.insert_resource(crate::content::map_selection::DoubleClickInterval(
        Duration::from_millis(500),
    ));
    let mut browser = Browser::new(Mode::Replays);
    browser.rows = ["one.rep", "two.rep"]
        .map(|name| files::Entry {
            path: Some(name.into()),
            name: name.into(),
            time: String::new(),
            date: String::new(),
            map: String::new(),
            map_title: String::new(),
            missing_map: false,
            version: String::new(),
            compatible: true,
            tooltip: String::new(),
        })
        .into();
    double_click(&world, &mut browser, 0);
    browser.select(0);
    browser.navigate(KeyCode::ArrowDown, true, false);
    let down = browser.pending.pop_front().unwrap();
    browser
        .dispatch(down, Path::new(""), &mut Requests::default())
        .unwrap();
    assert_eq!(browser.selected, Some(1));
    world
        .resource_mut::<Time<Real>>()
        .advance_by(Duration::from_millis(100));
    double_click(&world, &mut browser, 1);
    assert!(matches!(browser.pending.pop_front(), Some(Action::Load)));
    double_click(&world, &mut browser, 0);
    assert!(browser.pending.is_empty());
}

#[test]
fn escape_leaves_the_save_popup_and_cancels_an_open_replay_message() {
    let mut browser = Browser::new(Mode::SaveLoad);
    browser.dialog = Some(Dialog::Delete);
    browser.navigate(KeyCode::Escape, true, false);
    assert!(browser.pending.is_empty());
    browser.navigate(KeyCode::Escape, false, false);
    let action = browser.pending.pop_front().unwrap();
    assert!(
        browser
            .dispatch(action, Path::new("."), &mut Requests::default())
            .unwrap()
    );
    browser.mode = Mode::Replays;
    browser.navigate(KeyCode::Escape, false, false);
    let action = browser.pending.pop_front().unwrap();
    assert!(
        !browser
            .dispatch(action, Path::new("."), &mut Requests::default())
            .unwrap()
    );
    assert!(browser.dialog.is_none());
    assert!(matches!(browser.mode.parent(), Page::LoadReplay));
}

#[test]
fn new_save_uses_lowest_available_slot_even_when_another_kind_of_file_occupies_zero() {
    let root = std::env::temp_dir().join(format!("recast-library-slot-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir(root.join("00000000.sav")).unwrap();
    std::fs::write(root.join("00000002.sav"), []).unwrap();
    assert_eq!(
        files::destination(&root).unwrap(),
        root.join("00000001.sav")
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(local_validation)]
mod installed {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/library_replay_tests.rs"
    ));
}
