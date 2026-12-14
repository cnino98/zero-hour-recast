#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/particles/system/tests/installed_tests.rs"
));

#[cfg(local_validation)]
mod paired {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/particles/system/tests/paired.rs"
    ));
}
#[cfg(local_validation)]
mod reference {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/particles/system/tests/reference.rs"
    ));
}

use super::*;
use crate::effects::particles::tests::{system, template};

fn assert_indices(particles: &Particles) {
    assert_eq!(particles.emitter_indices.len(), particles.emitters.len());
    for (index, emitter) in particles.emitters.iter().enumerate() {
        assert_eq!(particles.emitter_index(emitter.id), Some(index));
    }
}

#[test]
fn indexed_emitters_preserve_linked_lifetimes_order_and_cumulative_retirement() {
    let mut parent = template("parent");
    parent.slave = Some(1);
    parent.attached = Some(2);
    let mut slave = template("slave");
    slave.system_lifetime = 0.0;
    let mut child = template("controlled");
    child.system_lifetime = 0.0;
    let mut particles = system(vec![parent, slave, child, template("unrelated")]);
    let mut draws = 0;
    let mut random = |low, _| {
        draws += 1;
        low
    };
    for cycle in 0..32 {
        let parent = particles.create(0, Pose::at([10.0, 20.0, 30.0]), None, &mut random);
        let slave = particles.emitters[particles.emitter_index(parent).unwrap()]
            .slave
            .unwrap();
        assert!(
            slave > parent,
            "slave constructor consumes the next source ID"
        );
        assert!(particles.emitter_index(slave) < particles.emitter_index(parent));
        let unrelated: Vec<_> = (0..64)
            .map(|_| particles.create(3, Pose::at([0.0; 3]), None, &mut random))
            .collect();
        particles.logic(cycle * 16, &mut random, &|_| 0.0);
        assert_indices(&particles);
        let parent_index = particles.emitter_index(parent).unwrap();
        let controlled = particles.emitters[parent_index].particles[0]
            .controlled
            .unwrap();
        assert_eq!(
            particles.emitters[particles.emitter_index(controlled).unwrap()].control_particle,
            Some((parent, 0))
        );
        particles.destroy(parent);
        assert!(
            particles.emitters[particles.emitter_index(slave).unwrap()]
                .lifecycle
                .destroyed
        );
        assert!(unrelated.iter().all(|id| {
            !particles.emitters[particles.emitter_index(*id).unwrap()]
                .lifecycle
                .destroyed
        }));
        for frame in 1..16 {
            particles.draw(1.0);
            particles.logic(cycle * 16 + frame, &mut random, &|_| 0.0);
            assert_indices(&particles);
            assert!(particles.emitters.windows(2).all(|pair| {
                // Only the recursive slave precedes its lower-ID master.
                pair[0].id < pair[1].id || pair[1].slave == Some(pair[0].id)
            }));
        }
        assert!(
            particles.emitters.is_empty(),
            "finite particles and their chains must drain"
        );
        assert!(particles.emitter_index(parent).is_none());
        assert!(particles.emitter_index(slave).is_none());
        assert!(particles.emitter_index(controlled).is_none());
    }
    assert!(draws > 0);
    assert!(particles.next_id > 2000);
    particles.clear_emitters();
    assert_indices(&particles);
}

#[test]
fn indexed_lookup_work_depends_on_live_emitters_not_retired_ids() {
    let mut particles = system(vec![template("lookup")]);
    let mut random = |low, _| low;
    for _ in 0..32 {
        for _ in 0..128 {
            particles.create(0, Pose::at([0.0; 3]), None, &mut random);
        }
        particles.clear_emitters();
    }
    for _ in 0..1024 {
        particles.create(0, Pose::at([0.0; 3]), None, &mut random);
    }
    let mut reference_probes = 0;
    for emitter in &particles.emitters {
        let reference = particles.emitters.iter().position(|candidate| {
            reference_probes += 1;
            candidate.id == emitter.id
        });
        assert_eq!(particles.emitter_index(emitter.id), reference);
    }
    assert_eq!(reference_probes, 1024 * 1025 / 2);
    assert_eq!(particles.emitter_indices.len(), 1024);
    assert_eq!(particles.next_id, 5120);
    assert!(particles.emitter_index(0).is_none());
    assert!(particles.emitter_index(u64::MAX).is_none());
}

#[test]
fn expiring_controller_destroys_the_entire_controlled_slave_chain() {
    let mut parent = template("parent");
    parent.attached = Some(1);
    let mut child = template("controlled");
    child.system_lifetime = 0.0;
    child.slave = Some(2);
    let mut slave = template("controlled slave");
    slave.system_lifetime = 0.0;
    let mut particles = system(vec![parent, child, slave]);
    let mut random = |low, _| low;
    let parent = particles.create(0, Pose::at([0.0; 3]), None, &mut random);
    particles.logic(0, &mut random, &|_| 0.0);
    let index = particles.emitter_index(parent).unwrap();
    let child = particles.emitters[index].particles[0].controlled.unwrap();
    let child_index = particles.emitter_index(child).unwrap();
    let slave = particles.emitters[child_index].slave.unwrap();
    // The controller expires in update, without an explicit system destruction.
    particles.emitters[index].particles[0].remaining = 1.0;
    particles.logic(1, &mut random, &|_| 0.0);
    for id in [child, slave] {
        assert!(
            particles
                .emitter_index(id)
                .is_none_or(|index| particles.emitters[index].lifecycle.destroyed)
        );
    }
}
