use super::*;
#[cfg(local_validation)]
use crate::effects::light_pulse::Pool;
#[cfg(local_validation)]
use crate::validation::skirmish_verification::advance_until;
#[cfg(local_validation)]
use crate::validation::skirmish_verification::construct;
#[cfg(local_validation)]
use crate::validation::skirmish_verification::friendly_entity;
#[cfg(local_validation)]
use crate::validation::skirmish_verification::produce_type;
#[cfg(local_validation)]
use generals_assets::virtual_assets::VirtualAssets;
#[cfg(local_validation)]
use generals_sim::skirmish::Faction;
#[cfg(local_validation)]
use generals_sim::skirmish::Kind;

#[test]
fn native_spheres_reject_exact_tangency_before_attenuation() {
    assert!(!intersects(Vec3::ZERO, 2.0, Vec3::new(5.0, 0.0, 0.0), 3.0));
    assert!(intersects(
        Vec3::ZERO,
        2.0,
        Vec3::new(f32::from_bits(5.0_f32.to_bits() - 1), 0.0, 0.0),
        3.0
    ));
    assert!(!intersects(
        Vec3::ZERO,
        2.0,
        Vec3::new(f32::from_bits(5.0_f32.to_bits() + 1), 0.0, 0.0),
        3.0
    ));
}

#[test]
fn source_environment_keeps_ties_and_all_overlapping_ambient_beyond_four_lights() {
    let mut material =
        SourceMaterial::new([1.0; 3], [1.0; 3], [0.0; 3], 1.0, AlphaMode::Opaque, false);
    material.parameters.light_color = [Vec4::new(1.0, 0.0, 0.0, 0.0); 4];
    material.parameters.light_direction =
        std::array::from_fn(|index| Vec3::X.extend(f32::from(u16::try_from(index).unwrap())));
    let pulses: Vec<_> = (0..5)
        .map(|_| Sample {
            position: [0.0; 3],
            color: [1.0, 0.0, 0.0],
            ambient: [1.0, 0.0, 0.0],
            inner_radius: 1.0,
            outer_radius: 21.0,
        })
        .collect();
    environment(&mut material.parameters, Vec3::ZERO, 2.0, &pulses);
    // Equal native contributions preserve the four earlier global-light slots.
    assert!(
        material
            .parameters
            .point_position
            .iter()
            .all(|point| point.w.to_bits() == 0.0_f32.to_bits())
    );
    for (index, direction) in material.parameters.light_direction.iter().enumerate() {
        assert_eq!(
            direction.w.to_bits(),
            f32::from(u16::try_from(index).unwrap()).to_bits()
        );
    }
    // All five accepted lights add ambient even though no point won a slot.
    assert_eq!(
        material.parameters.scene_ambient.x.to_bits(),
        1.0_f32.to_bits()
    );
}

#[test]
fn point_coefficients_use_source_double_intermediate_and_native_coordinates() {
    let mut material =
        SourceMaterial::new([1.0; 3], [1.0; 3], [0.0; 3], 1.0, AlphaMode::Opaque, false);
    let radius = 31.7_f32;
    let pulse = Sample {
        position: [1234.567, 2789.123, 17.3],
        color: [1.0, 0.5, 0.25],
        ambient: [1.0, 0.5, 0.25],
        inner_radius: 1.0,
        outer_radius: radius,
    };
    let center = Vec3::new(1243.891, 2791.137, 21.47);
    let delta = Vec3::from_array(pulse.position) - center;
    let distance = squared_length(delta).sqrt();
    let expected = (1.0_f64 - (f64::from(distance) - 1.0) / (f64::from(radius) - 1.0))
        .to_f32()
        .unwrap();
    assert_eq!(
        center_attenuation(distance, 1.0, radius).to_bits(),
        expected.to_bits()
    );
    environment(&mut material.parameters, center, 2.0, &[pulse]);
    assert_eq!(
        material.parameters.point_position[0].w.to_bits(),
        radius.to_bits()
    );
    assert_eq!(
        material.parameters.point_ambient[0].w.to_bits(),
        (8.0_f64 / (f64::from(radius) * f64::from(radius)))
            .to_f32()
            .unwrap()
            .to_bits()
    );
    let raw = DrawPose {
        position: [1234.567, 2789.123, 17.3],
        basis: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    };
    assert_eq!(
        raw.point([0.0; 3]).map(f32::to_bits),
        raw.position.map(f32::to_bits)
    );
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/light_environment/tests/installed_items.rs"
));

#[test]
fn police_environment_keeps_half_ambient_and_three_unit_inner_range() {
    let mut material =
        SourceMaterial::new([1.0; 3], [1.0; 3], [0.0; 3], 1.0, AlphaMode::Opaque, false);
    material.parameters.light_color = [Vec4::ZERO; 4];
    material.parameters.scene_ambient = Vec4::ZERO;
    let light = Sample {
        position: [0.0, 0.0, 3.0],
        color: [0.25, 0.0, 0.0],
        ambient: [0.125, 0.0, 0.0],
        inner_radius: 3.0,
        outer_radius: 20.0,
    };
    environment(&mut material.parameters, Vec3::ZERO, 2.0, &[light]);
    assert_eq!(
        material.parameters.scene_ambient.x.to_bits(),
        (31.0_f32 / 255.0).to_bits()
    );
    assert_eq!(
        material.parameters.point_ambient[0].x.to_bits(),
        0.125_f32.to_bits()
    );
    assert_eq!(
        material.parameters.light_direction[0].w.to_bits(),
        (0.1_f64 / 3.0).to_f32().unwrap().to_bits()
    );
}
