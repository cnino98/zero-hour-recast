use super::*;
use crate::{
    effects::particles::{
        Pose,
        tests::{system, template},
    },
    persistence::{decode_value, encode_value},
};

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/particles/saved_tests.rs"
));

fn populated() -> Particles {
    let mut source = template("saved parent");
    source.system_lifetime = 0.0;
    source.lifetime.low = 20.0;
    source.lifetime.high = 20.0;
    source.slave = Some(1);
    let mut child = template("saved slave");
    child.system_lifetime = 0.0;
    let mut particles = system(vec![source, child]);
    particles.create(0, Pose::at([10.0, 20.0, 30.0]), None, &mut |low, _| low);
    for frame in 0..3 {
        particles.logic(frame, &mut |low, _| low, &|_| 0.0);
        particles.draw(0.5);
    }
    assert!(particles.emitters.iter().any(|e| !e.particles.is_empty()));
    particles
}

#[test]
fn restored_live_particle_chains_keep_fractional_motion_and_retirement() {
    let mut original = populated();
    let bytes = encode_value(&Saved::capture(&original)).unwrap();
    let saved: Saved = decode_value(&bytes).unwrap();
    let mut restored = populated();
    saved.restore(&mut restored, 9);
    for frame in 3..40 {
        if frame == 7 {
            for particles in [&mut original, &mut restored] {
                for emitter in &mut particles.emitters {
                    emitter.lifecycle.stopped = true;
                }
            }
        }
        for particles in [&mut original, &mut restored] {
            particles.draw(0.5);
            particles.logic(frame, &mut |low, _| low, &|_| 0.0);
        }
        assert_eq!(
            encode_value(&Saved::capture(&original)).unwrap(),
            encode_value(&Saved::capture(&restored)).unwrap()
        );
    }
    assert!(original.emitters.iter().all(|e| e.particles.is_empty()));
}

#[test]
fn malformed_particle_floats_are_rejected_without_restricting_signed_source_values() {
    let mut particles = populated();
    let emitter = particles
        .emitters
        .iter_mut()
        .find(|e| !e.particles.is_empty())
        .unwrap();
    emitter.delay = -0.5;
    emitter.remaining = -1.0;
    emitter.particles[0].remaining = -0.25;
    emitter.particles[0].size_rate = -2.0;
    assert!(validation::emitter(emitter, 0));
    assert!(validation::particle(&emitter.particles[0]));
    for field in [0, 1, 2, 3] {
        let mut bad = emitter.clone();
        match field {
            0 => bad.transform.axes[1][2] = f32::NAN,
            1 => bad.lifetime = Some(f32::INFINITY),
            2 => bad.wind.angle = f32::NAN,
            _ => bad.velocity_multiplier[2] = f32::NEG_INFINITY,
        }
        assert!(!validation::emitter(&bad, 0));
    }
    for field in [0, 1, 2, 3] {
        let mut bad = emitter.particles[0].clone();
        match field {
            0 => bad.velocity[1] = f32::NAN,
            1 => bad.remaining = f32::INFINITY,
            2 => bad.color_keys[7].0[2] = f32::NAN,
            _ => bad.angular_damping = f32::NEG_INFINITY,
        }
        assert!(!validation::particle(&bad));
    }
}
