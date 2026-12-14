use super::*;
use bevy::input::ButtonState;

fn entry(path: &str, title: &str) -> MapEntry {
    MapEntry {
        path: path.to_owned(),
        title: title.to_owned(),
        preview: String::new(),
        capacity: 2,
        extent: Vec2::splat(1000.0),
        starts: Vec::new(),
        supplies: Vec::new(),
        tech: Vec::new(),
        admission: crate::content::map_selection::Admission::Unknown,
    }
}

#[test]
fn original_display_collision_resolves_before_category_filter_and_keeps_global_ids() {
    let mut selection = MapSelection {
        maps: order(vec![
            entry("user-maps/copy/copy.map", "Same (2)"),
            entry("maps/original/original.map", "SAME (2)"),
            entry("user-maps/custom/custom.map", "Custom (2)"),
        ]),
        rejected: Vec::new(),
        current: 1,
        requested: None,
        open: false,
        user_maps: false,
        catalog_state: CatalogState::Ready,
        unlisted: None,
        highlighted: None,
        previewed: None,
        top: 0,
        display_pos: 0.0,
        slider_display: None,
        list_focused: false,
        geometry: None,
    };
    assert_eq!(selection.maps.len(), 2);
    assert!(!selection.maps.iter().any(|map| map.path.contains("copy")));
    selection.activate(&Action::SelectMap);
    assert_eq!(selection.highlighted, Some(1));
    selection.activate(&Action::MapCategory(true));
    assert_eq!(selection.index(0), Some(0));
    selection.activate(&Action::MapRow(0));
    selection.key(KeyCode::Enter, ButtonState::Released);
    assert_eq!(selection.requested, Some(0));
    selection.reject(0, "unsupported map script".to_owned());
    selection.activate(&Action::MapAccept);
    assert!(selection.requested.is_none());
    assert_eq!(selection.current, 1);
    selection.activate(&Action::MapCategory(false));
    assert_eq!(selection.index(0), Some(1));
    selection.activate(&Action::MapRow(0));
    selection.activate(&Action::MapAccept);
    assert_eq!(selection.requested, Some(1));
    selection.commit(0);
    selection.activate(&Action::SelectMap);
    assert!(selection.user_maps);
    assert_eq!(selection.highlighted, Some(0));
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/map_selection/tests/custom/installed_items.rs"
));
