use super::{Frame, Kind, Paint, Settings, player_bits};
use crate::{
    models::model_shadows::ProjectileCaster,
    playtest::Match,
    playtest_view::{UnitVisual, WorldCamera, ghosts::NativeWorld},
    render::source_material::SourceMaterial,
};
use bevy::{
    mesh::{Indices, VertexAttributeValues},
    prelude::*,
};
use num_traits::ToPrimitive;
use std::{collections::BTreeMap, sync::Arc};

// GlobalData constructor and W3DScene's per-player stack arrays.
const MAX_VISIBLE_OBJECTS: usize = 512;
type Roots<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Children,
        Option<&'static UnitVisual>,
        Option<&'static NativeWorld>,
        Option<&'static ProjectileCaster>,
    ),
    Or<(With<UnitVisual>, With<NativeWorld>, With<ProjectileCaster>)>,
>;
type Leaves<'w, 's> = Query<
    'w,
    's,
    (
        &'static Mesh3d,
        &'static MeshMaterial3d<SourceMaterial>,
        &'static GlobalTransform,
        &'static InheritedVisibility,
        &'static ViewVisibility,
        Option<&'static crate::model_animation::AnimatedPart>,
        Option<&'static crate::models::model_render::RenderOrder>,
    ),
>;

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Inputs<'w> {
    settings: Res<'w, Settings>,
    scripts: Option<Res<'w, crate::world::shell_presentation::Settings>>,
    detail: Option<Res<'w, crate::settings::graphics_settings::GameLod>>,
    battle: Res<'w, Match>,
    meshes: Res<'w, Assets<Mesh>>,
    materials: Res<'w, Assets<SourceMaterial>>,
    casters: Option<Res<'w, crate::models::model_shadows::Casters>>,
}
struct Object {
    birth: u64,
    root: Entity,
    module: usize,
    owner: usize,
    kind: Kind,
    children: Vec<Entity>,
    structure: bool,
    safe: bool,
    translucent: bool,
}
fn gather(
    battle: &Match,
    roots: &Roots,
    leaves: &Leaves,
    materials: &Assets<SourceMaterial>,
    current: u32,
) -> Vec<Object> {
    let game = &battle.simulation;
    let mut objects = Vec::new();
    for (root, children, unit, world, projectile) in roots {
        let actor = if let Some(unit) = unit {
            if unit.generation != battle.generation {
                continue;
            }
            game.entities.get(unit.index)
        } else {
            projectile.and_then(|projectile| game.entities.get(projectile.object))
        };
        let flags = if let Some(actor) = actor {
            &game.catalog[actor.type_index].kind_of
        } else if let Some(object) = world.and_then(|world| game.map_object(world.index)) {
            &object.kind_of
        } else {
            continue;
        };
        let mut modules = BTreeMap::<usize, Vec<Entity>>::new();
        for child in children {
            let Ok(leaf) = leaves.get(*child) else {
                continue;
            };
            if !leaf.3.get() || !leaf.4.get() {
                continue;
            }
            modules
                .entry(leaf.5.map_or(0, |part| part.module))
                .or_default()
                .push(*child);
        }
        let structure = flags.iter().any(|flag| flag == "STRUCTURE");
        let score = flags.iter().any(|flag| {
            matches!(
                flag.as_str(),
                "SCORE" | "SCORE_CREATE" | "SCORE_DESTROY" | "MP_COUNT_FOR_VICTORY"
            )
        });
        let safe = score && actor.is_some_and(|actor| actor.safe_occlusion_frame() <= current);
        let birth = actor.map_or_else(
            || {
                world.map_or(0, |world| {
                    u64::try_from(world.index).expect("world ordinal")
                })
            },
            generals_sim::skirmish::Entity::drawable_birth,
        );
        for (module, visible) in modules {
            let translucent = visible
                .iter()
                .filter_map(|child| leaves.get(*child).ok())
                .filter_map(|(_, material, _, _, _, _, _)| materials.get(material.id()))
                .any(|material| material.parameters.opacity.to_bits() != 1.0_f32.to_bits());
            objects.push(Object {
                birth,
                root,
                module,
                owner: actor.map_or(0, |actor| actor.owner),
                kind: Kind::Prelude,
                children: visible,
                structure,
                safe,
                translucent,
            });
        }
    }
    objects
}
fn classify_objects(objects: &mut [Object], translucent_limit: usize) -> [usize; 3] {
    let mut counts = [0; 3];
    let mut translucent_count = 0;
    for object in objects {
        object.translucent = object.translucent && translucent_count < translucent_limit;
        if object.translucent {
            translucent_count += 1;
        }
        object.kind = classify(
            object.structure,
            object.safe,
            object.translucent,
            &mut counts,
        );
    }
    counts
}
pub(super) fn update(
    inputs: Inputs,
    roots: Roots,
    leaves: Leaves,
    camera: Single<(&GlobalTransform, &Projection), With<WorldCamera>>,
    mut frame: ResMut<Frame>,
) {
    let Inputs {
        settings,
        scripts,
        detail,
        battle,
        meshes,
        materials,
        casters,
    } = inputs;
    let (settings, battle, meshes, materials, casters) = (
        settings.into_inner(),
        battle.into_inner(),
        meshes.into_inner(),
        materials.into_inner(),
        casters.map(Res::into_inner),
    );
    *frame = Frame::default();
    if !detail
        .as_ref()
        .map_or(settings.enabled, |lod| lod.switches[8])
        || !battle.started
        || scripts.is_some_and(|s| !s.enabled(crate::world::shell_presentation::Switch::Occlusion))
    {
        return;
    }
    let game = &battle.simulation;
    let current = game.update_frame().max(settings.delay.saturating_add(1));
    let mut objects = gather(battle, &roots, &leaves, materials, current);
    objects.sort_by_key(|object| {
        (
            std::cmp::Reverse(object.birth),
            object.root,
            std::cmp::Reverse(object.module),
        )
    });
    let counts = classify_objects(&mut objects, settings.translucent_limit);
    if counts[1] == 0 || counts[2] == 0 {
        return;
    }
    let owners = palette(
        &mut frame,
        &objects,
        game,
        settings,
        casters.is_some_and(|casters| casters.volume_enabled),
    );
    objects.sort_by_key(|object| match object.kind {
        Kind::Prelude => (0, 0),
        Kind::Occludee | Kind::Translucent => (1, object.owner),
        Kind::Plain => (2, 0),
        Kind::Occluder => (3, 0),
    });
    let (camera, projection) = camera.into_inner();
    let clip = projection.get_clip_from_view() * camera.to_matrix().inverse();
    let mut paints = Vec::new();
    for object in objects {
        if object.translucent && object.kind == Kind::Prelude {
            continue;
        }
        for child in object.children {
            let Ok((mesh, material, world, _, _, _, order)) = leaves.get(child) else {
                continue;
            };
            // Static/sorted submissions flush after the native stencil stage.
            if order.is_some_and(|order| order.sorted() || order.static_level().is_some()) {
                continue;
            }
            let (Some(mesh), Some(material)) =
                (meshes.get(mesh.id()), materials.get(material.id()))
            else {
                continue;
            };
            let reference = match object.kind {
                Kind::Occludee | Kind::Translucent => owners[&object.owner],
                Kind::Occluder => 255,
                Kind::Plain | Kind::Prelude => 0,
            };
            if let Some(paint) = paint(
                mesh,
                material,
                clip * world.to_matrix(),
                object.kind,
                reference,
            ) {
                paints.push(paint);
            }
        }
    }
    frame.paints = Arc::new(paints);
}

pub(super) fn paint(
    mesh: &Mesh,
    material: &SourceMaterial,
    clip: Mat4,
    kind: Kind,
    reference: u32,
) -> Option<Paint> {
    let VertexAttributeValues::Float32x3(positions) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)?
    else {
        return None;
    };
    let uv = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
        Some(VertexAttributeValues::Float32x2(values)) => Some(values),
        _ => None,
    };
    let detail = match mesh.attribute(Mesh::ATTRIBUTE_UV_1) {
        Some(VertexAttributeValues::Float32x2(values)) => Some(values),
        _ => None,
    };
    let colors = match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
        Some(VertexAttributeValues::Float32x4(values)) => Some(values),
        _ => None,
    };
    let p = &material.parameters;
    let vertex = |index: usize| {
        let position = clip * Vec3::from_array(positions[index]).extend(1.);
        let uv = Vec2::from_array(uv.map_or([0.; 2], |values| values[index]))
            * p.uv_transform.truncate().truncate()
            + Vec2::new(p.uv_transform.z, p.uv_transform.w);
        let detail = Vec2::from_array(detail.map_or([0.; 2], |values| values[index]))
            * p.detail_uv_transform.truncate().truncate()
            + Vec2::new(p.detail_uv_transform.z, p.detail_uv_transform.w);
        let vertex_alpha = colors.map_or(1., |values| values[index][3]);
        let mut alpha = if p.vertex_diffuse == 1 {
            vertex_alpha
        } else {
            p.diffuse.w
        };
        if p.vertex_diffuse == 0 {
            alpha *= vertex_alpha;
        }
        if p.vertex_diffuse == 2 {
            alpha = 1.;
        }
        if p.terrain_lights != 0 || p.vertex_diffuse >= 3 {
            alpha = vertex_alpha;
        }
        if p.primary_gradient == 0 {
            alpha = 1.;
        }
        [
            position.x,
            position.y,
            position.z,
            position.w,
            uv.x,
            uv.y,
            detail.x,
            detail.y,
            alpha * p.opacity,
        ]
    };
    let vertices = match mesh.indices() {
        Some(Indices::U16(indices)) => indices
            .iter()
            .map(|&index| vertex(usize::from(index)))
            .collect(),
        Some(Indices::U32(indices)) => indices
            .iter()
            .map(|&index| vertex(index.to_usize().expect("mesh index")))
            .collect(),
        None => (0..positions.len()).map(vertex).collect(),
    };
    Some(Paint {
        vertices,
        texture: material.texture.clone(),
        detail: material.detail_texture.clone(),
        alpha_test: p.alpha_test,
        detail_alpha: p.detail_alpha,
        depth_write: material.depth_write,
        depth_compare: material.depth_compare,
        double_sided: material.double_sided,
        reference,
        kind,
    })
}

const fn classify(structure: bool, safe: bool, translucent: bool, counts: &mut [usize; 3]) -> Kind {
    if structure && counts[1] < MAX_VISIBLE_OBJECTS {
        if translucent {
            Kind::Prelude
        } else {
            counts[1] += 1;
            Kind::Occluder
        }
    } else if safe && counts[2] < MAX_VISIBLE_OBJECTS {
        counts[2] += 1;
        if translucent {
            Kind::Translucent
        } else {
            Kind::Occludee
        }
    } else if !translucent && counts[0] < MAX_VISIBLE_OBJECTS {
        counts[0] += 1;
        Kind::Plain
    } else {
        Kind::Prelude
    }
}
// Core WW3D2/colorspace.h. Keep the actual HSV round trip: although multiplying
// RGB is algebraically equivalent, its binary32 rounding can change packed bytes.
fn occluded_color(rgb: [f32; 3], scale: f32) -> [f32; 3] {
    let maximum = rgb[0].max(rgb[1]).max(rgb[2]);
    let minimum = rgb[0].min(rgb[1]).min(rgb[2]);
    let saturation = if maximum == 0.0 {
        0.0
    } else {
        (maximum - minimum) / maximum
    };
    let value = maximum * scale;
    let rgb = if saturation == 0.0 {
        [value; 3]
    } else {
        let delta = maximum - minimum;
        let mut hue = if rgb[0].partial_cmp(&maximum) == Some(std::cmp::Ordering::Equal) {
            (rgb[1] - rgb[2]) / delta
        } else if rgb[1].partial_cmp(&maximum) == Some(std::cmp::Ordering::Equal) {
            2.0 + (rgb[2] - rgb[0]) / delta
        } else {
            4.0 + (rgb[0] - rgb[1]) / delta
        };
        hue *= 60.0;
        if hue < 0.0 {
            hue += 360.0;
        }
        if hue.to_bits() == 360.0_f32.to_bits() {
            hue = 0.0;
        }
        hue /= 60.0;
        let sector = hue.floor();
        let fraction = hue - sector;
        let p = value * (1.0 - saturation);
        let q = value * (1.0 - saturation * fraction);
        let t = value * (1.0 - saturation * (1.0 - fraction));
        match sector.to_u8().expect("HSV sector") {
            0 => [value, t, p],
            1 => [q, value, p],
            2 => [p, value, t],
            3 => [p, q, value],
            4 => [t, p, value],
            5 => [value, p, q],
            _ => unreachable!("native hue interval"),
        }
    };
    rgb.map(|value| (value * 255.0).clamp(0.0, 255.0).trunc() / 255.0)
}

fn palette(
    frame: &mut Frame,
    objects: &[Object],
    game: &generals_sim::skirmish::Skirmish,
    settings: &Settings,
    volumes: bool,
) -> BTreeMap<usize, u32> {
    let mut owners = BTreeMap::new();
    for object in objects {
        if matches!(object.kind, Kind::Occludee | Kind::Translucent) {
            owners.insert(object.owner, 0);
        }
    }
    for (index, (&owner, reference)) in owners.iter_mut().enumerate() {
        *reference = player_bits(u32::try_from(index + 1).expect("player ordinal"));
        // Player::init(nullptr) uses NEUTRAL_PLAYER_COLOR before an identity is assigned.
        let color = game.players[owner].color.unwrap_or(0xffff_ffff);
        let color = [16, 8, 0].map(|shift| {
            f32::from(u8::try_from((color >> shift) & 255).expect("packed color channel")) / 255.0
        });
        let rgb = occluded_color(color, settings.luminance);
        frame
            .colors
            .push((*reference | 128, [rgb[0], rgb[1], rgb[2], 127.0 / 255.0]));
        frame.mask |= *reference | 128;
    }
    frame.collapse = owners.len() >= 8 && volumes;
    if frame.collapse {
        frame.mask = 128;
    }
    owners
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capped_structure_falls_through_to_score_then_ordinary_native_lists() {
        let mut counts = [0, 512, 0];
        assert!(classify(true, true, false, &mut counts) == Kind::Occludee);
        counts[2] = 512;
        assert!(classify(true, true, false, &mut counts) == Kind::Plain);
        counts[0] = 512;
        assert!(classify(true, true, false, &mut counts) == Kind::Prelude);
        assert!(classify(true, true, true, &mut [0; 3]) == Kind::Prelude);
        assert!(classify(false, true, true, &mut [0; 3]) == Kind::Translucent);
    }
}
