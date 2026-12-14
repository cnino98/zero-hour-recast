use crate::content::world_data::SOURCE_TO_RENDER;
use crate::model_animation::{Animations, Clock, draw_visibility, thrust};
use crate::{model_animation::Frame, playtest::Match, playtest_view::Geometry};
use bevy::prelude::*;

#[derive(Resource)]
pub struct Projectiles {
    pub partition_cell_size: f32,
    pub models: Vec<Vec<Option<usize>>>,
}

#[derive(Component)]
pub struct ProjectileVisual {
    pub id: u64,
    pub generation: u32,
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct RenderResources<'w> {
    geometry: Res<'w, Geometry>,
    animations: Res<'w, Animations>,
    clock: Res<'w, Clock>,
    visibility: Option<Res<'w, draw_visibility::DrawVisibility>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    timings: Option<Res<'w, crate::render::render_performance::Timings>>,
}

pub fn update(
    mut commands: Commands,
    battle: Res<Match>,
    data: Res<Projectiles>,
    resources: RenderResources,
    mut visuals: Query<(
        Entity,
        &ProjectileVisual,
        &mut Transform,
        Option<&mut thrust::State>,
    )>,
) {
    let RenderResources {
        geometry,
        animations,
        clock,
        visibility,
        mut meshes,
        timings,
    } = resources;
    let _span = timings
        .as_deref()
        .map(|timings| timings.span("projectiles"));
    let battle = battle.into_inner();
    let data = data.into_inner();
    let geometry = geometry.into_inner();
    let projectiles: std::collections::BTreeMap<_, _> = battle
        .simulation
        .projectiles
        .iter()
        .map(|projectile| (projectile.id, projectile))
        .collect();
    let mut present = std::collections::BTreeSet::new();
    for (entity, visual, mut transform, thrust_state) in &mut visuals {
        let projectile = projectiles.get(&visual.id).copied();
        if visual.generation != battle.generation || projectile.is_none() {
            commands.entity(entity).despawn();
            continue;
        }
        let Some((position, axes)) = projectile
            .and_then(|projectile| projectile.render_transform(&battle.simulation.entities))
        else {
            commands.entity(entity).despawn();
            continue;
        };
        let projectile = projectile.expect("retained projectile visual");
        let instance = projectile
            .object
            .and_then(|id| battle.simulation.entities[id].drawable_instance_matrix());
        let mut current = projectile_transform(position, axes, instance);
        if let (Some(mut state), Some(id)) = (thrust_state, projectile.object)
            && !draw_visibility::hidden(visibility.as_deref(), battle, id)
            && let Some(rules) = animations
                .thrust
                .get(&battle.simulation.entities[id].type_index)
        {
            state.apply(rules, &clock, battle.paused, &mut current);
        }
        transform.set_if_neq(current);
        present.insert(visual.id);
    }
    for projectile in &battle.simulation.projectiles {
        if present.contains(&projectile.id) {
            continue;
        }
        let Some((position, axes)) = projectile.render_transform(&battle.simulation.entities)
        else {
            continue;
        };
        // A10 and Artillery OCLs create a VisiblePayloadTemplateName. Their
        // separate detonation Weapon has no ProjectileObject.
        let Some(model) =
            data.models[projectile.weapon_type][projectile.weapon_index].or_else(|| {
                projectile
                    .object
                    .map(|id| battle.simulation.entities[id].type_index)
            })
        else {
            continue;
        };
        let instance = projectile
            .object
            .and_then(|id| battle.simulation.entities[id].drawable_instance_matrix());
        let mut transform = projectile_transform(position, axes, instance);
        let thrust_state = if let Some(id) = projectile.object
            && let Some(rules) = animations
                .thrust
                .get(&battle.simulation.entities[id].type_index)
        {
            let mut state = thrust::State::new();
            if !draw_visibility::hidden(visibility.as_deref(), battle, id) {
                state.apply(rules, &clock, battle.paused, &mut transform);
            }
            Some(state)
        } else {
            None
        };
        spawn(
            &mut commands,
            battle,
            projectile,
            geometry,
            &mut meshes,
            model,
            (transform, thrust_state),
        );
    }
}

fn spawn(
    commands: &mut Commands,
    battle: &Match,
    projectile: &generals_sim::skirmish::Projectile,
    geometry: &Geometry,
    meshes: &mut Assets<Mesh>,
    model: usize,
    (transform, thrust_state): (Transform, Option<thrust::State>),
) {
    let entity = commands
        .spawn((
            ProjectileVisual {
                id: projectile.id,
                generation: battle.generation,
            },
            transform,
            Visibility::Inherited,
        ))
        .id();
    if let Some(state) = thrust_state {
        commands.entity(entity).insert(state);
    }
    if let Some(id) = projectile.object {
        commands
            .entity(entity)
            .insert(crate::models::model_shadows::ProjectileCaster { object: id, model });
    }
    geometry.spawn_unit_parts(
        commands,
        entity,
        model,
        geometry.player_color(&battle.simulation, projectile.owner),
        meshes,
        &Frame {
            supply: None,
            meshes: None,
            height_offset: 0.0,
        },
    );
}

fn projectile_transform(
    position: [f32; 3],
    axes: [[f32; 3]; 3],
    instance: Option<[[f32; 4]; 3]>,
) -> Transform {
    let convert = |value: [f32; 3]| Vec3::new(value[0], value[2], -value[1]);
    let rotation = Quat::from_mat3(&Mat3::from_cols(
        convert(axes[0]),
        convert(axes[2]),
        -convert(axes[1]),
    ));
    let base = Transform {
        translation: convert(position) * SOURCE_TO_RENDER,
        rotation,
        ..default()
    };
    instance.map_or(base, |matrix| {
        // Drawable postmultiplies the instance translation. The missile has
        // already rotated its native jitter through the current launch basis.
        Transform {
            translation: base.translation
                + rotation * convert(matrix.map(|row| row[3])) * SOURCE_TO_RENDER,
            ..base
        }
    })
}

#[cfg(test)]
mod tests {
    use super::projectile_transform;
    use bevy::prelude::*;

    #[test]
    fn missile_drawable_applies_instance_translation_without_moving_logic_pose() {
        let position = [20.0, 30.0, 40.0];
        let axes = [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let instance = [
            [1.0, 0.0, 0.0, 0.25],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
        ];
        let base = projectile_transform(position, axes, None);
        let jitter = projectile_transform(position, axes, Some(instance));
        assert!(
            base.translation
                .abs_diff_eq(Vec3::new(2.0, 4.0, -3.0), 0.000_001)
        );
        assert!(
            jitter
                .translation
                .abs_diff_eq(Vec3::new(2.0, 4.0, -3.025), 0.000_001)
        );
        assert_eq!(jitter.rotation, base.rotation);
    }
}
