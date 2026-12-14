//! `SkirmishGameOptionsMenu::positionAdditionalImages` and `W3DDrawMapPreview`.
use super::{MapSelection, UiData, geometry, preview};
use crate::playtest_ui::{Layer, Menu, window_geometry::render_rect};
use bevy::{prelude::*, ui::FocusPolicy, window::PrimaryWindow};

#[derive(Component)]
pub struct Markers {
    map: usize,
    viewport: UVec2,
    scale: u32,
}

pub fn update(
    mut commands: Commands,
    data: Res<UiData>,
    maps: Option<Res<MapSelection>>,
    menu: Res<Menu>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut roots: Query<(Entity, &mut Markers, Option<&Children>)>,
) {
    let data = data.into_inner();
    let menu = menu.into_inner();
    let window = window.into_inner();
    if !menu.skirmish_setup() {
        return;
    }
    let Some(maps) = maps else { return };
    let Some(map) = maps.maps.get(maps.current) else {
        return;
    };
    let viewport = window.physical_size();
    let scale = window.scale_factor().to_bits();
    let root = if let Ok((entity, mut previous, children)) = roots.single_mut() {
        if previous.map == maps.current && previous.viewport == viewport && previous.scale == scale
        {
            return;
        }
        if let Some(children) = children {
            for child in children {
                commands.entity(*child).despawn();
            }
        }
        *previous = Markers {
            map: maps.current,
            viewport,
            scale,
        };
        entity
    } else {
        commands
            .spawn((
                Markers {
                    map: maps.current,
                    viewport,
                    scale,
                },
                Layer::Skirmish,
                FocusPolicy::Pass,
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100),
                    height: percent(100),
                    ..default()
                },
                ZIndex(34),
            ))
            .id()
    };
    let area = render_rect(
        data.windows["SkirmishGameOptionsMenu.wnd:MapWindow"],
        viewport.as_vec2(),
    );
    // Native caches push_front, then draws tech images before supply images.
    for (positions, name) in [(&map.tech, "TecBuilding"), (&map.supplies, "Cash")] {
        for &position in positions.iter().rev() {
            let Some(image) = data.optional_image(name) else {
                continue;
            };
            let child = commands
                .spawn((
                    image,
                    FocusPolicy::Pass,
                    geometry::node(
                        preview::additional(area, map.extent, position),
                        window.scale_factor(),
                    ),
                ))
                .id();
            commands.entity(root).add_child(child);
        }
    }
}

#[cfg(all(test, local_validation))]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/map_selection/setup_preview/installed.rs"
    ));
}
