//! Native on-demand prototype lookup for HLOD bounds, with verified absence.
use super::{Chunks, Error, Model, read_name};
use crate::{
    AssetError,
    virtual_assets::{Asset, VirtualAssets},
};
use std::{
    collections::{BTreeMap, btree_map::Entry},
    error::Error as StdError,
};

/// Read a model, hierarchy or clip with the installed English profile's
/// `GameFileClass::Set_Name` search order.
///
/// # Errors
/// Returns invalid, missing or unreadable asset errors.
pub fn read_asset(assets: &VirtualAssets, name: &str) -> Result<Asset, AssetError> {
    match assets.read(&format!("data/english/art/w3d/{name}.w3d")) {
        Err(AssetError::Missing(_)) => assets.read(&format!("art/w3d/{name}.w3d")),
        result => result,
    }
}

impl Model {
    /// Load original geometry and its hierarchy through actual asset precedence.
    /// Missing HLOD children are omitted only after native on-demand lookup.
    ///
    /// # Errors
    /// Preserves malformed asset and I/O errors; a missing referenced prototype
    /// is distinct from an unresolved external prototype that actually exists.
    pub fn load(assets: &VirtualAssets, name: &str) -> Result<Self, Box<dyn StdError>> {
        if name.eq_ignore_ascii_case("NULL") {
            return Ok(Self::null());
        }
        // Create_Render_Obj loads the prefix file but looks up the complete
        // prototype name. A requested mesh is not its file's HLOD instance.
        let filename = name.split('.').next().unwrap_or(name);
        // Missing authored render objects use the same stable identifier as
        // missing model files; W3DModelDraw retains its source NULL state.
        let missing = || AssetError::Missing(format!("art/w3d/{}.w3d", name.to_ascii_lowercase()));
        let bytes = on_demand_file(assets, filename)?.ok_or_else(missing)?.bytes;
        if let Some(mesh) = named_mesh(&bytes, name)? {
            return Self::parse(mesh).map_err(Into::into);
        }
        let local = prototype_names(&bytes)?;
        if !local
            .iter()
            .any(|prototype| prototype.eq_ignore_ascii_case(name))
        {
            return Err(missing().into());
        }
        let hierarchy = Self::hierarchy_name(&bytes)?
            .map(|name| read_asset(assets, &name))
            .transpose()?;
        let parsed = Self::parse_with_hierarchy(
            &bytes,
            hierarchy.as_ref().map(|asset| asset.bytes.as_slice()),
        )?;
        if !parsed.hlod || parsed.scene_sphere.is_some() {
            return Ok(parsed);
        }
        let mut looked_up = BTreeMap::new();
        let mut absent = Vec::new();
        for chunk in Chunks::new(&bytes) {
            let chunk = chunk?;
            if chunk.id != 0x700 {
                continue;
            }
            for (prototype, _) in super::scene_bounds::all_bindings(chunk.body)? {
                if prototype.eq_ignore_ascii_case("NULL")
                    || local
                        .iter()
                        .any(|name| name.eq_ignore_ascii_case(&prototype))
                {
                    continue;
                }
                // Create_Render_Obj loads the prefix before the first dot.
                let filename = prototype
                    .split('.')
                    .next()
                    .unwrap_or(&prototype)
                    .to_ascii_lowercase();
                if let Entry::Vacant(entry) = looked_up.entry(filename.clone()) {
                    let definitions =
                        if filename.eq_ignore_ascii_case(name.split('.').next().unwrap_or(name)) {
                            local.clone()
                        } else {
                            match on_demand_file(assets, &filename) {
                                Ok(Some(file)) => {
                                    let hierarchy = Self::hierarchy_name(&file.bytes)?
                                        .map(|name| read_asset(assets, &name))
                                        .transpose()?;
                                    Self::parse_with_hierarchy(
                                        &file.bytes,
                                        hierarchy.as_ref().map(|asset| asset.bytes.as_slice()),
                                    )?;
                                    prototype_names(&file.bytes)?
                                }
                                Ok(None) => Vec::new(),
                                Err(error) => return Err(error.into()),
                            }
                        };
                    entry.insert(definitions);
                }
                if !looked_up[&filename]
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(&prototype))
                {
                    absent.push(prototype);
                }
            }
        }
        Self::parse_with_absent(
            &bytes,
            hierarchy.as_ref().map(|asset| asset.bytes.as_slice()),
            &absent,
        )
        .map_err(Into::into)
    }
}

fn named_mesh<'a>(bytes: &'a [u8], name: &str) -> Result<Option<&'a [u8]>, Error> {
    let mut offset = 0;
    let mut found = None;
    for chunk in Chunks::new(bytes) {
        let chunk = chunk?;
        let end = offset + 8 + chunk.body.len();
        if chunk.id == 0 {
            chunk.require_container()?;
            for sub in Chunks::new(chunk.body) {
                let sub = sub?;
                if sub.id == 0x1f && mesh_name(sub.body)?.eq_ignore_ascii_case(name) {
                    if found.is_some() {
                        return Err(Error::InvalidChunk("duplicate requested mesh prototype"));
                    }
                    found = Some(&bytes[offset..end]);
                }
            }
        }
        offset = end;
    }
    Ok(found)
}

fn mesh_name(header: &[u8]) -> Result<String, Error> {
    if header.len() != 116 {
        return Err(Error::InvalidChunk("prototype mesh header"));
    }
    let name = read_name(&header[8..24])?;
    let container = read_name(&header[24..40])?;
    Ok(if container.is_empty() {
        name
    } else {
        format!("{container}.{name}")
    })
}

fn on_demand_file(
    assets: &VirtualAssets,
    filename: &str,
) -> Result<Option<crate::virtual_assets::Asset>, AssetError> {
    match read_asset(assets, filename) {
        Ok(file) => Ok(Some(file)),
        Err(AssetError::Missing(_)) => match assets.read(&format!("art/{filename}.w3d")) {
            Ok(file) => Ok(Some(file)),
            Err(AssetError::Missing(_)) => Ok(None),
            Err(error) => Err(error),
        },
        Err(error) => Err(error),
    }
}

fn prototype_names(bytes: &[u8]) -> Result<Vec<String>, Error> {
    let mut result = Vec::new();
    for chunk in Chunks::new(bytes) {
        let chunk = chunk?;
        match chunk.id {
            0 => {
                chunk.require_container()?;
                for sub in Chunks::new(chunk.body) {
                    let sub = sub?;
                    if sub.id == 0x1f {
                        result.push(mesh_name(sub.body)?);
                    }
                }
            }
            0x740 => {
                if chunk.body.len() != 68 {
                    return Err(Error::InvalidChunk("prototype box header"));
                }
                result.push(read_name(&chunk.body[8..40])?);
            }
            0x700 => {
                chunk.require_container()?;
                for sub in Chunks::new(chunk.body) {
                    let sub = sub?;
                    if sub.id == 0x701 {
                        if sub.body.len() != 40 {
                            return Err(Error::InvalidChunk("prototype HLOD header"));
                        }
                        result.push(read_name(&sub.body[8..24])?);
                    }
                }
            }
            0x500 => result.push(super::emitter::parse(chunk.body)?.name),
            0x750 => {
                if chunk.body.len() != 48 {
                    return Err(Error::InvalidChunk("prototype null header"));
                }
                result.push(read_name(&chunk.body[16..48])?);
            }
            0x300 | 0x400 | 0x420 | 0x600 | 0x800 | 0x900 => {
                return Err(Error::Unsupported("on-demand prototype class"));
            }
            _ => {}
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn chunk(id: u32, body: &[u8], container: bool) -> Vec<u8> {
        let mut bytes = id.to_le_bytes().to_vec();
        let size = u32::try_from(body.len()).unwrap();
        bytes.extend((size | if container { 0x8000_0000 } else { 0 }).to_le_bytes());
        bytes.extend(body);
        bytes
    }

    fn mesh(short: &str, point: [f32; 3]) -> Vec<u8> {
        let mut header = [0; 116];
        header[8..8 + short.len()].copy_from_slice(short.as_bytes());
        header[24..30].copy_from_slice(b"bundle");
        header[40..44].copy_from_slice(&1_u32.to_le_bytes());
        header[44..48].copy_from_slice(&3_u32.to_le_bytes());
        for base in [76, 88, 100] {
            for (axis, value) in point.into_iter().enumerate() {
                header[base + axis * 4..base + axis * 4 + 4].copy_from_slice(&value.to_le_bytes());
            }
        }
        let mut body = chunk(0x1f, &header, false);
        let points: Vec<_> = point
            .repeat(3)
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        body.extend(chunk(2, &points, false));
        let mut triangle = [0; 32];
        triangle[4..8].copy_from_slice(&1_u32.to_le_bytes());
        triangle[8..12].copy_from_slice(&2_u32.to_le_bytes());
        body.extend(chunk(0x20, &triangle, false));
        chunk(0, &body, true)
    }

    fn two_mesh_hlod() -> Vec<u8> {
        let mut bytes = mesh("first", [1.0, 2.0, 3.0]);
        bytes.extend(mesh("second", [4.0, 5.0, 6.0]));
        let mut header = [0; 36];
        header[4..7].copy_from_slice(b"rig");
        header[20..24].copy_from_slice(&2_u32.to_le_bytes());
        let mut pivot = [0; 120];
        pivot[..4].copy_from_slice(b"ROOT");
        pivot[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        pivot[56..60].copy_from_slice(&1.0_f32.to_le_bytes());
        pivot[60..66].copy_from_slice(b"branch");
        // HTree::Base_Update replaces pivot zero with the model transform;
        // the nonroot pivot carries the actual subobject translation.
        for (axis, value) in [100.0_f32, 200.0, 300.0].into_iter().enumerate() {
            pivot[80 + axis * 4..84 + axis * 4].copy_from_slice(&value.to_le_bytes());
        }
        pivot[116..120].copy_from_slice(&1.0_f32.to_le_bytes());
        let mut hierarchy = chunk(0x101, &header, false);
        hierarchy.extend(chunk(0x102, &pivot, false));
        bytes.extend(chunk(0x100, &hierarchy, true));
        let mut header = [0; 40];
        header[4..8].copy_from_slice(&1_u32.to_le_bytes());
        header[8..14].copy_from_slice(b"bundle");
        header[24..27].copy_from_slice(b"rig");
        let mut hlod = chunk(0x701, &header, false);
        let mut bindings = chunk(0x703, &2_u32.to_le_bytes(), false);
        for name in ["bundle.first", "bundle.second"] {
            let mut binding = [0; 36];
            binding[..4].copy_from_slice(&1_u32.to_le_bytes());
            binding[4..4 + name.len()].copy_from_slice(name.as_bytes());
            bindings.extend(chunk(0x704, &binding, false));
        }
        hlod.extend(chunk(0x702, &bindings, true));
        bytes.extend(chunk(0x700, &hlod, true));
        bytes
    }

    #[test]
    fn complete_prototype_selects_only_requested_mesh_without_file_hlod_transform() {
        let directory = std::env::temp_dir().join(format!("w3d-prototype-{}", std::process::id()));
        fs::create_dir_all(directory.join("art/w3d")).unwrap();
        fs::write(directory.join("art/w3d/bundle.w3d"), two_mesh_hlod()).unwrap();
        let assets = VirtualAssets::from_layers(vec![crate::virtual_assets::Layer::Loose(
            directory.clone(),
        )]);
        let scene = Model::load(&assets, "bundle").unwrap();
        assert!(scene.hlod);
        assert_eq!(scene.meshes.len(), 2);
        assert_eq!(
            scene.meshes[1].positions[0].map(f32::to_bits),
            [104.0_f32, 205.0, 306.0].map(f32::to_bits)
        );
        let selected = Model::load(&assets, "BuNdLe.SeCoNd").unwrap();
        assert!(!selected.hlod);
        assert!(selected.hierarchy.is_none());
        assert!(selected.bone_names.is_empty());
        assert_eq!(selected.meshes.len(), 1);
        assert_eq!(selected.meshes[0].name, "bundle.second");
        assert!(selected.meshes[0].deformation.is_none());
        assert_eq!(
            selected.meshes[0].positions[0].map(f32::to_bits),
            [4.0_f32, 5.0, 6.0].map(f32::to_bits)
        );
        let error = Model::load(&assets, "bundle.absent").err().unwrap();
        assert!(
            matches!(error.downcast_ref::<AssetError>(), Some(AssetError::Missing(name)) if name == "art/w3d/bundle.absent.w3d")
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[ignore = "requires original game installation"]
    #[test]
    fn original_birch_direct_mesh_does_not_become_its_file_hlod() {
        let root = crate::game_root().unwrap();
        let assets = VirtualAssets::for_zero_hour(
            root.join("GameData/Command and Conquer Generals"),
            root.join("GameData/Command and Conquer Generals Zero Hour"),
        )
        .unwrap();
        // NatureProp.ini TreeBirch04 names this prototype, not PTXBirch04 HLOD.
        let tree = Model::load(&assets, "PTXBirch04.PTXbir04").unwrap();
        let file_hlod = Model::load(&assets, "PTXBirch04").unwrap();
        assert!(!tree.hlod);
        assert!(tree.hierarchy.is_none());
        assert_eq!(tree.meshes.len(), 1);
        assert!(
            tree.meshes[0]
                .name
                .eq_ignore_ascii_case("PTXBirch04.PTXbir04")
        );
        assert!(tree.meshes[0].deformation.is_none());
        assert!(tree.meshes[0].bone_name.is_none());
        assert!(file_hlod.hlod);
        assert_ne!(tree.meshes[0].positions, file_hlod.meshes[0].positions);
    }

    #[test]
    #[ignore = "requires original game installation"]
    fn original_missing_children_are_omitted_after_actual_on_demand_filename_lookup() {
        let root = crate::game_root().unwrap();
        let assets = VirtualAssets::for_zero_hour(
            root.join("GameData/Command and Conquer Generals"),
            root.join("GameData/Command and Conquer Generals Zero Hour"),
        )
        .unwrap();
        for name in ["CBTHOUSE12_S", "ABWARFACT_A8"] {
            let model = Model::load(&assets, name).unwrap();
            assert!(model.hlod);
            assert!(!model.meshes.is_empty());
            assert!(
                model
                    .scene_sphere
                    .as_ref()
                    .is_some_and(|sphere| sphere.radius > 0.0),
                "{name}"
            );
        }
    }

    #[test]
    #[ignore = "requires original game installation"]
    fn original_misnamed_bike_file_is_missing_requested_prototype_not_an_alias() {
        let root = crate::game_root().unwrap();
        let assets = VirtualAssets::for_zero_hour(
            root.join("GameData/Command and Conquer Generals"),
            root.join("GameData/Command and Conquer Generals Zero Hour"),
        )
        .unwrap();
        let bytes = read_asset(&assets, "UVCOMBIKEJACKER_D").unwrap().bytes;
        let names = prototype_names(&bytes).unwrap();
        assert!(
            names
                .iter()
                .any(|name| name.eq_ignore_ascii_case("UVCOMBIKEJACKER"))
        );
        assert!(
            !names
                .iter()
                .any(|name| name.eq_ignore_ascii_case("UVCOMBIKEJACKER_D"))
        );
        let error = Model::load(&assets, "UVCOMBIKEJACKER_D").err().unwrap();
        assert!(
            matches!(error.downcast_ref::<AssetError>(), Some(AssetError::Missing(name))
            if name == "art/w3d/uvcombikejacker_d.w3d")
        );
    }

    #[test]
    fn on_demand_lookup_prefers_localized_then_w3d_then_parent_art_and_reports_absence() {
        let fixture = std::env::temp_dir().join(format!("w3d-on-demand-{}", std::process::id()));
        fs::create_dir_all(fixture.join("art/w3d")).unwrap();
        fs::create_dir_all(fixture.join("data/english/art/w3d")).unwrap();
        let localized = fixture.join("data/english/art/w3d/child.w3d");
        let native = fixture.join("art/w3d/child.w3d");
        let fallback = fixture.join("art/child.w3d");
        fs::write(&localized, b"localized").unwrap();
        fs::write(&native, b"native").unwrap();
        fs::write(&fallback, b"parent").unwrap();
        let assets =
            VirtualAssets::from_layers(vec![crate::virtual_assets::Layer::Loose(fixture.clone())]);

        let found = on_demand_file(&assets, "child").unwrap().unwrap();
        assert_eq!(found.bytes, b"localized");
        fs::remove_file(localized).unwrap();

        let found = on_demand_file(&assets, "child").unwrap().unwrap();
        assert_eq!(found.bytes, b"native");
        fs::remove_file(native).unwrap();

        let found = on_demand_file(&assets, "child").unwrap().unwrap();
        assert_eq!(found.bytes, b"parent");
        fs::remove_file(fallback).unwrap();

        assert!(on_demand_file(&assets, "child").unwrap().is_none());
        fs::remove_dir_all(fixture).unwrap();
    }
}
