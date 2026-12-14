//! `W3DModelDraw` allocates one native shadow for each current render object.
use crate::{
    content::world_data::RENDER_TO_SOURCE,
    model_animation::{Animations, Players, WorldPlayer, draw_visibility},
    playtest::Match,
    playtest_view::UnitVisual,
    skirmish_data::{definition, field, optional_number, scalar, source_files},
    world::terrain::Terrain,
    world::tree_buffer::shadows,
};
use bevy::{camera::visibility::VisibilitySystems, prelude::*};
use generals_assets::{content::ContentLine, virtual_assets::VirtualAssets};
use generals_sim::{
    collision_geometry::Shape,
    skirmish::{MapWorldObject, UnitType},
};
use std::{collections::BTreeMap, error::Error};
mod decal;
pub use decal::LAYER as DECAL_LAYER;

#[derive(Clone, Copy)]
enum Kind {
    Volume(f32),
    Decal {
        texture: usize,
        size: Vec2,
        offset: Vec2,
    },
}

#[derive(Clone, Copy)]
struct Template {
    kind: Kind,
    immobile: bool,
}

/// One entry per current render object, including secondary draw modules.
pub struct Caster {
    pub root: Entity,
    pub module: usize,
    pub model: usize,
    pub transform: GlobalTransform,
    pub volume: bool,
    pub shadow_length_scale: f32,
    pub immobile: bool,
    pub ground_height: f32,
    layer_height: f32,
    decal: Option<(usize, Vec2, Vec2)>,
}

#[derive(Resource)]
pub struct Casters {
    actors: Vec<Option<Template>>,
    world: Vec<Option<Template>>,
    images: Vec<Image>,
    materials: Vec<Handle<crate::render::source_material::SourceMaterial>>,
    pub entries: Vec<Caster>,
    pub light_position: [f32; 3],
    pub shadow_color: [f32; 4],
    pub volume_enabled: bool,
    pub minimum_terrain_height: f32,
}

#[derive(Component)]
pub struct WorldCaster {
    pub index: usize,
    pub model: usize,
}

/// Original mesh ordinal for a static world render object with baked vertices.
#[derive(Component)]
pub struct StaticShadowPart(pub usize);

#[derive(Component)]
pub struct ProjectileCaster {
    pub object: usize,
    pub model: usize,
}

pub fn configure(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (update, decal::update)
            .chain()
            .after(TransformSystems::Propagate)
            .after(crate::effects::physical_debris::transform)
            .after(crate::world::stealth_view::render)
            .after(VisibilitySystems::VisibilityPropagate)
            .before(VisibilitySystems::CheckVisibility)
            .run_if(resource_exists::<Casters>)
            .run_if(resource_exists::<Match>),
    );
}

pub fn load(
    assets: &VirtualAssets,
    types: &[UnitType],
    world: &[MapWorldObject],
    light_position: [f32; 3],
    color: Option<u32>,
) -> Result<Casters, Box<dyn Error>> {
    let mut names = types
        .iter()
        .map(|unit| unit.name.as_str())
        .chain(world.iter().map(|unit| unit.template.as_str()))
        .collect::<Vec<_>>();
    names.sort_unstable();
    names.dedup();
    let (files, _) = source_files::effective(assets, &names)?;
    let mut textures = Vec::new();
    let mut templates = BTreeMap::new();
    for (name, shape, flags) in types
        .iter()
        .map(|unit| (&unit.name, unit.geometry.shape, &unit.kind_of))
        .chain(
            world
                .iter()
                .map(|unit| (&unit.template, unit.geometry.shape, &unit.kind_of)),
        )
    {
        if templates.contains_key(name) {
            continue;
        }
        let lines = &definition(&files, "Object", name)?.lines;
        let kind = load_kind(lines, shape, &mut textures)?;
        templates.insert(
            name,
            kind.map(|kind| Template {
                kind,
                immobile: flags.iter().any(|flag| flag == "IMMOBILE"),
            }),
        );
    }
    // WorldHeightMap can supply a packed D3DCOLOR in the map light chunk.
    let [alpha, red, green, blue] = color.unwrap_or(0x7fa0_a0a0).to_be_bytes();
    Ok(Casters {
        actors: types.iter().map(|unit| templates[&unit.name]).collect(),
        world: world.iter().map(|unit| templates[&unit.template]).collect(),
        images: textures
            .iter()
            .map(|name| shadows::texture(assets, name))
            .collect::<Result<_, _>>()?,
        materials: Vec::new(),
        entries: Vec::new(),
        light_position,
        shadow_color: [red, green, blue, alpha].map(|value| f32::from(value) / 255.0),
        volume_enabled: true,
        minimum_terrain_height: 0.0,
    })
}

fn load_kind(
    lines: &[ContentLine],
    shape: Shape,
    textures: &mut Vec<String>,
) -> Result<Option<Kind>, Box<dyn Error>> {
    let shadow = field(lines, 0, "Shadow")
        .map(scalar)
        .transpose()?
        .unwrap_or("NONE");
    if shadow.eq_ignore_ascii_case("SHADOW_VOLUME") {
        let degrees = optional_number(lines, "ShadowSizeX", 0.0)?;
        return Ok(Some(Kind::Volume(
            (degrees / 180.0 * std::f32::consts::PI).tan(),
        )));
    }
    if !shadow.eq_ignore_ascii_case("SHADOW_DECAL") {
        return Ok(None);
    }
    let fallback = if matches!(shape, Shape::Box) {
        "shadows"
    } else {
        "shadow"
    };
    let name = field(lines, 0, "ShadowTexture")
        .map(scalar)
        .transpose()?
        .unwrap_or(fallback);
    let texture = textures
        .iter()
        .position(|prior| prior.eq_ignore_ascii_case(name))
        .unwrap_or_else(|| {
            textures.push(name.to_owned());
            textures.len() - 1
        });
    Ok(Some(Kind::Decal {
        texture,
        size: Vec2::new(
            optional_number(lines, "ShadowSizeX", 0.0)?,
            optional_number(lines, "ShadowSizeY", 0.0)?,
        ),
        offset: Vec2::new(
            optional_number(lines, "ShadowOffsetX", 0.0)?,
            optional_number(lines, "ShadowOffsetY", 0.0)?,
        ),
    }))
}

type Root = (
    Entity,
    &'static GlobalTransform,
    &'static InheritedVisibility,
    Option<&'static UnitVisual>,
    Option<&'static Players>,
    Option<&'static WorldCaster>,
    Option<&'static WorldPlayer>,
    Option<&'static ProjectileCaster>,
);
type Roots<'w, 's> =
    Query<'w, 's, Root, Or<(With<UnitVisual>, With<WorldCaster>, With<ProjectileCaster>)>>;

pub fn update(
    mut casters: ResMut<Casters>,
    battle: Res<Match>,
    terrain: Res<Terrain>,
    visibility: Option<Res<draw_visibility::DrawVisibility>>,
    detail: Option<Res<crate::settings::graphics_settings::GameLod>>,
    roots: Roots,
) {
    let battle = battle.into_inner();
    let terrain = terrain.into_inner();
    let visibility = visibility.map(Res::into_inner);
    let casters = &mut *casters;
    let detail = detail.map(Res::into_inner);
    casters.volume_enabled = detail.is_none_or(|settings| settings.switches[0]);
    let decals_enabled = detail.is_none_or(|settings| settings.switches[1]);
    casters.entries.clear();
    casters.minimum_terrain_height = terrain.minimum_height();
    if !battle.started {
        return;
    }
    for (root, transform, visible, unit, players, world, world_player, projectile) in &roots {
        if !visible.get() {
            continue;
        }
        let transform = *transform;
        let point = [
            transform.translation().x * RENDER_TO_SOURCE,
            -transform.translation().z * RENDER_TO_SOURCE,
        ];
        let mut object = None;
        let template = if let Some(unit) = unit {
            if unit.generation != battle.generation
                || draw_visibility::fully_obscured(visibility, battle, unit.index)
            {
                continue;
            }
            let actor = &battle.simulation.entities[unit.index];
            object = Some(actor);
            casters.actors[actor.type_index]
        } else if let Some(projectile) = projectile {
            let actor = &battle.simulation.entities[projectile.object];
            if !battle
                .simulation
                .logically_visible(battle.viewed_player(), projectile.object)
                || actor.drawable_effectively_hidden()
                || draw_visibility::fully_obscured(visibility, battle, projectile.object)
            {
                continue;
            }
            object = Some(actor);
            casters.actors[actor.type_index]
        } else if let Some(world) = world {
            casters.world[world.index]
        } else {
            None
        };
        let Some(template) = template else { continue };
        let enabled = match template.kind {
            Kind::Volume(_) => casters.volume_enabled,
            Kind::Decal { .. } => decals_enabled,
        };
        if !enabled {
            continue;
        }
        let layer = object.map_or(0, |actor| actor.layer);
        let ground = battle.simulation.track_height_and_normal(layer, point).0;
        // A projected decal on a bridge uses the layer height plus the original 1.5-unit bias.
        let layer_height = if layer == 0 { 0.0 } else { ground + 1.5 };
        let mut add = |module, model| {
            let (shadow_length_scale, decal) = match template.kind {
                Kind::Volume(scale) => (scale, None),
                Kind::Decal {
                    texture,
                    size,
                    offset,
                } => (0.0, Some((texture, size, offset))),
            };
            casters.entries.push(Caster {
                root,
                module,
                model,
                transform,
                volume: decal.is_none(),
                shadow_length_scale,
                immobile: template.immobile,
                ground_height: ground,
                layer_height,
                decal,
            });
        };
        if let Some(players) = players {
            for (module, model) in players.shadow_models() {
                add(module, model);
            }
        } else if let Some(world) = world {
            if let Some(model) = world_player.map_or(Some(world.model), WorldPlayer::shadow_model) {
                add(0, model);
            }
        } else if let Some(projectile) = projectile {
            add(0, projectile.model);
        }
    }
}
