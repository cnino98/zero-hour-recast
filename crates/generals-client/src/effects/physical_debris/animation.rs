//! `W3DDebrisDraw::doDrawModule` and `Animatable3DObjClass`, SH 2bfaea60.
use super::{Animations, Clock, Draw, Models};
use crate::{
    model_animation::AnimatedPart, models::model_render, playtest::Match, playtest_view::UnitVisual,
};
use bevy::{ecs::system::SystemParam, prelude::*};
use generals_assets::w3d::{MeshPose, animation::Clip};
use generals_sim::skirmish::physical_ocl::DebrisDraw;
use num_traits::ToPrimitive;

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Playback {
    phase: usize,
    frames: u32,
    playing: Option<usize>,
    frame: f32,
    milliseconds: u32,
}

impl Playback {
    pub(super) fn valid_saved(&self) -> bool {
        self.phase <= 2
            && self.playing.is_none_or(|phase| phase <= 2)
            && self.frame.is_finite()
            && self.frame >= 0.0
    }

    pub(super) fn valid_for(&self, setup: Option<&DebrisDraw>, models: &Models) -> bool {
        if !self.valid_saved() {
            return false;
        }
        let Some(names) = setup.and_then(|setup| setup.animations.as_ref()) else {
            // Full-matrix Draw components also belong to ordinary physical
            // actors and collapsing structures. They never enter draw's clock.
            return self.phase == 0
                && self.frames == 0
                && self.playing.is_none()
                && self.frame.to_bits() == 0
                && self.milliseconds == 0;
        };
        let Some(phase) = self.playing else {
            return self.frame.to_bits() == 0;
        };
        let phase = if phase == 2 && names[2].eq_ignore_ascii_case("STOP") {
            1
        } else {
            phase
        };
        models
            .1
            .get(&names[phase])
            .is_some_and(|clip| self.frame <= f32::from(clip.frame_count - 1))
    }

    pub(super) const fn new() -> Self {
        Self {
            phase: 0,
            frames: 0,
            playing: None,
            frame: 0.0,
            milliseconds: 0,
        }
    }

    fn draw<'a>(
        &mut self,
        setup: &DebrisDraw,
        models: &'a Models,
        above: bool,
        now: u32,
    ) -> Option<(&'a Clip, f32, bool)> {
        let names = setup.animations.as_ref()?;
        let final_stop = names[2].eq_ignore_ascii_case("STOP");
        let clip_at = |phase| {
            models
                .1
                .get(&names[if phase == 2 && final_stop { 1 } else { phase }])
        };
        // The no-animation BASE_POSE mode is not animation-complete. Only a
        // SINGLE_ANIM playing ONCE can advance INITIAL to FLYING.
        let complete = self.playing.is_some_and(|phase| {
            phase != 1
                && !(phase == 2 && final_stop)
                && clip_at(phase).is_some_and(|clip| {
                    self.frame.to_bits() == f32::from(clip.frame_count - 1).to_bits()
                })
        });
        let old = self.phase;
        if self.phase != 2 && !above && self.frames > 3 {
            self.phase = 2;
        } else if self.phase < 2 && complete {
            self.phase += 1;
        }
        let selected = clip_at(self.phase);
        let final_fx =
            if selected.is_some() && (self.playing != Some(self.phase) || old != self.phase) {
                self.playing = Some(self.phase);
                self.frame = 0.0;
                self.milliseconds = now;
                self.phase == 2
            } else {
                false
            };
        self.frames = self.frames.wrapping_add(1);
        let playing = self.playing?;
        let clip = clip_at(playing)?;
        if !(playing == 2 && final_stop) {
            let elapsed = now
                .wrapping_sub(self.milliseconds)
                .to_f32()
                .expect("native milliseconds");
            let advance = clip.frame_rate * elapsed * 0.001;
            self.frame += advance;
            let end = f32::from(clip.frame_count - 1);
            if playing == 1 {
                // Native LOOP subtracts the last-frame index once, then resets
                // after a second whole interval; it does not use modulo.
                if self.frame >= end {
                    self.frame -= end;
                    if self.frame >= end {
                        self.frame = 0.0;
                    }
                }
            } else if self.frame >= end {
                self.frame = end;
            }
        }
        self.milliseconds = now;
        Some((clip, self.frame, final_fx))
    }
}

#[derive(SystemParam)]
pub struct Resources<'w> {
    models: Res<'w, Models>,
    clock: Res<'w, Clock>,
    animations: ResMut<'w, Animations>,
    particles: ResMut<'w, crate::effects::particles::Particles>,
    audio: ResMut<'w, crate::source_audio::SourceAudio>,
    meshes: ResMut<'w, Assets<Mesh>>,
}

type Part = (
    &'static AnimatedPart,
    &'static Mesh3d,
    &'static ChildOf,
    &'static mut Visibility,
    Option<&'static mut crate::render::sorted_view::submission::ModelSubmission>,
);

pub fn update(
    battle: Res<Match>,
    mut resources: Resources,
    mut draws: Query<(Entity, &UnitVisual, &mut Draw)>,
    mut parts: Query<Part>,
) {
    let battle = battle.into_inner();
    let now = resources.clock.milliseconds();
    let mut poses = std::collections::BTreeMap::new();
    for (entity, visual, mut draw) in &mut draws {
        if visual.generation != battle.generation
            || !crate::playtest_view::drawable_present(&battle.simulation, visual.index)
            || !matches!(
                battle
                    .simulation
                    .visibility_status(battle.viewed_player(), visual.index),
                generals_sim::skirmish::visibility::Status::Clear
                    | generals_sim::skirmish::visibility::Status::Partial
            )
        {
            continue;
        }
        let actor = &battle.simulation.entities[visual.index];
        let Some(setup) = actor.debris_draw() else {
            continue;
        };
        let Some((clip, frame, final_fx)) = draw.1.draw(
            setup,
            &resources.models,
            battle.simulation.height_above_ground(visual.index) > 0.0,
            now,
        ) else {
            continue;
        };
        let model = resources.models.0[&setup.model.to_ascii_lowercase()];
        match resources.animations.debris_pose(model, Some(clip), frame) {
            Ok(pose) => {
                poses.insert(entity, pose);
            }
            Err(error) => error!("Original debris animation: {error}"),
        }
        if final_fx {
            // Attached Drawable::getTransformMatrix returns Object's matrix;
            // the mesh's incoming draw transform alone includes m_instance.
            let (position, basis) = battle.simulation.object_transform(visual.index);
            resources.particles.debris_final_fx(
                battle,
                &setup.final_fx,
                position,
                basis,
                &mut resources.animations,
            );
        }
    }
    resources.particles.flush_effect_sounds(
        &mut resources.audio,
        &battle.simulation,
        battle.viewed_player(),
    );
    apply_poses(&poses, &mut parts, &mut resources.meshes);
}

fn apply_poses(
    poses: &std::collections::BTreeMap<Entity, Vec<MeshPose>>,
    parts: &mut Query<Part>,
    meshes: &mut Assets<Mesh>,
) {
    for (part, mesh, parent, mut visibility, submission) in parts {
        let Some(pose) = poses.get(&parent.parent()) else {
            continue;
        };
        if let Some(mut submission) = submission {
            let bound = crate::render::sorted_view::submission::bound_transform(
                pose[part.binding.mesh].bound_transform,
            );
            if submission.bound_transform.to_cols_array().map(f32::to_bits)
                != bound.to_cols_array().map(f32::to_bits)
            {
                submission.bound_transform = bound;
            }
        }
        let Some(mut mesh) = meshes.get_mut(&mesh.0) else {
            continue;
        };
        match model_render::deform(&mut mesh, &part.binding, pose) {
            Ok(visible) => {
                visibility.set_if_neq(if visible {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
            Err(error) => error!("Original debris mesh binding: {error}"),
        }
    }
}

#[cfg(all(test, local_validation))]
mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/physical_debris/animation/tests.rs"
    ));
}
