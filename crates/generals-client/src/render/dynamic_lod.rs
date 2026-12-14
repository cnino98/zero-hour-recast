//! SH GameLOD.cpp712–747 and W3DDisplay.cpp1018–1048/1857: displayed FPS selects slow-death scale.
use bevy::prelude::*;
use generals_assets::{content, virtual_assets::VirtualAssets};
use std::error::Error;

struct Level {
    minimum_fps: i32,
    slow_death_scale: f32,
    particle_minimum: u8,
    particle_skip_minimum: u8,
    particle_skip_mask: u32,
}

#[derive(Resource)]
pub struct DynamicLod {
    levels: [Level; 4],
    enabled: bool,
    occluded: bool,
    particle_maximum: usize,
}

pub fn load(
    assets: &VirtualAssets,
    detail: &crate::settings::graphics_settings::GameLod,
) -> Result<DynamicLod, Box<dyn Error>> {
    let source = content::scan(assets.read("data/ini/gamelod.ini")?)?;
    let levels = levels(&source)?;
    Ok(DynamicLod {
        particle_maximum: detail.max_particles,
        levels,
        enabled: detail.switches[6],
        occluded: false,
    })
}

fn levels(source: &content::ContentFile) -> Result<[Level; 4], Box<dyn Error>> {
    let mut levels = std::array::from_fn(|_| Level {
        minimum_fps: 0,
        slow_death_scale: 1.0,
        particle_minimum: 1,
        particle_skip_minimum: 1,
        particle_skip_mask: 0,
    });
    for (index, name) in ["Low", "Medium", "High", "VeryHigh"]
        .into_iter()
        .enumerate()
    {
        for definition in source
            .declarations
            .iter()
            .filter(|item| item.kind == "DynamicGameLOD" && item.name.eq_ignore_ascii_case(name))
        {
            for line in definition.lines.iter().filter(|line| line.depth == Some(0)) {
                match line.tokens[0].as_str() {
                    "MinimumFPS" => {
                        levels[index].minimum_fps = crate::skirmish_data::scalar(line)?.parse()?;
                    }
                    "MinParticlePriority" => {
                        levels[index].particle_minimum =
                            crate::effects::particles::admission::priority(
                                crate::skirmish_data::scalar(line)?,
                            )?;
                    }
                    "MinParticleSkipPriority" => {
                        levels[index].particle_skip_minimum =
                            crate::effects::particles::admission::priority(
                                crate::skirmish_data::scalar(line)?,
                            )?;
                    }
                    "ParticleSkipMask" => {
                        levels[index].particle_skip_mask =
                            crate::skirmish_data::scalar(line)?.parse()?;
                    }
                    "SlowDeathScale" => {
                        levels[index].slow_death_scale = crate::skirmish_data::finite_number(
                            crate::skirmish_data::scalar(line)?,
                        )?;
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(levels)
}

impl DynamicLod {
    fn level(&self, fps: f32) -> usize {
        let integer_fps = fps.trunc();
        if self.enabled {
            (0..self.levels.len())
                .rev()
                .find(|&index| f64::from(self.levels[index].minimum_fps) < f64::from(integer_fps))
                .unwrap_or(0)
        } else {
            3
        }
    }
    #[cfg(test)]
    fn scale(&self, fps: f32) -> f32 {
        self.levels[self.level(fps)].slow_death_scale
    }
}

pub fn update(
    mut data: ResMut<DynamicLod>,
    frames: Res<crate::render::frame_stats::PresentedFrames>,
    mut battle: ResMut<crate::playtest::Match>,
    mut particles: ResMut<crate::effects::particles::Particles>,
    mut occlusion: MessageReader<bevy::window::WindowOccluded>,
    scripts: Option<Res<crate::world::shell_presentation::Settings>>,
    detail: Option<Res<crate::settings::graphics_settings::GameLod>>,
) {
    for event in occlusion.read() {
        data.occluded = event.occluded;
    }
    if data.occluded {
        return;
    }
    let average_fps = frames.into_inner().average();
    if let Some(detail) = detail {
        data.enabled = detail.switches[6];
        data.particle_maximum = detail.max_particles;
    }
    let index = if scripts
        .is_none_or(|s| s.enabled(crate::world::shell_presentation::Switch::DynamicLod))
    {
        data.level(average_fps)
    } else {
        3
    };
    let level = &data.levels[index];
    battle.simulation.slow_death_scale = level.slow_death_scale;
    particles.admission.maximum = data.particle_maximum;
    particles.admission.level(
        index,
        level.particle_minimum,
        level.particle_skip_minimum,
        level.particle_skip_mask,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lod_uses_strict_integer_thresholds_and_disabled_forces_very_high() {
        let mut lod = DynamicLod {
            levels: [
                Level {
                    minimum_fps: 0,
                    slow_death_scale: 0.0,
                    particle_minimum: 1,
                    particle_skip_minimum: 1,
                    particle_skip_mask: 0,
                },
                Level {
                    minimum_fps: 10,
                    slow_death_scale: 0.3,
                    particle_minimum: 1,
                    particle_skip_minimum: 1,
                    particle_skip_mask: 0,
                },
                Level {
                    minimum_fps: 20,
                    slow_death_scale: 0.5,
                    particle_minimum: 1,
                    particle_skip_minimum: 1,
                    particle_skip_mask: 0,
                },
                Level {
                    minimum_fps: 25,
                    slow_death_scale: 1.0,
                    particle_minimum: 1,
                    particle_skip_minimum: 1,
                    particle_skip_mask: 0,
                },
            ],
            enabled: true,
            particle_maximum: 2500,
            occluded: false,
        };
        assert_eq!(lod.scale(25.99).to_bits(), 0.5_f32.to_bits());
        assert_eq!(lod.scale(26.0).to_bits(), 1.0_f32.to_bits());
        assert_eq!(lod.scale(10.99).to_bits(), 0.0_f32.to_bits());
        lod.enabled = false;
        assert_eq!(lod.scale(0.0).to_bits(), 1.0_f32.to_bits());
    }
}
