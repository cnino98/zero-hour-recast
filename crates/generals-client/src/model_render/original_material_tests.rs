//! Original WW3D passes retain authored textures, UVs and native blending.
use super::*;
use generals_assets::virtual_assets::VirtualAssets;

fn assets() -> VirtualAssets {
    let root = &generals_assets::game_root().unwrap();
    VirtualAssets::for_zero_hour(
        root.join("GameData/Command and Conquer Generals"),
        root.join("GameData/Command and Conquer Generals Zero Hour"),
    )
    .unwrap()
}

#[ignore = "requires original game installation"]
#[test]
fn installed_town_house_disabled_detail_stage_preserves_primary_uvs_and_glow_pass() {
    let mut model = Model::load(&assets(), "cbtownhs01_en").unwrap();
    let mesh_index = model
        .meshes
        .iter()
        .position(|mesh| mesh.name == "CBTOWNHS01_EN.CBTOWNHS01")
        .unwrap();
    let source = &model.meshes[mesh_index];
    let materials = source.materials.as_ref().unwrap();
    assert_eq!(materials.passes.len(), 2);
    assert_eq!(materials.passes[0].stages.len(), 2);
    assert_eq!(materials.passes[0].stages[1].texture_ids, [0]);
    assert!(
        materials
            .shaders
            .iter()
            .all(|shader| shader[9] == 0 && shader[10] == 0)
    );
    let prepared = parts(&model).unwrap();
    let target: Vec<_> = prepared
        .iter()
        .filter(|part| part.binding.as_ref().unwrap().mesh == mesh_index)
        .collect();
    assert_eq!(target.len(), 2);
    for part in &target {
        let binding = part.binding.as_ref().unwrap();
        let pass = &materials.passes[binding.pass];
        assert!(pass.stages[0].face_coordinate_ids.is_none());
        let expected: Vec<_> = binding
            .vertices
            .iter()
            .map(|&vertex| pass.stages[0].coordinates[vertex])
            .collect();
        let Some(VertexAttributeValues::Float32x2(actual)) =
            part.mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!("primary texture UVs missing");
        };
        assert_eq!(actual, &expected);
        let texture_id = usize::try_from(pass.stages[0].texture_ids[0]).unwrap();
        assert_eq!(
            part.texture.as_ref().unwrap().0,
            materials.textures[texture_id].name.to_ascii_lowercase()
        );
    }
    assert!(
        target
            .iter()
            .any(|part| matches!(part.material.alpha_mode, AlphaMode::Opaque))
    );
    assert!(
        target
            .iter()
            .any(|part| matches!(part.material.alpha_mode, AlphaMode::Add))
    );
    // Color-only and alpha-only detail combiners retain their own stage-one
    // texture and UV array; neither may disappear behind the primary pass.
    for channel in [9, 10] {
        model.meshes[mesh_index].materials.as_mut().unwrap().shaders[0][channel] = 2;
        let prepared = parts(&model).unwrap();
        let active = prepared
            .iter()
            .find(|part| part.binding.as_ref().unwrap().mesh == mesh_index)
            .unwrap();
        assert!(active.detail_texture.is_some());
        assert!(active.mesh.attribute(Mesh::ATTRIBUTE_UV_1).is_some());
        assert_eq!(
            if channel == 9 {
                active.material.parameters.detail_color
            } else {
                active.material.parameters.detail_alpha
            },
            2
        );
        model.meshes[mesh_index].materials.as_mut().unwrap().shaders[0][channel] = 0;
    }
}

#[ignore = "requires original game installation"]
#[test]
fn installed_cairo_pyramid_retains_native_zero_source_color_destination_pass() {
    let model = Model::load(&assets(), "cmsmpyra").unwrap();
    let materials = model.meshes[0].materials.as_ref().unwrap();
    assert_eq!(materials.shaders[1][7], 0);
    assert_eq!(materials.shaders[1][3], 2);
    let prepared = parts(&model).unwrap();
    let pass = prepared
        .iter()
        .find(|part| part.binding.as_ref().unwrap().pass == 1)
        .unwrap();
    assert!(matches!(pass.material.alpha_mode, AlphaMode::Multiply));
    assert!(!pass.material.depth_write);
    assert_eq!(pass.material.parameters.primary_gradient, 0);
    assert_eq!(
        pass.material.parameters.alpha_test.to_bits(),
        (-1.0_f32).to_bits()
    );
    let texture = &materials.textures[1];
    assert_eq!(
        pass.texture.as_ref().unwrap().0,
        texture.name.to_ascii_lowercase()
    );
    crate::source_texture::load_mesh(&assets(), &texture.name).unwrap();
}

#[ignore = "requires original game installation"]
#[test]
fn installed_sneak_tunnel_night_light_keeps_native_screen_pass() {
    let assets = assets();
    let model = Model::load(&assets, "ubsnatk_n").unwrap();
    let index = model
        .meshes
        .iter()
        .position(|mesh| mesh.name == "UBSNATK_N.LIGHT_PLANE01")
        .unwrap();
    let source = model.meshes[index].materials.as_ref().unwrap();
    assert!(
        source
            .shaders
            .iter()
            .any(|shader| (shader[7], shader[3]) == (1, 3))
    );
    let prepared = parts(&model).unwrap();
    let pass = prepared
        .iter()
        .find(|part| {
            part.binding.as_ref().unwrap().mesh == index
                && matches!(part.material.alpha_mode, AlphaMode::Premultiplied)
        })
        .unwrap();
    let texture = &pass.texture.as_ref().unwrap().0;
    assert!(
        source
            .textures
            .iter()
            .any(|entry| entry.name.eq_ignore_ascii_case(texture))
    );
    crate::source_texture::load_mesh(&assets, texture).unwrap();
    assert!(pass.mesh.count_vertices() >= 3);
}

#[ignore = "requires original game installation"]
#[test]
fn installed_world_detail_stages_keep_their_original_textures_uvs_and_mappers() {
    for name in ["cbhangr03", "cbairport2", "pmfountain3", "pmfountain4"] {
        let model = Model::load(&assets(), name).unwrap();
        let prepared = parts(&model).unwrap();
        let mut active = 0;
        for part in &prepared {
            let Some((texture, _)) = &part.detail_texture else {
                continue;
            };
            active += 1;
            let binding = part.binding.as_ref().unwrap();
            let original = model.meshes[binding.mesh].materials.as_ref().unwrap();
            let stage = &original.passes[binding.pass].stages[1];
            assert!(
                original
                    .textures
                    .iter()
                    .any(|entry| entry.name.eq_ignore_ascii_case(texture))
            );
            assert!(!stage.coordinates.is_empty());
            assert!(part.mesh.attribute(Mesh::ATTRIBUTE_UV_1).is_some());
            crate::source_texture::load_mesh(&assets(), texture).unwrap();
            if name.starts_with("pmfountain") {
                assert!(part.texture_mappers[0].is_some());
                assert!(part.texture_mappers[1].is_some());
            }
        }
        assert!(active > 0, "{name} needs original detail passes");
    }
}
