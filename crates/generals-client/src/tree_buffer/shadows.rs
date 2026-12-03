//! `W3DTreeBuffer::drawTrees` / `W3DProjectedShadowManager::queueDecal`, SH 2bfaea60.
use super::state::{Buffer, Topple};
use crate::{source_material::SourceMaterial, terrain::Terrain};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, RenderLayers},
    image::{ImageAddressMode, ImageSampler},
    mesh::Indices,
    prelude::*,
    render::render_resource::{CompareFunction, PrimitiveTopology},
};
use generals_assets::{content, virtual_assets::VirtualAssets};
use std::{collections::BTreeMap, error::Error, path::Path};

// Z, tree scale, heading, sway and push are deliberately absent: the native
// standalone shadow keeps angle zero and projects the authored size onto terrain.
#[derive(PartialEq)]
struct Decal {
    center: [f32; 2],
    size: f32,
}

#[derive(Resource)]
pub struct Shadows {
    image: Option<Image>,
    mesh: Option<Handle<Mesh>>,
    mesh_entity: Option<Entity>,
    current: Vec<Decal>,
    next: Vec<Decal>,
}

pub fn load(
    assets: &VirtualAssets,
    root: &Path,
    has_trees: bool,
) -> Result<Shadows, Box<dyn Error>> {
    let text = match std::fs::read_to_string(root.join("UserData/Options.ini")) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    let options: BTreeMap<_, _> = text
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim()))
        .collect();
    let globals = content::scan(assets.read("data/ini/gamedata.ini")?)?;
    let levels = content::scan(assets.read("data/ini/gamelod.ini")?)?;
    let enabled = enabled(&options, &globals, &levels)?;
    Ok(Shadows {
        image: if enabled && has_trees {
            Some(texture(assets)?)
        } else {
            None
        },
        mesh: None,
        mesh_entity: None,
        current: Vec::new(),
        next: Vec::new(),
    })
}

fn enabled(
    options: &BTreeMap<&str, &str>,
    globals: &generals_assets::content::ContentFile,
    levels: &generals_assets::content::ContentFile,
) -> Result<bool, Box<dyn Error>> {
    let level = options
        .get("StaticGameLOD")
        .copied()
        .ok_or("StaticGameLOD is Unknown: native hardware recommendation is not implemented")?;
    if level.eq_ignore_ascii_case("Custom") {
        let global = globals
            .declarations
            .iter()
            .find(|item| item.kind == "GameData")
            .ok_or("GameData missing")?;
        let fallback = decal_setting(global)?.ok_or("GameData UseShadowDecals missing")?;
        return Ok(options
            .get("UseShadowDecals")
            .copied()
            .unwrap_or(fallback)
            .eq_ignore_ascii_case("Yes"));
    }
    let name = ["Low", "Medium", "High", "VeryHigh"]
        .into_iter()
        .find(|name| name.eq_ignore_ascii_case(level))
        .ok_or("Unknown StaticGameLOD")?;
    // StaticGameLODInfo starts with true, then INI declarations overwrite fields.
    let mut result = true;
    for item in levels
        .declarations
        .iter()
        .filter(|item| item.kind == "StaticGameLOD" && item.name.eq_ignore_ascii_case(name))
    {
        if let Some(value) = decal_setting(item)? {
            result = value.eq_ignore_ascii_case("Yes");
        }
    }
    Ok(result)
}

fn decal_setting(
    item: &generals_assets::content::Declaration,
) -> Result<Option<&str>, Box<dyn Error>> {
    crate::skirmish_data::field(&item.lines, 0, "UseShadowDecals")
        .map(crate::skirmish_data::scalar)
        .transpose()
}

fn texture(assets: &VirtualAssets) -> Result<Image, Box<dyn Error>> {
    let mut image = crate::source_texture::load(assets, "shadow.tga")?;
    image.texture_descriptor.format = image.texture_descriptor.format.remove_srgb_suffix();
    if let ImageSampler::Descriptor(sampler) = &mut image.sampler {
        sampler.address_mode_u = ImageAddressMode::ClampToEdge;
        sampler.address_mode_v = ImageAddressMode::ClampToEdge;
        // Set_Mip_Mapping(FILTER_TYPE_NONE), retaining original min/mag defaults.
        sampler.lod_min_clamp = 0.0;
        sampler.lod_max_clamp = 0.0;
    }
    Ok(image)
}

impl Shadows {
    // Reuses both selection allocations and keeps the aggregate GPU mesh untouched
    // while only tree sway/push changes. Rebuild only when decal geometry changes.
    fn select(&mut self, buffer: &Buffer) -> bool {
        self.next.clear();
        for tree in &buffer.trees {
            let Some(kind) = tree.kind else {
                continue;
            };
            let data = &buffer.types[kind];
            if tree.visible && data.shadow && !matches!(tree.topple, Topple::Falling | Topple::Down)
            {
                self.next.push(Decal {
                    center: [tree.position[0], tree.position[1]],
                    size: data.shadow_size,
                });
            }
        }
        if self.next == self.current {
            return false;
        }
        std::mem::swap(&mut self.next, &mut self.current);
        true
    }

    pub(super) fn draw(
        &mut self,
        buffer: &Buffer,
        terrain: &Terrain,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<SourceMaterial>,
        images: &mut Assets<Image>,
    ) {
        if self.image.is_none() && self.mesh.is_none() {
            return;
        }
        if !self.select(buffer) {
            return;
        }
        if self.current.is_empty() {
            if let Some(entity) = self.mesh_entity {
                commands.entity(entity).remove::<Mesh3d>();
            }
            return;
        }
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, Vec::<[f32; 3]>::new())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, Vec::<[f32; 3]>::new())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, Vec::<[f32; 2]>::new())
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, Vec::<[f32; 4]>::new())
        .with_inserted_indices(Indices::U32(Vec::new()));
        for decal in &self.current {
            let part = terrain.object_decal(
                Vec2::from_array(decal.center),
                Vec2::splat(decal.size),
                Vec2::ZERO,
                0.0,
                [1.0; 4],
            );
            mesh.merge(&part)
                .expect("matching projected shadow attributes");
        }
        if mesh.count_vertices() == 0 || mesh.indices().is_none_or(Indices::is_empty) {
            if let Some(entity) = self.mesh_entity {
                commands.entity(entity).remove::<Mesh3d>();
            }
            return;
        }
        if let Some(handle) = &self.mesh {
            *meshes.get_mut(handle).expect("tree shadow aggregate mesh") = mesh;
            commands
                .entity(self.mesh_entity.expect("tree shadow aggregate entity"))
                .insert(Mesh3d(handle.clone()));
        } else {
            let handle = meshes.add(mesh);
            let mut material = SourceMaterial::new(
                [0.0; 3],
                [0.0; 3],
                [0.0; 3],
                1.0,
                AlphaMode::Multiply,
                false,
            );
            material.parameters.vertex_diffuse = 3;
            material.depth_compare = Some(CompareFunction::GreaterEqual);
            material.texture =
                Some(images.add(self.image.take().expect("original shadow texture")));
            let entity = commands
                .spawn((
                    Mesh3d(handle.clone()),
                    MeshMaterial3d(materials.add(material)),
                    Transform::IDENTITY,
                    Visibility::Visible,
                    NoFrustumCulling,
                    RenderLayers::layer(12),
                ))
                .id();
            self.mesh_entity = Some(entity);
            self.mesh = Some(handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(text: &str) -> generals_assets::content::ContentFile {
        content::scan(generals_assets::virtual_assets::Asset {
            path: "tree-shadows.ini".into(),
            origin: "native GameLOD fixture".into(),
            bytes: text.as_bytes().to_vec(),
        })
        .unwrap()
    }

    #[test]
    fn selected_static_lod_overrides_user_shadow_option_but_custom_uses_it() {
        let globals = fixture("GameData\n UseShadowDecals = No\nEnd\n");
        let levels = fixture(
            "StaticGameLOD Low\n UseShadowDecals = No\nEnd\nStaticGameLOD High\n UseShadowDecals = Yes\nEnd\n",
        );
        let mut options = BTreeMap::from([("StaticGameLOD", "High"), ("UseShadowDecals", "No")]);
        assert!(enabled(&options, &globals, &levels).unwrap());
        options.insert("StaticGameLOD", "Low");
        options.insert("UseShadowDecals", "Yes");
        assert!(!enabled(&options, &globals, &levels).unwrap());
        options.insert("StaticGameLOD", "Custom");
        assert!(enabled(&options, &globals, &levels).unwrap());
        options.remove("UseShadowDecals");
        assert!(!enabled(&options, &globals, &levels).unwrap());
    }

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/tree_buffer/shadows/tests/installed_items.rs"
    ));
}
