//! Asset/runtime checks, separate from an original-engine numeric comparison.

use super::{Particles, Pose};

use std::error::Error;

fn verify_runtime(mut particles: Particles) -> Result<(), Box<dyn Error>> {
    struct DiagnosticRandom;
    impl super::Random for DiagnosticRandom {
        fn real(&mut self, low: f32, high: f32) -> f32 {
            if low >= high {
                high
            } else {
                let width = high - low;
                let offset = width * 0.75;
                low + offset
            }
        }
        fn integer(&mut self, bounds: [u32; 2]) -> u32 {
            bounds[1]
        }
    }
    let mut random = DiagnosticRandom;
    let mut created = vec![false; particles.templates.len()];
    let mut indefinite = 0;
    for index in 0..particles.templates.len() {
        // Exercise each root and its authored descendants with the real global
        // cap. Spawning the entire catalog together starves unrelated effects.
        particles.clear_emitters();
        particles.create(index, Pose::at([100.0, 200.0, 30.0]), None, &mut random);
        indefinite += observe_family(&mut particles, &mut created, &mut random)?;
    }
    for (index, emitted) in created.into_iter().enumerate() {
        let rules = &particles.templates[index];
        let expected = rules.burst_count.high >= 1.0
            || particles
                .templates
                .iter()
                .any(|template| template.slave == Some(index));
        if emitted != expected {
            return Err(format!(
                "{} emission mismatch: expected={expected}, emitted={emitted}",
                rules.name
            )
            .into());
        }
    }
    println!(
        "Particle assets: {} authored templates loaded, checked nonzero/zero bursts, finite particles and destruction drain; retained {indefinite} authored indefinite particles",
        particles.templates.len(),
    );
    Ok(())
}

fn observe_family(
    particles: &mut Particles,
    created: &mut [bool],
    random: &mut impl super::Random,
) -> Result<usize, Box<dyn Error>> {
    // Every authored system gets the same observation window after its actual
    // constructor delay, including the infantry fire sequence's delayed bursts.
    let mut delay = particles
        .emitters
        .iter()
        .map(|emitter| emitter.delay)
        .fold(0.0_f32, f32::max);
    let mut observation = 32;
    let mut frame = 0;
    while observation > 0 {
        particles.logic(frame, random, &|_| 0.0);
        particles.draw(1.0);
        observe_particles(particles, created)?;
        frame += 1;
        if delay > 0.0 {
            delay -= 1.0;
        } else {
            observation -= 1;
        }
    }
    for emitter in &mut particles.emitters {
        emitter.lifecycle.destroyed = true;
    }
    // Destruction retains existing particles. SCUD/Tomahawk trails live 250
    // frames, beyond the earlier rifle/missile fixture's fixed cutoff. Include
    // each current delay plus actual remaining lifetime and one retirement pass
    // per possible slave ancestor, without changing authored runtime lifetimes.
    let remaining = particles
        .emitters
        .iter()
        .map(|emitter| {
            let lifetime = emitter
                .particles
                .iter()
                .map(|particle| particle.remaining)
                .fold(0.0_f32, f32::max);
            f64::from(emitter.delay) + f64::from(lifetime)
        })
        .fold(0.0_f64, f64::max);
    let mut budget = particles
        .emitters
        .iter()
        .fold(remaining, |frames, _| frames + 1.0);
    while budget > 0.0 && !particles.emitters.is_empty() {
        particles.logic(frame, random, &|_| 0.0);
        particles.draw(1.0);
        frame += 1;
        budget -= 1.0;
    }
    retained_indefinite(particles)
}

fn observe_particles(particles: &Particles, created: &mut [bool]) -> Result<(), Box<dyn Error>> {
    for emitter in &particles.emitters {
        created[emitter.template] |= !emitter.particles.is_empty();
        for particle in &emitter.particles {
            if !particle
                .position
                .iter()
                .chain(&particle.color)
                .all(|value| value.is_finite())
                || !particle.size.is_finite()
            {
                return Err(format!(
                    "{} produced nonfinite particle",
                    particles.templates[emitter.template].name,
                )
                .into());
            }
        }
    }
    Ok(())
}

fn retained_indefinite(particles: &Particles) -> Result<usize, Box<dyn Error>> {
    let mut count = 0;
    for emitter in &particles.emitters {
        // Destroy stops emission; a zero-lifetime particle can retain its system.
        // Native finite slave systems also hold their empty master until retirement.
        let pending_slave = emitter.slave.is_some_and(|id| {
            particles.emitters.iter().any(|slave| {
                slave.id == id && particles.templates[slave.template].system_lifetime != 0.0
            })
        });
        if emitter
            .particles
            .iter()
            .any(|particle| particle.remaining != 0.0)
            || (emitter.particles.is_empty() && !pending_slave)
        {
            return Err(format!(
                "destroyed authored effect did not drain: {}",
                particles.templates[emitter.template].name
            )
            .into());
        }
        count += emitter.particles.len();
    }
    Ok(count)
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/particles/verification/installed_tests.rs"
));

#[cfg(test)]
mod tests {
    #[test]
    fn independent_roots_each_receive_the_original_particle_budget() {
        use crate::effects::particles::tests::{system, template};
        let mut particles = system(["smoke", "flash", "dust"].map(template).into());
        particles.admission.maximum = 1;
        super::verify_runtime(particles).unwrap();
    }

    #[test]
    fn runtime_verification_observes_original_delays_beyond_the_initial_window() {
        let mut delayed =
            crate::effects::particles::tests::template("FireInfantrySmallSub2 timing");
        delayed.initial_delay.low = 37.0;
        delayed.initial_delay.high = 37.0;
        let particles = crate::effects::particles::tests::system(vec![delayed]);
        super::verify_runtime(particles).unwrap();
    }

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/particles/verification/tests/installed_tests.rs"
    ));
}
