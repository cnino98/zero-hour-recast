use super::geometry;

use crate::render::source_material::SourceMaterial;

use bevy::{mesh::VertexAttributeValues, prelude::*};

#[test]
fn alpha_test_sprite_has_original_depth_cutout_and_texture_only_gradient() {
    use crate::effects::particles::{Pose, Shader, Texture, tests};
    let mut templates: Vec<_> = ["alpha", "additive", "alpha-test"]
        .map(tests::template)
        .into_iter()
        .collect();
    templates[1].drawing.shader = Shader::Additive;
    templates[2].drawing.shader = Shader::AlphaTest;
    let mut particles = tests::system(templates);
    let mut images = Assets::<Image>::default();
    let texture = images.add(Image::default());
    particles.textures.push(Texture {
        image: None,
        handle: Some(texture.clone()),
        materials: [None, None, None],
    });
    for index in 0..3 {
        particles.create(index, Pose::at([0.0; 3]), None, &mut |low, _| low);
    }
    particles.logic(0, &mut |low, _| low, &|_| 0.0);
    let mut materials = Assets::<SourceMaterial>::default();
    super::upload_materials(&mut particles, &mut materials);
    let handles: Vec<_> = particles.textures[0]
        .materials
        .iter()
        .map(|material| material.clone().unwrap())
        .collect();
    assert_ne!(handles[0], handles[1]);
    assert_ne!(handles[1], handles[2]);
    for (index, handle) in handles.iter().enumerate() {
        let material = materials.get(handle).unwrap();
        assert_eq!(material.texture, Some(texture.clone()));
        assert_eq!(material.parameters.vertex_diffuse, 3);
        if index < 2 {
            assert!(material.double_sided && !material.depth_write);
            assert_eq!(material.parameters.primary_gradient, 1);
        }
    }
    let tested = materials.get(&handles[2]).unwrap();
    assert!(matches!(
        materials.get(&handles[0]).unwrap().alpha_mode,
        AlphaMode::Blend
    ));
    assert!(matches!(
        materials.get(&handles[1]).unwrap().alpha_mode,
        AlphaMode::Add
    ));
    assert!(matches!(tested.alpha_mode, AlphaMode::Mask(_)));
    assert!(tested.depth_write && !tested.double_sided);
    assert_eq!(tested.parameters.primary_gradient, 0);
    assert_eq!(
        tested.parameters.alpha_test.to_bits(),
        (96.0_f32 / 255.0).to_bits()
    );
    super::upload_materials(&mut particles, &mut materials);
    assert_eq!(materials.len(), 3);
}

#[test]
fn comparison_keeps_every_attribute_bit_and_index_representation() {
    use bevy::{
        asset::RenderAssetUsages, mesh::Indices, render::render_resource::PrimitiveTopology,
    };
    let original = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0_f32, 1.0, 2.0]; 3])
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0_f32, 1.0, 0.0]; 3])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0_f32, 1.0]; 3])
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0_f32, 1.0, 0.0, 1.0]; 3])
    .with_inserted_indices(Indices::U32(vec![0, 1, 2]));
    assert!(geometry::matches(&original, &original));
    for attribute in [
        Mesh::ATTRIBUTE_POSITION,
        Mesh::ATTRIBUTE_NORMAL,
        Mesh::ATTRIBUTE_UV_0,
        Mesh::ATTRIBUTE_COLOR,
    ] {
        let mut changed = original.clone();
        match changed.attribute_mut(attribute).unwrap() {
            VertexAttributeValues::Float32x2(values) => values[0][0] = -0.0,
            VertexAttributeValues::Float32x3(values) => values[0][0] = -0.0,
            VertexAttributeValues::Float32x4(values) => values[0][0] = -0.0,
            _ => panic!("particle attribute format"),
        }
        assert!(!geometry::matches(&original, &changed));
    }
    let mut changed = original.clone();
    changed.insert_indices(Indices::U32(vec![0, 2, 1]));
    assert!(!geometry::matches(&original, &changed));
    changed.insert_indices(Indices::U16(vec![0, 1, 2]));
    assert!(!geometry::matches(&original, &changed));
    changed = original.clone();
    changed.remove_attribute(Mesh::ATTRIBUTE_NORMAL);
    assert!(!geometry::matches(&original, &changed));
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/particles/render/upload_tests/installed_tests.rs"
));

#[test]
fn culled_particles_do_not_reach_uploaded_quads_or_volume_first_size() {
    use crate::effects::particles::{Pose, Style, tests};
    let mut rules = tests::template("ground-edge-cloud");
    rules.drawing.style = Style::Volume(2);
    rules.burst_count = crate::effects::particles::Range {
        low: 2.0,
        high: 2.0,
    };
    let mut particles = tests::system(vec![rules]);
    particles.create(0, Pose::at([0.0; 3]), None, &mut |low, _| low);
    particles.logic(0, &mut |low, _| low, &|_| 0.0);
    let emitter = &mut particles.emitters[0];
    emitter.particles[0].culled = true;
    emitter.particles[0].size = 1000.0;
    emitter.particles[1].position = [0.0, 100.0, 0.0];
    emitter.particles[1].size = 10.0;
    let camera = Transform::IDENTITY.compute_affine();
    let mesh = super::mesh(emitter, &particles.templates[0], camera.inverse(), camera).unwrap();
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("particle positions");
    };
    // One surviving native point, two volume layers, four vertices per quad.
    assert_eq!(positions.len(), 8);
    assert_eq!(mesh.indices().unwrap().len(), 12);
    // The second layer moves toward camera by first visible size * 0.1/depth,
    // converted from source units to render units: 10 * 0.05 / 10 = 0.05.
    assert_eq!(positions[0][2].to_bits(), (-10.0_f32).to_bits());
    assert_eq!(positions[4][2].to_bits(), (-9.95_f32).to_bits());
}
