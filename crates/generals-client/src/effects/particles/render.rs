use super::{Emitter, Particles, Shader, Style, Template, streak, volume};
use crate::content::world_data::{RENDER_TO_SOURCE, SOURCE_TO_RENDER};
use crate::render::source_material::ALPHA_TEST_THRESHOLD;
use crate::{playtest::Match, playtest_view::WorldCamera, render::source_material::SourceMaterial};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, RenderLayers},
    mesh::Indices,
    prelude::*,
    render::render_resource::PrimitiveTopology,
};

// W3DParticleSys.h MAX_POINTS_PER_GROUP: streaks and volumes cannot batch.
const MAX_UNBATCHED_PARTICLES: usize = 512;

#[cfg(all(test, local_validation))]
mod equivalence {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/particles/render/equivalence.rs"
    ));
}
mod geometry;
#[cfg(test)]
mod upload_tests;
#[cfg(all(test, local_validation))]
mod upload_usage_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/particles/render/upload_usage_tests.rs"
    ));
}

#[derive(Clone)]
pub struct MeshSection {
    pub vertices: std::ops::Range<usize>,
    pub triangles: std::ops::Range<usize>,
}

#[derive(Component)]
pub struct ParticleVisual {
    pub system: u64,
    pub(crate) draw_order: u64,
    pub(crate) batchable: bool,
    pub(crate) ground_aligned: bool,
    pub(crate) points: usize,
    pub(crate) batch_barrier: u64,
    pub(crate) sections: Vec<MeshSection>,
    pub generation: u32,
    pub(crate) bounded: bool,
}

pub fn update(
    mut commands: Commands,
    battle: Res<Match>,
    mut particles: ResMut<Particles>,
    time: Res<Time<Fixed>>,
    camera: Single<(&Transform, &Projection), With<WorldCamera>>,
    mut resources: RenderResources,
    visuals: Query<(Entity, &ParticleVisual, &Mesh3d)>,
) {
    let _span = resources
        .timings
        .as_deref()
        .map(|timings| timings.span("particles"));
    let battle = battle.into_inner();
    let (camera, projection) = camera.into_inner();
    let Projection::Perspective(projection) = projection else {
        return;
    };
    let bounds = resources.terrain.particle_view_bounds(camera, projection);
    let time = time.into_inner();
    advance_render(&mut particles, time, battle.started);
    upload_textures(&mut particles, &mut resources.images);
    let inverse = camera.compute_affine().inverse();
    let world = camera.compute_affine();
    cull(&mut particles, &bounds);
    let active: std::collections::BTreeSet<_> = particles
        .emitters
        .iter()
        .filter(|emitter| emitter.particles.iter().any(|particle| !particle.culled))
        .map(|emitter| emitter.id)
        .collect();
    let mut existing = std::collections::BTreeMap::new();
    for (entity, visual, mesh) in &visuals {
        if !battle.started
            || visual.generation != battle.generation
            || !active.contains(&visual.system)
        {
            commands.entity(entity).despawn();
            resources.meshes.remove(&mesh.0);
        } else {
            existing.insert(visual.system, (entity, mesh.0.clone()));
        }
    }
    if !battle.started {
        return;
    }
    upload_materials(&mut particles, &mut resources.materials);
    let mut reported = std::mem::take(&mut particles.reported_streak);
    let mut batch_barrier = 0;
    let mut prior_key = None;
    for (draw_order, emitter) in particles.emitters.iter().enumerate() {
        if !emitter.particles.iter().any(|particle| !particle.culled) {
            continue;
        }
        let template = &particles.templates[emitter.template];
        if matches!(template.drawing.style, Style::Smudge) {
            continue;
        }
        let batchable = matches!(template.drawing.style, Style::Billboard);
        let key = (
            template.texture,
            template.drawing.shader.index(),
            template.drawing.ground_aligned,
        );
        if !batchable || prior_key != Some(key) {
            batch_barrier += 1;
        }
        prior_key = batchable.then_some(key);
        let (mesh, sections) = match mesh_parts(emitter, template, inverse, world) {
            Ok(mesh) => mesh,
            Err(error) => {
                if reported.insert(emitter.template) {
                    warn!("Particle {}: {error}", template.name);
                }
                if let Some((entity, handle)) = existing.get(&emitter.id) {
                    commands.entity(*entity).despawn();
                    resources.meshes.remove(handle);
                }
                continue;
            }
        };
        let visible_count = emitter
            .particles
            .iter()
            .filter(|particle| !particle.culled)
            .count();
        let visual = ParticleVisual {
            system: emitter.id,
            draw_order: u64::try_from(draw_order).expect("particle system draw ordinal"),
            batchable: matches!(template.drawing.style, Style::Billboard),
            ground_aligned: template.drawing.ground_aligned,
            points: visible_count,
            batch_barrier,
            sections,
            generation: battle.generation,
            bounded: matches!(template.drawing.style, Style::Streak) && visible_count > 1,
        };
        publish(
            &mut commands,
            &mut resources.meshes,
            existing.get(&emitter.id),
            visual,
            mesh,
            RenderLayers::layer(render_layer(&template.drawing, visible_count)),
            particles.textures[template.texture].materials[template.drawing.shader.index()]
                .as_ref(),
        );
    }
    particles.reported_streak = reported;
}

fn publish(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    existing: Option<&(Entity, Handle<Mesh>)>,
    visual: ParticleVisual,
    mesh: Mesh,
    layer: RenderLayers,
    material: Option<&Handle<SourceMaterial>>,
) {
    if let Some((entity, handle)) = existing {
        commands.entity(*entity).insert((visual, layer));
        geometry::update(meshes, handle, mesh);
    } else {
        let material = material.expect("active particle material uploaded").clone();
        commands.spawn((
            visual,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material),
            Transform::IDENTITY,
            layer,
            NoFrustumCulling,
        ));
    }
}

fn advance_render(particles: &mut Particles, time: &Time<Fixed>, started: bool) {
    let phase = if started {
        time.overstep_fraction().clamp(0.0, 1.0)
    } else {
        0.0
    };
    if phase > particles.phase {
        let step = phase - particles.phase;
        particles.draw(step);
        particles.phase = phase;
    }
}

fn cull(particles: &mut Particles, bounds: &crate::world::terrain::ParticleViewBounds) {
    let mut field_count = 0;
    for emitter in &mut particles.emitters {
        for particle in &mut emitter.particles {
            particle.culled = !bounds.contains(particle.position, particle.size);
        }
    }
    for emitter in &particles.emitters {
        let template = &particles.templates[emitter.template];
        if template.priority == super::admission::AREA_EFFECT
            && template.drawing.ground_aligned
            && !matches!(template.drawing.style, Style::Smudge)
        {
            let cap = if matches!(template.drawing.style, Style::Streak | Style::Volume(_)) {
                MAX_UNBATCHED_PARTICLES
            } else {
                usize::MAX
            };
            field_count += emitter
                .particles
                .iter()
                .filter(|particle| !particle.culled)
                .take(cap)
                .count();
        }
    }
    particles.field_particle_count = field_count;
}

// PointGroupClass::Render / RenderVolumeParticle and SegLineRenderer::Render.
const fn render_layer(drawing: &super::Drawing, points: usize) -> usize {
    let line = matches!(drawing.style, Style::Streak) && points > 1;
    let volume = matches!(drawing.style, Style::Volume(depth) if depth > 1);
    if matches!(drawing.shader, Shader::AlphaTest) || drawing.ground_aligned && !line && !volume {
        7
    } else {
        3
    }
}

fn upload_materials(particles: &mut Particles, materials: &mut Assets<SourceMaterial>) {
    for emitter in &particles.emitters {
        if emitter.particles.is_empty() {
            continue;
        }
        let template = &particles.templates[emitter.template];
        if matches!(template.drawing.style, Style::Smudge) {
            continue;
        }
        let texture = &mut particles.textures[template.texture];
        let slot = &mut texture.materials[template.drawing.shader.index()];
        if slot.is_some() {
            continue;
        }
        let mut material = SourceMaterial::new(
            [0.0; 3],
            [0.0; 3],
            [0.0; 3],
            1.0,
            match template.drawing.shader {
                Shader::Alpha => AlphaMode::Blend,
                Shader::Additive => AlphaMode::Add,
                Shader::AlphaTest => AlphaMode::Mask(ALPHA_TEST_THRESHOLD),
            },
            !matches!(template.drawing.shader, Shader::AlphaTest),
        );
        material.parameters.vertex_diffuse = 3;
        if matches!(template.drawing.shader, Shader::AlphaTest) {
            // ShaderClass::_PresetATestSpriteShader selects texture RGBA alone.
            material.parameters.primary_gradient = 0;
        }
        material.texture.clone_from(&texture.handle);
        *slot = Some(materials.add(material));
    }
}

fn upload_textures(particles: &mut Particles, images: &mut Assets<Image>) {
    for texture in &mut particles.textures {
        if let Some(mut image) = texture.image.take() {
            image.texture_descriptor.format = image.texture_descriptor.format.remove_srgb_suffix();
            texture.handle = Some(images.add(image));
        }
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct RenderResources<'w> {
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<SourceMaterial>>,
    images: ResMut<'w, Assets<Image>>,
    terrain: Res<'w, crate::world::terrain::Terrain>,
    timings: Option<Res<'w, crate::render::render_performance::Timings>>,
}

fn source(value: [f32; 3]) -> Vec3 {
    Vec3::new(value[0], value[2], -value[1]) * SOURCE_TO_RENDER
}

#[cfg(any(test, local_validation))]
pub(super) fn mesh(
    emitter: &Emitter,
    template: &Template,
    inverse: bevy::math::Affine3A,
    world: bevy::math::Affine3A,
) -> Result<Mesh, &'static str> {
    mesh_parts(emitter, template, inverse, world).map(|(mesh, _)| mesh)
}

fn mesh_parts(
    emitter: &Emitter,
    template: &Template,
    inverse: bevy::math::Affine3A,
    world: bevy::math::Affine3A,
) -> Result<(Mesh, Vec<MeshSection>), &'static str> {
    let cap = if matches!(template.drawing.style, Style::Streak | Style::Volume(_)) {
        MAX_UNBATCHED_PARTICLES
    } else {
        usize::MAX
    };
    let particles: Vec<_> = emitter
        .particles
        .iter()
        .filter(|particle| !particle.culled)
        .take(cap)
        .collect();
    let mut sections = Vec::new();
    let mut positions = Vec::new();
    let mut colors = Vec::new();
    let mut uv = Vec::new();
    let mut indices = Vec::new();
    if matches!(template.drawing.style, Style::Streak) && particles.len() > 1 {
        let mut start = 0;
        // Native STREAK_CHUNK_SIZE=128 with one shared endpoint between chunks.
        while start + 1 < particles.len() {
            let first_vertex = positions.len();
            let first_triangle = indices.len() / 3;
            let end = (start + 129).min(particles.len());
            let part = &particles[start..end];
            let mut points: Vec<_> = part
                .iter()
                .map(|p| inverse.transform_point3(source(p.position)))
                .collect();
            // Native chunking offsets positions only: widths, personalities and
            // output colors continue indexing the beginning of their arrays.
            let attributes = &particles[..part.len()];
            let widths: Vec<_> = attributes
                .iter()
                .map(|p| p.size * SOURCE_TO_RENDER)
                .collect();
            let personalities: Vec<_> = attributes.iter().map(|p| p.personality).collect();
            let strip = streak::geometry(&mut points, &widths, &personalities)?;
            let base = u32::try_from(positions.len()).map_err(|_| "particle mesh exceeds u32")?;
            for (i, point) in strip.vertices.into_iter().enumerate() {
                positions.push(world.transform_point3(point).to_array());
                let p = &attributes[(i / 2).min(attributes.len() - 1)];
                colors.push(if i / 2 == 0 {
                    [0.0; 4]
                } else {
                    rgba(p.color, p.alpha)
                });
            }
            uv.extend(strip.uv);
            indices.extend(strip.indices.into_iter().map(|i| i + base));
            sections.push(MeshSection {
                vertices: first_vertex..positions.len(),
                triangles: first_triangle..indices.len() / 3,
            });
            start = end - 1;
        }
    } else {
        let (depth, points) = match template.drawing.style {
            Style::Volume(depth) => (depth, particles.as_slice()),
            _ => (1, particles.as_slice()),
        };
        let camera = [
            world.translation.x * RENDER_TO_SOURCE,
            -world.translation.z * RENDER_TO_SOURCE,
            world.translation.y * RENDER_TO_SOURCE,
        ];
        for layer in 0..depth {
            let first_vertex = positions.len();
            let first_triangle = indices.len() / 3;
            for p in points {
                let position = if depth > 1 && !template.drawing.ground_aligned {
                    volume::position(p.position, camera, points[0].size, depth, layer)
                } else {
                    p.position
                };
                let base =
                    u32::try_from(positions.len()).map_err(|_| "particle mesh exceeds u32")?;
                positions.extend(quad(
                    p,
                    position,
                    template.drawing.ground_aligned,
                    inverse,
                    world,
                ));
                colors.extend([rgba(p.color, p.alpha); 4]);
                uv.extend([[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]);
                indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
            }
            sections.push(MeshSection {
                vertices: first_vertex..positions.len(),
                triangles: first_triangle..indices.len() / 3,
            });
        }
        // The shared SortingRenderer pool orders all volume triangles together
        // with other emitters, laser segments and sorted model surfaces.
    }
    // Layer 3 feeds the CPU shared triangle pool; direct sprites also upload to GPU.
    let usage = if render_layer(&template.drawing, particles.len()) == 3 {
        RenderAssetUsages::MAIN_WORLD
    } else {
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD
    };
    Ok((
        uploaded_mesh(positions, colors, uv, indices, usage),
        sections,
    ))
}

fn uploaded_mesh(
    positions: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    uv: Vec<[f32; 2]>,
    indices: Vec<u32>,
    usage: RenderAssetUsages,
) -> Mesh {
    let count = positions.len();
    Mesh::new(PrimitiveTopology::TriangleList, usage)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; count])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices))
}

fn quad(
    particle: &super::Particle,
    position: [f32; 3],
    ground_aligned: bool,
    inverse: bevy::math::Affine3A,
    world: bevy::math::Affine3A,
) -> [[f32; 3]; 4] {
    if ground_aligned {
        return ground_quad(position, particle.angle, particle.size)
            .map(|point| source(point).to_array());
    }
    let center = inverse.transform_point3(source(position));
    let (sine, cosine) = orientation(particle.angle);
    [[-0.5, 0.5], [-0.5, -0.5], [0.5, -0.5], [0.5, 0.5]].map(|[x, y]| {
        let xc = x * cosine;
        let ys = y * sine;
        let xs = x * sine;
        let yc = y * cosine;
        let offset = Vec3::new(xc - ys, xs + yc, 0.0) * (particle.size * SOURCE_TO_RENDER);
        world.transform_point3(center + offset).to_array()
    })
}

// PointGroupClass::QUADS_SIZE_ORIENT, nonbillboard branch. D3DX's row-vector
// rotation is read through WWMath's column-vector multiply, reversing Z rotation.
// Native ground quads have twice the billboard width and decode with /255.
fn ground_quad(position: [f32; 3], angle: f32, radius: f32) -> [[f32; 3]; 4] {
    let encoded = (angle * 255.0 / std::f32::consts::TAU)
        .trunc()
        .rem_euclid(256.0);
    let radians = encoded / 255.0 * 2.0 * std::f32::consts::PI;
    let (sine, cosine) = radians.sin_cos();
    let x = [cosine, -sine];
    let y = [sine, cosine];
    [
        [x[0] + y[0], x[1] + y[1]],
        [x[0] - y[0], x[1] - y[1]],
        [-(x[0] + y[0]), -(x[1] + y[1])],
        [-x[0] + y[0], -x[1] + y[1]],
    ]
    .map(|offset| {
        let scaled = offset.map(|component| component * radius);
        [
            position[0] + scaled[0],
            position[1] + scaled[1],
            position[2],
        ]
    })
}

fn rgba(color: [f32; 3], alpha: f32) -> [f32; 4] {
    let c = color.map(|v| (v.clamp(0.0, 1.0) * 255.0).trunc() / 255.0);
    [
        c[0],
        c[1],
        c[2],
        (alpha.clamp(0.0, 1.0) * 255.0).trunc() / 255.0,
    ]
}

// PointGroupClass::_Init builds one table by repeated float addition. Keep
// that order (angle * step would round differently), including the old
// non-finite fallback entry; finite simulation angles select entries 0..255.
static ORIENTATIONS: std::sync::LazyLock<[(f32, (f32, f32)); 257]> =
    std::sync::LazyLock::new(|| {
        let mut radians: f32 = 0.0;
        let step = std::f32::consts::TAU / 256.0;
        std::array::from_fn(|index| {
            let entry = (
                f32::from(u16::try_from(index).expect("orientation table index")),
                radians.sin_cos(),
            );
            radians += step;
            entry
        })
    });

fn orientation(angle: f32) -> (f32, f32) {
    let encoded = (angle * 255.0 / std::f32::consts::TAU)
        .trunc()
        .rem_euclid(256.0);
    let index = if encoded.is_nan() {
        256
    } else {
        ORIENTATIONS.partition_point(|&(index, _)| index < encoded)
    };
    ORIENTATIONS[index].1
}

#[cfg(test)]
mod tests {
    use super::orientation;

    #[test]
    fn ground_quads_keep_original_full_radius_and_world_plane_when_camera_rotates() {
        use super::{ground_quad, mesh};
        use crate::effects::particles::{
            Pose,
            tests::{system, template},
        };
        use bevy::{math::Affine3A, mesh::VertexAttributeValues, prelude::*};
        let expected = [
            [15.0, 25.0, 8.0],
            [15.0, 15.0, 8.0],
            [5.0, 15.0, 8.0],
            [5.0, 25.0, 8.0_f32],
        ];
        assert_eq!(
            ground_quad([10.0, 20.0, 8.0], 0.0, 5.0).map(|point| point.map(f32::to_bits)),
            expected.map(|point| point.map(f32::to_bits))
        );
        let mut rules = template("ground");
        rules.drawing.ground_aligned = true;
        let mut particles = system(vec![rules]);
        particles.create(0, Pose::at([10.0, 20.0, 8.0]), None, &mut |_, high| high);
        particles.logic(0, &mut |_, high| high, &|_| 0.0);
        let emitter = &particles.emitters[0];
        let rules = &particles.templates[0];
        let first = mesh(emitter, rules, Affine3A::IDENTITY, Affine3A::IDENTITY).unwrap();
        let camera = Affine3A::from_rotation_translation(
            Quat::from_euler(EulerRot::YXZ, 0.4, -0.7, 0.2),
            Vec3::new(5.0, 80.0, 40.0),
        );
        let second = mesh(emitter, rules, camera.inverse(), camera).unwrap();
        let Some(VertexAttributeValues::Float32x3(a)) = first.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions")
        };
        let Some(VertexAttributeValues::Float32x3(b)) = second.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions")
        };
        assert_eq!(
            a.iter()
                .map(|point| point.map(f32::to_bits))
                .collect::<Vec<_>>(),
            b.iter()
                .map(|point| point.map(f32::to_bits))
                .collect::<Vec<_>>()
        );
        assert!(
            a.iter()
                .all(|point| point[1].to_bits() == (8.0_f32 * 0.1).to_bits())
        );
    }

    #[test]
    fn native_table_matches_repeated_float_steps_at_wrapped_quantization_edges() {
        for angle in (-2048..=2048_i16)
            .map(|value| f32::from(value) * std::f32::consts::TAU / 1020.0)
            .chain([f32::NAN, f32::INFINITY, f32::NEG_INFINITY])
        {
            let encoded = (angle * 255.0 / std::f32::consts::TAU)
                .trunc()
                .rem_euclid(256.0);
            let mut radians: f32 = 0.0;
            for index in 0..256_u16 {
                if f32::from(index) >= encoded {
                    break;
                }
                radians += std::f32::consts::TAU / 256.0;
            }
            let expected = radians.sin_cos();
            let actual = orientation(angle);
            assert_eq!(
                (actual.0.to_bits(), actual.1.to_bits()),
                (expected.0.to_bits(), expected.1.to_bits())
            );
        }
    }
}

#[cfg(test)]
mod sorting_tests {
    use super::*;
    #[test]
    fn source_ground_point_groups_stay_immediate_but_real_streaks_and_volumes_sort() {
        let mut drawing = super::super::Drawing {
            style: Style::Billboard,
            shader: Shader::Alpha,
            ground_aligned: true,
        };
        assert_eq!(render_layer(&drawing, 4), 7);
        drawing.style = Style::Volume(1);
        assert_eq!(render_layer(&drawing, 4), 7);
        drawing.style = Style::Volume(2);
        assert_eq!(render_layer(&drawing, 4), 3);
        drawing.style = Style::Streak;
        assert_eq!(render_layer(&drawing, 1), 7);
        assert_eq!(render_layer(&drawing, 2), 3);
        drawing.shader = Shader::AlphaTest;
        assert_eq!(render_layer(&drawing, 2), 7);
        drawing.style = Style::Billboard;
        drawing.ground_aligned = false;
        drawing.shader = Shader::Additive;
        assert_eq!(render_layer(&drawing, 1), 3);
    }
}
