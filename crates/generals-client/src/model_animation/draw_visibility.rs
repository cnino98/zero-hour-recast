//! SH `GameClient` cached shroud state, refreshed when `W3DScene` renders a clear drawable.
use crate::{playtest::Match, playtest_view::UnitVisual, projectile_render::ProjectileVisual};
use bevy::{mesh::MeshTag, prelude::*};
use generals_sim::skirmish::{Projectile, Skirmish, visibility::Status};
use std::collections::BTreeMap;

#[derive(Resource)]
pub struct DrawVisibility {
    generation: Option<u32>,
    observer: usize,
    clear: BTreeMap<usize, (u64, u64)>,
}
impl DrawVisibility {
    pub(crate) const fn new() -> Self {
        Self {
            generation: None,
            observer: 0,
            clear: BTreeMap::new(),
        }
    }
    pub(crate) fn obscured(&self, battle: &Match, id: usize) -> bool {
        self.obscured_at(
            battle,
            id,
            !matches!(
                battle
                    .simulation
                    .visibility_status(battle.viewed_player(), id),
                Status::Clear | Status::Partial
            ),
        )
    }
    pub(crate) fn obscured_at(&self, battle: &Match, id: usize, obscured: bool) -> bool {
        if !obscured {
            return false;
        }
        let game = &battle.simulation;
        let actor = &game.entities[id];
        if game.catalog[actor.type_index].sight.immobile {
            // snapShot invalidates the clear-frame grace for building ghosts.
            return true;
        }
        let observer = battle.viewed_player();
        let clear = (self.generation == Some(battle.generation) && self.observer == observer)
            .then(|| {
                self.clear
                    .get(&id)
                    .filter(|(birth, _)| *birth == game.entities[id].drawable_birth())
                    .map(|&(_, frame)| frame)
            })
            .flatten();
        expired(clear, game.tick, game.entities[id].is_effectively_dead())
    }
}

fn obscured(game: &Skirmish, id: usize, observer: usize, clear: Option<u64>) -> bool {
    if matches!(
        game.visibility_status(observer, id),
        Status::Clear | Status::Partial
    ) {
        return false;
    }
    expired(clear, game.tick, game.entities[id].is_effectively_dead())
}

fn expired(clear: Option<u64>, frame: u64, dead: bool) -> bool {
    let grace = if dead { 150 } else { 60 };
    clear.is_none_or(|clear| frame >= clear.saturating_add(grace))
}

pub fn hidden(cache: Option<&DrawVisibility>, battle: &Match, id: usize) -> bool {
    let actor = &battle.simulation.entities[id];
    actor.drawable_effectively_hidden()
        || actor.masked()
        || cache.map_or_else(
            || obscured(&battle.simulation, id, battle.viewed_player(), None),
            |cache| cache.obscured(battle, id),
        )
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct DrawableRoots<'w, 's> {
    actors: Query<'w, 's, &'static UnitVisual>,
    projectiles: Query<'w, 's, &'static ProjectileVisual>,
}

impl DrawableRoots<'_, '_> {
    pub fn clear<'a>(
        &self,
        battle: &'a Match,
        root: Entity,
        projectile: impl FnOnce(u64) -> Option<&'a Projectile>,
    ) -> Option<usize> {
        let game = &battle.simulation;
        let observer = battle.viewed_player();
        if let Ok(visual) = self.actors.get(root)
            && visual.generation == battle.generation
        {
            let actor = &game.entities[visual.index];
            (!actor.drawable_effectively_hidden()
                && !actor.masked()
                && matches!(
                    game.visibility_status(observer, visual.index),
                    Status::Clear
                ))
            .then_some(visual.index)
        } else if let Ok(visual) = self.projectiles.get(root)
            && visual.generation == battle.generation
            && let Some(projectile) = projectile(visual.id)
        {
            clear_projectile(game, projectile, observer)
        } else {
            None
        }
    }
}

pub fn record(
    mut commands: Commands,
    mut cache: ResMut<DrawVisibility>,
    battle: Option<Res<Match>>,
    parts: Query<(Entity, &ChildOf, &ViewVisibility, Option<&MeshTag>), With<super::AnimatedPart>>,
    actors: Query<&'static UnitVisual>,
    projectiles: Query<&'static ProjectileVisual>,
) {
    let Some(battle) = battle else { return };
    let observer = battle.viewed_player();
    if cache.generation != Some(battle.generation) || cache.observer != observer {
        cache.clear.clear();
        cache.generation = Some(battle.generation);
        cache.observer = observer;
    }
    if !battle.started {
        return;
    }
    let game = &battle.simulation;
    let roots = DrawableRoots {
        actors,
        projectiles,
    };
    cache.clear.retain(|&id, (birth, _)| {
        game.entities
            .get(id)
            .is_some_and(|actor| actor.has_drawable() && actor.drawable_birth() == *birth)
    });
    let shots: BTreeMap<_, _> = game
        .projectiles
        .iter()
        .map(|shot| (shot.id, shot))
        .collect();
    for (part, parent, visible, tag) in &parts {
        if !visible.get() {
            continue;
        }
        let clear = roots.clear(&battle, parent.parent(), |id| shots.get(&id).copied());
        if let Some(id) = clear {
            cache
                .clear
                .insert(id, (game.entities[id].drawable_birth(), game.tick));
        }
        // The tag belongs to the mesh instance. A neighboring actor using the
        // same asset can still receive the native Partial/fog shroud pass.
        let desired = u32::from(clear.is_some());
        if tag.map_or(0, |tag| tag.0) != desired {
            commands.entity(part).insert(MeshTag(desired));
        }
    }
}

fn clear_projectile(game: &Skirmish, projectile: &Projectile, observer: usize) -> Option<usize> {
    let id = projectile.object?;
    let actor = &game.entities[id];
    if !actor.has_drawable() || actor.masked() || actor.drawable_effectively_hidden() {
        return None;
    }
    let (position, axes) = projectile.effect_transform(&game.entities)?;
    let body = generals_sim::collision_geometry::Body {
        position,
        angle: axes[0][1].atan2(axes[0][0]),
        geometry: &game.catalog[actor.type_index].geometry,
    };
    matches!(game.visibility_footprint(observer, &body), Status::Clear).then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rendered_clear_grace_uses_logic_frames_and_extends_only_effective_death() {
        assert!(expired(None, 0, false));
        assert!(!expired(Some(100), 159, false));
        assert!(expired(Some(100), 160, false));
        assert!(!expired(Some(100), 249, true));
        assert!(expired(Some(100), 250, true));
    }
}

#[cfg(all(test, local_validation))]
mod installed_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/model_animation/draw_visibility/installed_tests.rs"
    ));
}
