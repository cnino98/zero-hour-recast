//! SH `W3DPoliceCarDraw`: authored siren frames and persistent scene light colors.
use super::{Player, data::Draw};
use generals_assets::w3d::animation::Clip;
use std::collections::BTreeMap;

pub(super) fn advance(
    player: &mut Player,
    draw: &Draw,
    clips: &BTreeMap<String, Clip>,
    step: f32,
) -> Option<[f32; 3]> {
    if !draw.police || player.model.is_none() {
        return None;
    }
    let count = player
        .animation(draw)
        .and_then(|(_, motion)| clips.get(&motion.name))
        .map(|clip| clip.frame_count);
    let frame = player
        .police_frame
        .as_mut()
        .expect("police drawable constructor frame");
    if let Some(count) = count {
        let increment = 0.25 * step;
        *frame += increment;
        if *frame > f32::from(count) - 1.0 {
            *frame = 0.0;
        }
        player.frame = *frame;
        player.manual_animation = true;
        player.restart_clock = false;
    }
    Some(color(*frame))
}

pub(super) fn update_light(
    lights: &mut BTreeMap<(u32, usize, u64, usize), u64>,
    battle: &crate::playtest::Match,
    id: usize,
    module: usize,
    color: [f32; 3],
    particles: &mut crate::effects::particles::Particles,
) {
    let game = &battle.simulation;
    let key = (
        battle.generation,
        id,
        game.entities[id].drawable_birth(),
        module,
    );
    let mut position = game.object_position(id);
    position[2] += 8.0;
    let ambient = color.map(|value| value / 2.0);
    let light = lights
        .entry(key)
        .or_insert_with(|| particles.pulses.create_persistent());
    if !particles
        .pulses
        .set_persistent(*light, position, color, ambient, [3.0, 20.0])
    {
        *light = particles.pulses.create_persistent();
        assert!(
            particles
                .pulses
                .set_persistent(*light, position, color, ambient, [3.0, 20.0])
        );
    }
}

pub(super) fn retire_lights(
    lights: &mut BTreeMap<(u32, usize, u64, usize), u64>,
    battle: &crate::playtest::Match,
    particles: &mut crate::effects::particles::Particles,
) {
    lights.retain(|&(generation, id, birth, _), handle| {
        let alive = generation == battle.generation
            && battle
                .simulation
                .entities
                .get(id)
                .is_some_and(|actor| actor.has_drawable() && actor.drawable_birth() == birth);
        if !alive {
            particles.pulses.fade(*handle, 5);
        }
        alive
    });
}

fn color(frame: f32) -> [f32; 3] {
    if frame < 3.0 {
        [1.0, 0.5, 0.0]
    } else if frame < 6.0 {
        [1.0, 0.0, 0.0]
    } else if frame < 7.0 {
        [1.0, 0.5, 0.0]
    } else if frame < 9.0 {
        [0.5 + (9.0 - frame) / 4.0, 0.0, (frame - 5.0) / 6.0]
    } else if frame < 12.0 {
        [0.0, 0.0, 1.0]
    } else if frame <= 14.0 {
        [
            (frame - 11.0) / 3.0,
            (frame - 11.0) / 3.0,
            (14.0 - frame) / 2.0,
        ]
    } else {
        [0.0; 3]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn police_siren_color_keeps_original_piecewise_boundaries() {
        for (frame, expected) in [
            (0.0, [1.0_f32, 0.5, 0.0]),
            (3.0, [1.0, 0.0, 0.0]),
            (6.0, [1.0, 0.5, 0.0]),
            (7.0, [1.0, 0.0, 1.0 / 3.0]),
            (9.0, [0.0, 0.0, 1.0]),
            (12.0, [1.0 / 3.0, 1.0 / 3.0, 1.0]),
            (14.0, [1.0, 1.0, 0.0]),
            (14.5, [0.0; 3]),
        ] {
            assert_eq!(color(frame).map(f32::to_bits), expected.map(f32::to_bits));
        }
    }
}
