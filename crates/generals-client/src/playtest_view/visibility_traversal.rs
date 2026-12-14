//! Share stock CPU culling across the source's optically identical scene passes.
//! Render cameras, per-pass layers and framebuffer barriers remain independent.
use super::{ScenePassCamera, WorldCamera};
use bevy::{
    camera::{
        primitives::Frustum,
        visibility::{
            NoCpuCulling, RenderLayers, VisibilityRange, VisibilitySystems, VisibleEntities,
            check_visibility_cpu_culling, check_visibility_ranges,
        },
    },
    ecs::schedule::ScheduleCleanupPolicy,
    prelude::*,
};

type CameraData = (
    Entity,
    &'static Camera,
    &'static Frustum,
    Option<&'static RenderLayers>,
    Has<WorldCamera>,
    Has<ScenePassCamera>,
    Has<NoCpuCulling>,
);

pub struct Traversal {
    cameras: QueryState<CameraData, With<VisibleEntities>>,
    ranges: QueryState<(), (With<VisibilityRange>, Without<NoCpuCulling>)>,
    layers: QueryState<Option<&'static RenderLayers>>,
    members: Vec<(Entity, RenderLayers)>,
    union: VisibleEntities,
    visible: Vec<Entity>,
}

impl FromWorld for Traversal {
    fn from_world(world: &mut World) -> Self {
        Self {
            cameras: world.query_filtered(),
            ranges: world.query_filtered(),
            layers: world.query(),
            members: Vec::new(),
            union: VisibleEntities::default(),
            visible: Vec::new(),
        }
    }
}

/// Counts actual active stock-culler view iterations, not estimated time saved.
#[cfg(any(test, local_validation))]
#[derive(Resource, Default)]
pub struct TraversalCounts {
    pub unshared_views: usize,
    pub traversed_views: usize,
}

pub fn register(app: &mut App) {
    app.world_mut()
        .schedule_scope(PostUpdate, |world, schedule| {
            let removed = schedule
                .remove_systems_in_set(
                    check_visibility_cpu_culling,
                    world,
                    ScheduleCleanupPolicy::RemoveSystemsOnly,
                )
                .expect("stock CPU visibility system registered");
            assert_eq!(removed, 1, "replace exactly one stock CPU culler");
            schedule.add_systems(
                check_visibility
                    .in_set(VisibilitySystems::CheckVisibility)
                    .after(check_visibility_ranges),
            );
        });
}

fn same_frustum(left: &Frustum, right: &Frustum) -> bool {
    left.half_spaces
        .iter()
        .zip(&right.half_spaces)
        .all(|(left, right)| {
            left.normal_d().to_array().map(f32::to_bits)
                == right.normal_d().to_array().map(f32::to_bits)
        })
}

impl Traversal {
    fn select(&mut self, world: &World) {
        self.members.clear();
        // VisibilityRange uses camera IDs, including a first-32-view limit.
        // Equal optics alone cannot prove that those range results are equal.
        if self.ranges.iter(world).next().is_some() {
            return;
        }
        let mut leaders = self
            .cameras
            .iter(world)
            .filter(|(_, camera, _, _, main, _, _)| *main && camera.is_active);
        let Some((leader, _, frustum, Some(layers), _, _, no_cpu)) = leaders.next() else {
            return;
        };
        if leaders.next().is_some() {
            return;
        }
        // Existing explicit layers are required on the leader: inserting then
        // removing a component would expose hooks and component removal events.
        self.members.push((leader, layers.clone()));
        for (entity, camera, other_frustum, mask, _, pass, other_no_cpu) in self.cameras.iter(world)
        {
            if entity != leader
                && pass
                && camera.is_active
                && no_cpu == other_no_cpu
                && same_frustum(frustum, other_frustum)
            {
                self.members
                    .push((entity, mask.cloned().unwrap_or_default()));
            }
        }
    }

    fn combine(&self, world: &mut World) {
        let Some((leader, original)) = self.members.first() else {
            return;
        };
        let mut union = original.clone();
        for (entity, layers) in self.members.iter().skip(1) {
            for layer in layers.iter() {
                union = union.with(layer);
            }
            world
                .get_mut::<Camera>(*entity)
                .unwrap()
                .bypass_change_detection()
                .is_active = false;
        }
        *world
            .get_mut::<RenderLayers>(*leader)
            .unwrap()
            .bypass_change_detection() = union;
    }

    fn restore(&self, world: &mut World) {
        let Some((leader, layers)) = self.members.first() else {
            return;
        };
        *world
            .get_mut::<RenderLayers>(*leader)
            .unwrap()
            .bypass_change_detection() = layers.clone();
        for (entity, _) in self.members.iter().skip(1) {
            world
                .get_mut::<Camera>(*entity)
                .unwrap()
                .bypass_change_detection()
                .is_active = true;
        }
    }

    fn partition(&mut self, world: &mut World) {
        let Some((leader, _)) = self.members.first() else {
            return;
        };
        std::mem::swap(
            &mut *world.get_mut::<VisibleEntities>(*leader).unwrap(),
            &mut self.union,
        );
        for (camera, mask) in &self.members {
            world
                .get_mut::<VisibleEntities>(*camera)
                .unwrap()
                .clear_all();
            for (class, entities) in &self.union.entities {
                self.visible
                    .extend(entities.iter().copied().filter(|entity| {
                        mask.intersects(
                            self.layers.get(world, *entity).unwrap().unwrap_or_default(),
                        )
                    }));
                // Camera extraction only clears classes whose keys remain in
                // VisibleEntities. Retain empty keys introduced during a stock
                // fallback, or a render-world class can keep stale members.
                world
                    .get_mut::<VisibleEntities>(*camera)
                    .unwrap()
                    .get_mut(*class)
                    .append(&mut self.visible);
            }
        }
        // Stock lists are entity-sorted; filtering retains their extraction order.
        self.union.clear_all();
    }
}

pub fn check_visibility(world: &mut World, mut traversal: Local<Traversal>) {
    traversal.select(world);
    if traversal.members.len() < 2 {
        traversal.members.clear();
    }
    #[cfg(any(test, local_validation))]
    let unshared = world.contains_resource::<TraversalCounts>().then(|| {
        traversal
            .cameras
            .iter(world)
            .filter(|(_, camera, ..)| camera.is_active)
            .count()
    });
    traversal.combine(world);
    let result = world.run_system_cached(check_visibility_cpu_culling);
    // The exclusive boundary prevents all scheduled readers from observing the
    // temporary fields. Restore even when a cached system fails validation.
    traversal.restore(world);
    result.expect("stock CPU visibility system runs");
    if traversal.members.len() > 1 {
        traversal.partition(world);
    }
    #[cfg(any(test, local_validation))]
    if let (Some(unshared), Some(mut counts)) =
        (unshared, world.get_resource_mut::<TraversalCounts>())
    {
        counts.unshared_views = unshared;
        counts.traversed_views = unshared - traversal.members.len().saturating_sub(1);
    }
}

#[cfg(test)]
mod tests;
