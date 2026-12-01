//! SH `W3DRadar::drawIcons` / `drawHeroIcon`, original local hero reticle.
use super::{Display, Radar, area, projection};
use crate::{control_bar::UiData, playtest::Match, playtest_ui::Layer};
use bevy::{prelude::*, ui::FocusPolicy, window::PrimaryWindow};
use generals_sim::skirmish::visibility::{RadarPriority, Status};

#[derive(Component)]
pub struct Hero(usize);

pub fn update(
    mut commands: Commands,
    battle: Res<Match>,
    radar: Res<Radar>,
    data: Res<UiData>,
    window: Single<&Window, With<PrimaryWindow>>,
    display: Single<&Visibility, With<Display>>,
    mut icons: Query<(Entity, &Hero, &mut Node, &mut Visibility), Without<Display>>,
) {
    let display = display.into_inner();
    let battle = battle.into_inner();
    let radar = radar.into_inner();
    let data = data.into_inner();
    let window = window.into_inner();
    let viewer = battle.observer_player.unwrap_or(0);
    let game = &battle.simulation;
    let bounds = area(data, window, radar.world);
    let size = data.image_size("HeroReticle");
    let scale = window.scale_factor();
    let mut pending: Vec<_> = game
        .entities
        .iter()
        .enumerate()
        .rev()
        .filter_map(|(id, actor)| {
            let unit = &game.catalog[actor.type_index];
            (battle.started
                && *display == Visibility::Visible
                && actor.alive()
                && actor.owner == viewer
                && unit.kind_of.iter().any(|kind| kind == "HERO")
                && !matches!(unit.sight.radar_priority, RadarPriority::None)
                && matches!(
                    game.visibility_status(viewer, id),
                    Status::Clear | Status::Partial
                ))
            .then_some(id)
        })
        .collect();
    for (entity, hero, mut node, mut visible) in &mut icons {
        let Some(index) = pending.iter().position(|&id| id == hero.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        pending.remove(index);
        *node = icon_node(
            Vec2::from_array(game.entities[hero.0].position),
            bounds,
            radar.world,
            size,
            scale,
        );
        *visible = Visibility::Visible;
    }
    for id in pending {
        commands.spawn((
            Hero(id),
            Layer::Game,
            data.image("HeroReticle"),
            icon_node(
                Vec2::from_array(game.entities[id].position),
                bounds,
                radar.world,
                size,
                scale,
            ),
            FocusPolicy::Pass,
            ZIndex(6),
        ));
    }
}

fn icon_node(point: Vec2, bounds: Rect, world: Vec2, size: Vec2, scale: f32) -> Node {
    let physical = Rect::from_corners(bounds.min * scale, bounds.max * scale);
    let corner = (projection::world_pixel(point, physical, world)
        - Vec2::new((size.x / 2.0).trunc() - 1.0, (size.y / 2.0).trunc()))
        / scale;
    let size = size / scale;
    Node {
        position_type: PositionType::Absolute,
        left: px(corner.x),
        top: px(corner.y),
        width: px(size.x),
        height: px(size.y),
        ..default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hero_uses_fixed_original_image_size_and_one_pixel_center_bias() {
        let node = icon_node(
            Vec2::splat(640.0),
            Rect::new(20.0, 30.0, 148.0, 158.0),
            Vec2::splat(1280.0),
            Vec2::new(11.0, 13.0),
            1.0,
        );
        assert_eq!(node.left, px(80.0));
        assert_eq!(node.top, px(87.0));
        assert_eq!(node.width, px(11.0));
        assert_eq!(node.height, px(13.0));
    }
}
