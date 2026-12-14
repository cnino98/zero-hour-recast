//! Finite-state admission preserves native signed rates and expired lifetimes.
use super::super::{Emitter, Particle, Pose, fire, model_states};

fn pose(value: &Pose) -> bool {
    value
        .position
        .iter()
        .chain(value.axes.iter().flatten())
        .all(|v| v.is_finite())
}

pub(super) fn emitter(value: &Emitter, objects: usize) -> bool {
    pose(&value.transform)
        && value.wind.valid_saved()
        && [
            value.delay,
            value.burst_delay,
            value.remaining,
            value.size_bonus,
            value.size_multiplier,
            value.burst_multiplier,
        ]
        .into_iter()
        .all(f32::is_finite)
        && value.velocity_multiplier.iter().all(|v| v.is_finite())
        && value.radius.is_none_or(f32::is_finite)
        && value.lifetime.is_none_or(f32::is_finite)
        && value
            .wind_origin
            .iter()
            .chain(value.previous.iter())
            .flatten()
            .all(|v| v.is_finite())
        && value
            .object_attachment
            .as_ref()
            .is_none_or(|(id, matrix)| *id < objects && pose(matrix))
        && value.drawable_attachment.is_none_or(|(id, _)| id < objects)
        && value
            .drawable_offset
            .as_ref()
            .is_none_or(|offset| match offset {
                model_states::Attachment::Local(matrix)
                | model_states::Attachment::World(matrix) => pose(matrix),
            })
        && value
            .fire_attachment
            .as_ref()
            .is_none_or(|attachment| match attachment {
                fire::Attachment::Object(id) => *id < objects,
                fire::Attachment::Projectile(_) => true,
            })
}

pub(super) fn particle(value: &Particle) -> bool {
    [
        value.damping,
        value.remaining,
        value.angle,
        value.angular_rate,
        value.angular_damping,
        value.size,
        value.size_rate,
        value.size_damping,
        value.alpha,
        value.alpha_rate,
        value.color_scale,
        value.wind_randomness,
    ]
    .into_iter()
    .all(f32::is_finite)
        && value
            .position
            .iter()
            .chain(&value.velocity)
            .chain(&value.color)
            .chain(&value.color_rate)
            .all(|v| v.is_finite())
        && value.up_emitter.iter().flatten().all(|v| v.is_finite())
        && value.alpha_keys.iter().all(|(v, _)| v.is_finite())
        && value
            .color_keys
            .iter()
            .all(|(v, _)| v.iter().all(|c| c.is_finite()))
}
