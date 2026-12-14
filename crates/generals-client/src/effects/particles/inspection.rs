//! Read-only rendered acceptance checks for real ordered missile exhaust events.
use super::{Emitter, Particles, Style, Template, effects::Nugget, render::ParticleVisual};
use crate::render::source_material::SourceMaterial;
use bevy::{ecs::system::SystemParam, mesh::VertexAttributeValues, prelude::*};
use std::error::Error;

mod additive;
mod drain;
mod smudge;
#[cfg(local_validation)]
mod weapon_phases {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/particles/inspection/weapon_phases.rs"
    ));
}
pub use additive::Quad as AdditiveQuad;
pub use smudge::Fan as SmudgeFan;

type Visuals<'w, 's> = Query<
    'w,
    's,
    (
        &'static ParticleVisual,
        &'static Mesh3d,
        &'static MeshMaterial3d<SourceMaterial>,
        &'static ViewVisibility,
        &'static GlobalTransform,
    ),
>;

#[derive(SystemParam)]
pub struct ParticleInspection<'w, 's> {
    particles: Res<'w, Particles>,
    meshes: Res<'w, Assets<Mesh>>,
    materials: Res<'w, Assets<SourceMaterial>>,
    images: Res<'w, Assets<Image>>,
    visuals: Visuals<'w, 's>,
    smudges: Query<
        'w,
        's,
        (
            &'static super::smudge::SmudgeVisual,
            &'static Mesh3d,
            &'static ViewVisibility,
        ),
    >,
}

impl ParticleInspection<'_, '_> {
    pub fn original_system_retired(&self, name: &str, generation: u32) -> bool {
        self.particles.generation == generation
            && self
                .particles
                .emitters
                .iter()
                .all(|emitter| self.particles.templates[emitter.template].name != name)
    }

    pub fn collapse_dust_finished(
        &self,
        generation: u32,
        final_frame: u64,
        now: u64,
    ) -> Result<bool, Box<dyn Error>> {
        drain::collapse_complete(&self.particles, generation, final_frame, now)
    }

    pub fn drawable_state(
        &self,
        actor: usize,
        name: &str,
        generation: u32,
    ) -> Result<bool, Box<dyn Error>> {
        for emitter in &self.particles.emitters {
            if emitter
                .drawable_attachment
                .is_some_and(|(object, _)| object == actor)
                && self.particles.templates[emitter.template].name == name
                && self.visible_mesh(emitter, generation)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn object_attached(
        &self,
        actor: usize,
        name: &str,
        generation: u32,
    ) -> Result<bool, Box<dyn Error>> {
        for emitter in &self.particles.emitters {
            if emitter
                .object_attachment
                .as_ref()
                .is_some_and(|(object, _)| *object == actor)
                && self.particles.templates[emitter.template].name == name
                && self.visible_mesh(emitter, generation)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn incendiary(&self, name: &str, generation: u32) -> Result<bool, Box<dyn Error>> {
        for emitter in &self.particles.emitters {
            if self.particles.templates[emitter.template].name == name
                && self.visible_mesh(emitter, generation)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn attached_alpha_quad_clear(
        &self,
        actor: usize,
        name: &str,
        generation: u32,
        camera: (&Camera, &GlobalTransform),
        viewport: Rect,
        obstruction: Option<Rect>,
    ) -> Result<bool, Box<dyn Error>> {
        for emitter in &self.particles.emitters {
            let template = &self.particles.templates[emitter.template];
            if template.name != name
                || emitter
                    .object_attachment
                    .as_ref()
                    .is_none_or(|(id, _)| *id != actor)
                || !self.visible_mesh(emitter, generation)?
            {
                continue;
            }
            if !matches!(template.drawing.style, Style::Billboard)
                || !matches!(template.drawing.shader, super::Shader::Alpha)
            {
                return Err("expected the authored alpha billboard particle system".into());
            }
            let (_, mesh, _, _, transform) = self
                .visuals
                .iter()
                .find(|(visual, ..)| visual.system == emitter.id && visual.generation == generation)
                .ok_or("attached particle mesh vanished")?;
            let mesh = self
                .meshes
                .get(&mesh.0)
                .ok_or("attached particle mesh vanished")?;
            let Some(VertexAttributeValues::Float32x3(points)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                return Err("attached particle positions absent".into());
            };
            let Some(VertexAttributeValues::Float32x4(colors)) =
                mesh.attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                return Err("attached particle colors absent".into());
            };
            if points.len() != emitter.particles.len() * 4 || points.len() != colors.len() {
                return Err("attached particle mesh lost its authored quad ordering".into());
            }
            for (quad, colors) in points.chunks_exact(4).zip(colors.chunks_exact(4)) {
                if colors[0][3] > 0.0
                    && project_quad(quad, transform, camera)
                        .is_some_and(|bounds| clear_quad(bounds, viewport, obstruction))
                {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    pub fn actor_fx(
        &self,
        name: &str,
        frame: u64,
        generation: u32,
    ) -> Result<bool, Box<dyn Error>> {
        let list = *self
            .particles
            .actor_fx
            .get(name)
            .ok_or("missing original actor FX binding")?;
        let mut checked = 0;
        for nugget in &self.particles.lists[list] {
            let Nugget::Particle { template, .. } = nugget else {
                continue;
            };
            let visible = self
                .particles
                .emitters
                .iter()
                .filter(|emitter| {
                    emitter.template == *template
                        && emitter
                            .particles
                            .iter()
                            .any(|particle| particle.born == frame)
                })
                .try_fold(false, |visible, emitter| {
                    Ok::<_, Box<dyn Error>>(visible || self.visible_mesh(emitter, generation)?)
                })?;
            if !visible {
                return Ok(false);
            }
            checked += 1;
        }
        if checked == 0 {
            return Err("actor FX has no original particle nuggets".into());
        }
        Ok(true)
    }

    pub(crate) fn actor_fx_diagnostic(
        &self,
        name: &str,
        frame: u64,
        generation: u32,
    ) -> Result<String, Box<dyn Error>> {
        let list = *self
            .particles
            .actor_fx
            .get(name)
            .ok_or("missing original actor FX binding")?;
        let mut nuggets = Vec::new();
        for nugget in &self.particles.lists[list] {
            let Nugget::Particle { template, .. } = nugget else {
                continue;
            };
            let rules = &self.particles.templates[*template];
            let mut emitters = Vec::new();
            for emitter in self
                .particles
                .emitters
                .iter()
                .filter(|emitter| emitter.template == *template)
                .rev()
                .take(8)
            {
                let births = emitter.particles.iter().map(|particle| particle.born);
                let earliest = births.clone().min();
                let latest = births.max();
                let exact = emitter
                    .particles
                    .iter()
                    .any(|particle| particle.born == frame);
                emitters.push((
                    emitter.id,
                    emitter.delay,
                    emitter.particles.len(),
                    earliest,
                    latest,
                    exact,
                    self.visible_mesh(emitter, generation)?,
                ));
            }
            nuggets.push(format!(
                "template={} source_initial_delay=({},{}), emitter(id,current_delay,count,first_birth,last_birth,exact_event_birth,visible)={emitters:?}",
                rules.name, rules.initial_delay.low, rules.initial_delay.high
            ));
        }
        Ok(format!(
            "effect={name} event_frame={frame} requested_generation={generation} particle_generation={} particle_frame={:?} processed={:?}; emitter_creation_frame=not_retained; newest_candidates_per_template_limit=8; {nuggets:?}",
            self.particles.generation, self.particles.frame, self.particles.processed
        ))
    }

    pub fn rifle(
        &self,
        type_index: usize,
        veterancy: u8,
        frame: u64,
        generation: u32,
    ) -> Result<bool, Box<dyn Error>> {
        self.weapon_fire(type_index, 0, veterancy, frame, generation)
    }

    pub fn weapon_fire(
        &self,
        type_index: usize,
        weapon_index: usize,
        veterancy: u8,
        frame: u64,
        generation: u32,
    ) -> Result<bool, Box<dyn Error>> {
        let list = self.particles.bindings[type_index][weapon_index]
            .as_ref()
            .and_then(|binding| binding.fire[usize::from(veterancy == 3)])
            .ok_or("weapon has no authored firing FX list")?;
        let mut count = 0;
        for nugget in &self.particles.lists[list] {
            let Nugget::Particle { template, .. } = nugget else {
                continue;
            };
            let Some(emitter) = self.particles.emitters.iter().find(|emitter| {
                emitter.template == *template
                    && emitter
                        .particles
                        .iter()
                        .any(|particle| particle.born == frame)
            }) else {
                return Ok(false);
            };
            if !self.visible_mesh(emitter, generation)? {
                return Ok(false);
            }
            count += 1;
        }
        if count == 0 {
            return Err("weapon firing list contained no authored particles".into());
        }
        eprintln!(
            "Original weapon particles rendered: {count} authored firing effects at frame {frame}"
        );
        Ok(true)
    }

    pub fn weapon_fire_above_hud(
        &self,
        source: (usize, usize, u8),
        frame: u64,
        generation: u32,
        view: ((&Camera, &GlobalTransform), Rect),
    ) -> Result<bool, Box<dyn Error>> {
        let (type_index, weapon_index, veterancy) = source;
        if !self.weapon_fire(type_index, weapon_index, veterancy, frame, generation)? {
            return Ok(false);
        }
        let list = self.particles.bindings[type_index][weapon_index]
            .as_ref()
            .and_then(|binding| binding.fire[usize::from(veterancy == 3)])
            .ok_or("weapon has no authored firing FX list")?;
        let ((camera, camera_transform), viewport) = view;
        for nugget in &self.particles.lists[list] {
            let Nugget::Particle { template, .. } = nugget else {
                continue;
            };
            let emitter = self
                .particles
                .emitters
                .iter()
                .find(|emitter| {
                    emitter.template == *template
                        && emitter
                            .particles
                            .iter()
                            .any(|particle| particle.born == frame)
                })
                .ok_or("checked weapon emitter disappeared")?;
            if matches!(
                self.particles.templates[emitter.template].drawing.style,
                Style::Smudge
            ) {
                let Some((mesh, range)) = self.smudge_mesh(emitter.id, generation) else {
                    return Ok(false);
                };
                let Some(VertexAttributeValues::Float32x3(points)) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    return Err("smudge positions absent".into());
                };
                if points[range].iter().any(|point| {
                    !camera
                        .world_to_viewport(camera_transform, Vec3::from_array(*point))
                        .is_ok_and(|position| viewport.contains(position))
                }) {
                    return Ok(false);
                }
                continue;
            }
            let (_, handle, _, _, transform) = self
                .visuals
                .iter()
                .find(|(visual, ..)| visual.system == emitter.id && visual.generation == generation)
                .ok_or("checked weapon particle drawable disappeared")?;
            let mesh = self
                .meshes
                .get(&handle.0)
                .ok_or("checked weapon particle mesh disappeared")?;
            let Some(VertexAttributeValues::Float32x3(points)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                return Err("weapon particle mesh has no original positions".into());
            };
            if points.is_empty()
                || points.iter().any(|point| {
                    !camera
                        .world_to_viewport(
                            camera_transform,
                            transform.transform_point(Vec3::from_array(*point)),
                        )
                        .is_ok_and(|position| position.is_finite() && viewport.contains(position))
                })
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub fn jammed_missile(&self, projectile: u64, generation: u32) -> Result<bool, Box<dyn Error>> {
        for emitter in &self.particles.emitters {
            if matches!(emitter.fire_attachment, Some(super::fire::Attachment::Projectile(id)) if id == projectile)
                && self.particles.templates[emitter.template].name == "SparksMedium"
                && self.visible_mesh(emitter, generation)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn missile(&self, projectile: u64, generation: u32) -> Result<bool, Box<dyn Error>> {
        let Some(master) = self
            .particles
            .emitters
            .iter()
            .find(|emitter| emitter.attachment == Some(projectile))
        else {
            // The headless setup's first shot can precede the client FX stream.
            // Wait for another ordinary shot; never synthesize its birth event.
            return Ok(false);
        };
        let template = &self.particles.templates[master.template];
        if !matches!(template.drawing.style, Style::Streak) {
            return Err("launcher exhaust did not use its authored STREAK template".into());
        }
        let Some(slave) = self
            .particles
            .emitters
            .iter()
            .find(|emitter| Some(emitter.id) == master.slave)
        else {
            return Ok(false);
        };
        if Some(slave.template) != template.slave || !slave.master {
            return Err("missile flare does not match the authored exhaust slave".into());
        }
        if master.particles.len() < 2
            || !self.visible_mesh(master, generation)?
            || !self.visible_mesh(slave, generation)?
        {
            return Ok(false);
        }
        eprintln!(
            "Original missile particles rendered: projectile {projectile}, {} STREAK ({} particles) and {} slave flare",
            template.name,
            master.particles.len(),
            self.particles.templates[slave.template].name
        );
        Ok(true)
    }

    pub fn disabled(&self, target: usize, generation: u32) -> Result<bool, Box<dyn Error>> {
        for emitter in &self.particles.emitters {
            if emitter
                .object_attachment
                .as_ref()
                .is_none_or(|(id, _)| *id != target)
            {
                continue;
            }
            let template = &self.particles.templates[emitter.template];
            if template.name != "DisabledEffectBinaryShower0" {
                return Err("disable FX used an unexpected original template".into());
            }
            let Some(slave) = self
                .particles
                .emitters
                .iter()
                .find(|other| Some(other.id) == emitter.slave)
            else {
                continue;
            };
            if Some(slave.template) != template.slave || !slave.master {
                return Err("disable shower lost its original binary slave".into());
            }
            // Capture after the authored green ramp reaches a clearly visible
            // value, rather than accepting the nearly black birth frame.
            if emitter
                .particles
                .iter()
                .any(|particle| particle.color[1] >= 0.5)
                && self.visible_mesh(emitter, generation)?
                && self.visible_mesh(slave, generation)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn smudge_mesh(&self, system: u64, generation: u32) -> Option<(&Mesh, std::ops::Range<usize>)> {
        self.smudges.iter().find_map(|(visual, mesh, visible)| {
            if visual.generation != generation || !visible.get() {
                return None;
            }
            let range = visual
                .ranges
                .iter()
                .find(|(id, _)| *id == system)?
                .1
                .clone();
            Some((self.meshes.get(&mesh.0)?, range))
        })
    }

    fn visible_mesh(&self, emitter: &Emitter, generation: u32) -> Result<bool, Box<dyn Error>> {
        if matches!(
            self.particles.templates[emitter.template].drawing.style,
            Style::Smudge
        ) {
            let Some((mesh, range)) = self.smudge_mesh(emitter.id, generation) else {
                return Ok(false);
            };
            let Some(VertexAttributeValues::Float32x4(colors)) =
                mesh.attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                return Err("smudge colors absent".into());
            };
            return Ok(colors[range].iter().any(|color| color[3] > 0.0));
        }
        let Some((_, mesh, material, visible, _)) = self
            .visuals
            .iter()
            .find(|(visual, ..)| visual.system == emitter.id && visual.generation == generation)
        else {
            return Ok(false);
        };
        if !visible.get() {
            return Ok(false);
        }
        let (Some(mesh), Some(material)) =
            (self.meshes.get(&mesh.0), self.materials.get(&material.0))
        else {
            return Ok(false);
        };
        let template = &self.particles.templates[emitter.template];
        check_mesh(mesh)?;
        check_material(material, template)?;
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            return Err("checked particle mesh lost its source colors".into());
        };
        if !matches!(template.drawing.shader, super::Shader::AlphaTest)
            && !colors.iter().any(|color| {
                color[..3].iter().any(|&component| component > 0.0)
                    && (!matches!(template.drawing.shader, super::Shader::Alpha) || color[3] > 0.0)
            })
        {
            return Ok(false);
        }
        let texture = self.particles.textures[template.texture]
            .handle
            .as_ref()
            .ok_or("rendered particle has no loaded original texture")?;
        if material.texture.as_ref() != Some(texture) || self.images.get(texture).is_none() {
            return Err("particle material does not use its loaded original texture".into());
        }
        Ok(true)
    }
}

fn projected_points_visible(
    points: &[[f32; 3]],
    transform: &GlobalTransform,
    ((camera, camera_transform), viewport): ((&Camera, &GlobalTransform), Rect),
    uncovered: impl Fn(Vec2) -> bool,
) -> bool {
    !points.is_empty()
        && points.iter().all(|point| {
            camera
                .world_to_viewport(
                    camera_transform,
                    transform.transform_point(Vec3::from_array(*point)),
                )
                .is_ok_and(|screen| {
                    screen.is_finite() && viewport.contains(screen) && uncovered(screen)
                })
        })
}

fn transformed_missile_center(parts: [(&[[f32; 3]], &GlobalTransform); 2]) -> Option<Vec3> {
    let mut minimum = Vec3::splat(f32::INFINITY);
    let mut maximum = Vec3::splat(f32::NEG_INFINITY);
    for (points, transform) in parts {
        if points.is_empty() {
            return None;
        }
        for point in points {
            let world = transform.transform_point(Vec3::from_array(*point));
            if !world.is_finite() {
                return None;
            }
            minimum = minimum.min(world);
            maximum = maximum.max(world);
        }
    }
    Some((minimum + maximum) * 0.5)
}

// The source exhaust retains historical launch positions for its authored
// lifetime. Only the moving flare/head must clear the complete aircraft body.
fn projected_missile_visible(
    [exhaust, head]: [(&[[f32; 3]], &GlobalTransform); 2],
    view: ((&Camera, &GlobalTransform), Rect),
    aircraft: Rect,
    uncovered: impl Fn(Vec2) -> bool,
) -> bool {
    projected_points_visible(exhaust.0, exhaust.1, view, &uncovered)
        && projected_points_visible(head.0, head.1, view, uncovered)
        && projected_clear_of_body(head.0, head.1, view.0, aircraft)
}

fn projected_clear_of_body(
    points: &[[f32; 3]],
    transform: &GlobalTransform,
    camera: (&Camera, &GlobalTransform),
    aircraft: Rect,
) -> bool {
    // In-viewport particles can still be hidden beneath their firing aircraft.
    // Use the real posed body's projected bounds, with no guessed delay or inset.
    project_quad(points, transform, camera).is_some_and(|bounds| {
        bounds.max.cmple(aircraft.min).any() || bounds.min.cmpge(aircraft.max).any()
    })
}

fn project_quad(
    quad: &[[f32; 3]],
    transform: &GlobalTransform,
    camera: (&Camera, &GlobalTransform),
) -> Option<Rect> {
    let project = |point| {
        camera
            .0
            .world_to_viewport(camera.1, transform.transform_point(Vec3::from_array(point)))
            .ok()
    };
    let (first, rest) = quad.split_first()?;
    let first = project(*first)?;
    rest.iter()
        .try_fold(Rect::from_corners(first, first), |mut bounds, point| {
            let point = project(*point)?;
            bounds.min = bounds.min.min(point);
            bounds.max = bounds.max.max(point);
            Some(bounds)
        })
}

fn clear_quad(quad: Rect, viewport: Rect, obstruction: Option<Rect>) -> bool {
    let viewport = viewport.inflate(-12.0);
    viewport.contains(quad.min)
        && viewport.contains(quad.max)
        && obstruction.is_none_or(|bounds| {
            quad.max.cmple(bounds.min).any() || quad.min.cmpge(bounds.max).any()
        })
}

fn mature_color_at(emitter: &Emitter, template: &Template, center: [f32; 2], now: u64) -> bool {
    let [x, y, _] = emitter.transform.position;
    // The additive poison particle starts black, brightens at Color2, and
    // goes dark at Color3. FXList offsets Z without moving the field center.
    let rise = u64::from(template.color[1].frame);
    let fade = u64::from(template.color[2].frame);
    [x, y].map(f32::to_bits) == center.map(f32::to_bits)
        && emitter.particles.iter().any(|particle| {
            now.checked_sub(particle.born)
                .is_some_and(|age| (rise..fade).contains(&age))
        })
}

const fn check_material(
    material: &SourceMaterial,
    template: &Template,
) -> Result<(), &'static str> {
    let blend = match template.drawing.shader {
        super::Shader::Additive => matches!(material.alpha_mode, AlphaMode::Add),
        super::Shader::Alpha => matches!(material.alpha_mode, AlphaMode::Blend),
        super::Shader::AlphaTest => matches!(material.alpha_mode, AlphaMode::Mask(_)),
    };
    let tested = matches!(template.drawing.shader, super::Shader::AlphaTest);
    if material.parameters.vertex_diffuse != 3
        || material.double_sided == tested
        || material.depth_write != tested
        || material.parameters.primary_gradient != if tested { 0 } else { 1 }
        || material.parameters.alpha_test.to_bits()
            != if tested {
                (96.0_f32 / 255.0).to_bits()
            } else {
                (-1.0_f32).to_bits()
            }
        || material.depth_compare.is_some()
        || !blend
    {
        return Err("particle fixed-function material differs from its authored draw mode");
    }
    Ok(())
}

fn check_mesh(mesh: &Mesh) -> Result<(), &'static str> {
    let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return Err("particle mesh has no positions");
    };
    let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
        return Err("particle mesh has no original texture coordinates");
    };
    let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
    else {
        return Err("particle mesh has no source vertex colors");
    };
    if points.len() < 4
        || uv.len() != points.len()
        || colors.len() != points.len()
        || !points.iter().flatten().all(|value| value.is_finite())
        || !uv.iter().flatten().all(|value| value.is_finite())
        || !colors.iter().flatten().all(|value| value.is_finite())
    {
        return Err("particle mesh has invalid geometry, texture coordinates or colors");
    }
    if mesh.indices().is_none_or(|indices| {
        indices.len() < 6
            || !indices.len().is_multiple_of(3)
            || indices.iter().any(|index| index >= points.len())
    }) {
        return Err("particle mesh has invalid triangle indices");
    }
    Ok(())
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/particles/inspection/installed_tests.rs"
));

#[cfg(test)]
mod tests {
    use super::{
        check_mesh, clear_quad, mature_color_at, projected_clear_of_body, projected_points_visible,
    };
    use bevy::{
        asset::RenderAssetUsages, mesh::Indices, prelude::*,
        render::render_resource::PrimitiveTopology,
    };

    #[test]
    fn missile_focus_uses_both_actual_transformed_mesh_extents() {
        let trail = [
            [-1.0, 24.0, -18.0],
            [1.0, 24.0, -18.0],
            [1.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0],
        ];
        let head = [
            [-1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 2.0, 0.0],
            [-1.0, 2.0, 0.0],
        ];
        let tail_transform = GlobalTransform::from_translation(Vec3::new(0.0, -20.0, 18.0));
        let head_transform = GlobalTransform::from_translation(Vec3::new(0.0, 4.0, 0.0));
        assert_eq!(
            super::transformed_missile_center([
                (&trail, &tail_transform),
                (&head, &head_transform)
            ]),
            Some(Vec3::new(0.0, -7.0, 9.0))
        );
        assert_eq!(
            super::transformed_missile_center([(&[], &tail_transform), (&head, &head_transform)]),
            None
        );
    }

    #[test]
    fn missile_geometry_must_project_inside_the_actual_uncovered_camera() {
        use bevy::camera::{CameraProjection, ComputedCameraValues, RenderTargetInfo};
        // Four f32 rounding steps below 1,000 pixels permit less than 0.0005 px.
        // The independently specified pixel positions must still round exactly.
        const PROJECTION_ROUNDING_PIXELS: f32 = 4.0 * f32::EPSILON * 1_000.0;
        let projection = PerspectiveProjection {
            aspect_ratio: 2.0,
            fov: std::f32::consts::FRAC_PI_2,
            ..default()
        };
        let camera = Camera {
            computed: ComputedCameraValues {
                clip_from_view: projection.get_clip_from_view(),
                target_info: Some(RenderTargetInfo {
                    physical_size: UVec2::new(800, 400),
                    scale_factor: 1.0,
                }),
                ..default()
            },
            ..default()
        };
        let transform = GlobalTransform::IDENTITY;
        let viewport = camera.logical_viewport_rect().unwrap();
        let points = [[-0.1, 0.1, -1.0], [0.1, 0.1, -1.0], [0.1, -0.1, -1.0]];
        let view = ((&camera, &transform), viewport);
        let expected = [
            Vec2::new(380.0, 180.0),
            Vec2::new(420.0, 180.0),
            Vec2::new(420.0, 220.0),
        ];
        for (point, expected) in points.iter().zip(expected) {
            let actual = camera
                .world_to_viewport(&transform, Vec3::from_array(*point))
                .unwrap();
            assert!(actual.abs_diff_eq(expected, PROJECTION_ROUNDING_PIXELS));
            assert_eq!(actual.round(), expected);
        }
        let aircraft = Rect::new(370.0, 170.0, 430.0, 230.0);
        assert!(!projected_clear_of_body(
            &points,
            &transform,
            (&camera, &transform),
            aircraft
        ));
        let separated = GlobalTransform::from_translation(Vec3::new(0.5, 0.0, 0.0));
        assert!(projected_clear_of_body(
            &points,
            &separated,
            (&camera, &transform),
            aircraft
        ));
        // Every vertex outside the body is insufficient: the strip can span it.
        let crossing = [[-0.3, 0.0, -1.0], [0.3, 0.0, -1.0], [0.3, 0.1, -1.0]];
        assert!(!projected_clear_of_body(
            &crossing,
            &transform,
            (&camera, &transform),
            aircraft
        ));
        assert!(projected_points_visible(&points, &transform, view, |_| {
            true
        }));
        assert!(!projected_points_visible(
            &points,
            &GlobalTransform::from_translation(Vec3::new(3.0, 0.0, 0.0)),
            view,
            |_| true
        ));
        assert!(!projected_points_visible(
            &points,
            &transform,
            view,
            |point| point.y < 200.0
        ));
        assert!(!projected_points_visible(
            &points,
            &GlobalTransform::from_translation(Vec3::new(0.0, 0.0, 2.0)),
            view,
            |_| true
        ));
        assert!(!projected_points_visible(&[], &transform, view, |_| true));
    }

    #[test]
    fn missile_head_clears_aircraft_while_original_historical_trail_can_cross_it() {
        use bevy::camera::{CameraProjection, ComputedCameraValues, RenderTargetInfo};
        let projection = PerspectiveProjection {
            aspect_ratio: 2.0,
            fov: std::f32::consts::FRAC_PI_2,
            ..default()
        };
        let camera = Camera {
            computed: ComputedCameraValues {
                clip_from_view: projection.get_clip_from_view(),
                target_info: Some(RenderTargetInfo {
                    physical_size: UVec2::new(800, 400),
                    scale_factor: 1.0,
                }),
                ..default()
            },
            ..default()
        };
        let transform = GlobalTransform::IDENTITY;
        let view = (
            (&camera, &transform),
            camera.logical_viewport_rect().unwrap(),
        );
        let aircraft = Rect::new(370.0, 170.0, 430.0, 230.0);
        let trail = [[-0.3, 0.0, -1.0], [0.6, 0.0, -1.0], [0.6, 0.1, -1.0]];
        let inside = [[-0.1, 0.1, -1.0], [0.1, 0.1, -1.0], [0.1, -0.1, -1.0]];
        let head_transform = GlobalTransform::from_translation(Vec3::new(0.5, 0.0, 0.0));
        let bounds = super::project_quad(&inside, &head_transform, view.0).unwrap();
        assert_eq!(bounds.min.round(), Vec2::new(480.0, 180.0));
        assert_eq!(bounds.max.round(), Vec2::new(520.0, 220.0));
        assert!(!projected_clear_of_body(
            &trail, &transform, view.0, aircraft
        ));
        let accepts = |head_transform: &GlobalTransform, hud_top| {
            super::projected_missile_visible(
                [(&trail, &transform), (&inside, head_transform)],
                view,
                aircraft,
                |point| point.y < hud_top,
            )
        };
        assert!(!accepts(&transform, 400.0));
        assert!(accepts(&head_transform, 400.0));
        assert!(!accepts(&head_transform, 200.0));
        assert!(!accepts(
            &GlobalTransform::from_translation(Vec3::new(3.0, 0.0, 0.0)),
            400.0
        ));
    }

    #[test]
    fn missile_projection_preserves_offset_viewport_at_double_density() {
        use bevy::camera::{CameraProjection, ComputedCameraValues, RenderTargetInfo};
        // The same subpixel f32 rounding bound as the ordinary viewport contract.
        const PROJECTION_ROUNDING_PIXELS: f32 = 4.0 * f32::EPSILON * 1_000.0;
        let projection = PerspectiveProjection {
            aspect_ratio: 2.0,
            fov: std::f32::consts::FRAC_PI_2,
            ..default()
        };
        let transform = GlobalTransform::IDENTITY;
        let points = [[-0.1, 0.1, -1.0], [0.1, 0.1, -1.0], [0.1, -0.1, -1.0]];
        let scaled = Camera {
            viewport: Some(bevy::camera::Viewport {
                physical_position: UVec2::new(200, 100),
                physical_size: UVec2::new(1600, 800),
                ..default()
            }),
            computed: ComputedCameraValues {
                clip_from_view: projection.get_clip_from_view(),
                target_info: Some(RenderTargetInfo {
                    physical_size: UVec2::new(2000, 1200),
                    scale_factor: 2.0,
                }),
                ..default()
            },
            ..default()
        };
        assert_eq!(
            scaled.logical_viewport_rect().unwrap(),
            Rect::new(100.0, 50.0, 900.0, 450.0)
        );
        let expected = [
            Vec2::new(480.0, 230.0),
            Vec2::new(520.0, 230.0),
            Vec2::new(520.0, 270.0),
        ];
        for (point, expected) in points.iter().zip(expected) {
            let actual = scaled
                .world_to_viewport(&transform, Vec3::from_array(*point))
                .unwrap();
            assert!(actual.abs_diff_eq(expected, PROJECTION_ROUNDING_PIXELS));
            assert_eq!(actual.round(), expected);
        }
    }

    #[test]
    fn actual_paper_bounds_must_clear_the_bomber_and_the_uncovered_viewport() {
        let rect = |min: [f32; 2], max: [f32; 2]| {
            Rect::from_corners(Vec2::from_array(min), Vec2::from_array(max))
        };
        let viewport = rect([0.0, 0.0], [200.0, 140.0]);
        let bomber = Some(rect([60.0, 30.0], [120.0, 90.0]));
        assert!(clear_quad(
            rect([132.0, 42.0], [146.0, 50.0]),
            viewport,
            bomber
        ));
        assert!(!clear_quad(
            rect([116.0, 42.0], [130.0, 50.0]),
            viewport,
            bomber
        ));
        assert!(!clear_quad(
            rect([132.0, 120.0], [146.0, 134.0]),
            viewport,
            bomber
        ));
    }

    #[test]
    fn scud_plume_observation_requires_original_color_rise_at_the_actual_center() {
        use crate::effects::particles::{
            ColorKey, Pose,
            tests::{system, template},
        };
        let mut poison = template("PoisonFieldLarge");
        poison.lifetime.low = 60.0;
        poison.lifetime.high = 60.0;
        poison.color[0] = ColorKey {
            value: [0.0; 3],
            frame: 0,
        };
        poison.color[1] = ColorKey {
            value: [47.0, 202.0, 66.0].map(|value| value / 255.0),
            frame: 20,
        };
        poison.color[2] = ColorKey {
            value: [0.0; 3],
            frame: 60,
        };
        let mut particles = system(vec![poison]);
        let mut random = |_, high| high;
        particles.create(0, Pose::at([200.0, 300.0, 11.0]), None, &mut random);
        particles.logic(100, &mut random, &|_| 10.0);
        let emitter = &particles.emitters[0];
        assert_eq!(emitter.particles.len(), 1);
        let ready = |center, now| mature_color_at(emitter, &particles.templates[0], center, now);
        assert!(!ready([200.0, 300.0], 119));
        assert!(ready([200.0, 300.0], 120));
        assert!(!ready([200.0, 302.0], 120));
        assert!(!ready([200.0, 300.0], 160));
    }

    fn quad() -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD,
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; 4])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0; 4]; 4])
        .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
    }

    #[test]
    fn rendered_acceptance_rejects_nonfinite_vertices_and_invalid_triangles() {
        assert!(check_mesh(&quad()).is_ok());
        let mut mesh = quad();
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[f32::NAN, 0.0, 0.0]; 4]);
        assert!(check_mesh(&mesh).is_err());
        let mut mesh = quad();
        mesh.insert_indices(Indices::U32(vec![0, 1, 2, 0, 2, 4]));
        assert!(check_mesh(&mesh).is_err());
    }
}

#[cfg(all(test, local_validation))]
mod cleanup_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/particles/inspection/cleanup_tests.rs"
    ));
}

#[cfg(all(test, local_validation))]
mod collapse_delay_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/particles/inspection/collapse_delay_tests.rs"
    ));
}
