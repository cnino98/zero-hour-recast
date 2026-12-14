//! Native bridge-center radar colors and queued terrain refresh.
use super::Radar;
use crate::hud::radar::{LAST_RASTER_PIXEL, RASTER_SIZE};
use crate::world::terrain::Terrain;
use generals_assets::virtual_assets::VirtualAssets;
use generals_sim::skirmish::Skirmish;
use std::error::Error;

struct Bridge {
    layer: u8,
    color: [f32; 3],
    pixels: Vec<(usize, [u8; 3])>,
    working: bool,
}

pub(super) struct Paint {
    bridges: Vec<Bridge>,
    samples: Option<crate::world::terrain::RadarSamples>,
    pub(super) pixels: Vec<u8>,
    generation: Option<u32>,
}

impl Paint {
    pub(super) fn new() -> Self {
        Self {
            bridges: Vec::new(),
            samples: None,
            pixels: vec![0; usize::from(RASTER_SIZE).pow(2) * 4],
            generation: None,
        }
    }

    pub(super) fn with_samples(samples: crate::world::terrain::RadarSamples) -> Self {
        Self {
            samples: Some(samples),
            ..Self::new()
        }
    }

    fn refresh(&mut self, game: &Skirmish) {
        for bridge in &mut self.bridges {
            bridge.working = game.radar_bridge_working(bridge.layer);
        }
        self.paint();
    }

    pub(super) fn terrain_color(&self, base: &[u8], index: usize) -> [u8; 3] {
        let pixels = if self.pixels[index + 3] == 0 {
            base
        } else {
            &self.pixels
        };
        [pixels[index], pixels[index + 1], pixels[index + 2]]
    }

    fn paint(&mut self) {
        self.pixels.fill(0);
        for bridge in &self.bridges {
            if bridge.working {
                for &(index, color) in &bridge.pixels {
                    self.pixels[index..index + 3].copy_from_slice(&color);
                    self.pixels[index + 3] = 255;
                }
            }
        }
    }
}

impl Radar {
    pub(crate) fn configure_bridges(
        &mut self,
        assets: &VirtualAssets,
        terrain: &Terrain,
        game: &Skirmish,
        generation: u32,
    ) -> Result<(), Box<dyn Error>> {
        let colors = crate::content::world_data::bridge_radar_colors(assets)?;
        let mut paint = Paint::new();
        for y in 0..RASTER_SIZE {
            for x in 0..RASTER_SIZE {
                let center = [
                    f32::from(x) * self.world.x / f32::from(RASTER_SIZE),
                    f32::from(y) * self.world.y / f32::from(RASTER_SIZE),
                ];
                let Some((layer, name, geometry)) = game.radar_bridge_at(center) else {
                    continue;
                };
                let group = if let Some(index) = paint
                    .bridges
                    .iter()
                    .position(|bridge| bridge.layer == layer)
                {
                    index
                } else {
                    let color = *colors
                        .get(name)
                        .ok_or_else(|| format!("Missing radar Bridge template {name}"))?;
                    paint.bridges.push(Bridge {
                        layer,
                        color: terrain.radar_bridge_color(geometry, color, self.average_z),
                        pixels: Vec::new(),
                        working: game.radar_bridge_working(layer),
                    });
                    paint.bridges.len() - 1
                };
                let index = (usize::from(LAST_RASTER_PIXEL - y) * usize::from(RASTER_SIZE)
                    + usize::from(x))
                    * 4;
                let color = pixel_color(paint.bridges[group].color, [x, y]);
                paint.bridges[group].pixels.push((index, color));
            }
        }
        paint.samples = self.bridges.samples.take();
        paint.paint();
        paint.generation = Some(generation);
        self.bridges = paint;
        Ok(())
    }

    pub(super) fn refresh_bridge_terrain(&mut self, game: &mut Skirmish, generation: u32) {
        let due = game.take_radar_terrain_refresh();
        if self.bridges.generation != Some(generation) || due {
            self.bridges.generation = Some(generation);
            self.refresh_terrain(game);
        }
    }

    fn refresh_terrain(&mut self, game: &Skirmish) {
        // Water changes do not queue refreshes. The existing native queue
        // rebuilds the whole base with current water and the original averageZ.
        if let Some(samples) = &self.bridges.samples {
            self.terrain = samples
                .pixels(|point| {
                    generals_sim::terrain::water_height(game.water_polygons(), point.to_array())
                })
                .expect("admitted radar water coordinates and polygons");
        }
        self.bridges.refresh(game);
    }
}

fn pixel_color(color: [f32; 3], [x, y]: [u16; 2]) -> [u8; 3] {
    // Every valid neighboring sample uses the chosen center bridge's same color.
    // Keep repeated addition and final division: multiplication changes rounding.
    let mut sample = [0.0; 3];
    let mut count = 0_u16;
    for _row in y.saturating_sub(1)..=(y + 1).min(LAST_RASTER_PIXEL) {
        for _column in x.saturating_sub(1)..=(x + 1).min(LAST_RASTER_PIXEL) {
            for (sum, value) in sample.iter_mut().zip(color) {
                *sum += value;
            }
            count += 1;
        }
    }
    sample.map(|value| super::byte(value / f32::from(count) * 255.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_center_color_fills_pixel_without_neighbor_palette_blending_and_restores_base_mask() {
        let color = [192.0 / 255.0, 100.0 / 255.0, 37.0 / 255.0];
        let pixel = pixel_color(color, [64, 64]);
        let mut paint = Paint::new();
        let index = (63 * 128 + 64) * 4;
        paint.bridges.push(Bridge {
            layer: 2,
            color,
            pixels: vec![(index, pixel)],
            working: true,
        });
        paint.paint();
        let water = [12, 34, 56, 255].repeat(128 * 128);
        assert_eq!(paint.terrain_color(&water, index), pixel);
        assert_eq!(paint.terrain_color(&water, index + 4), [12, 34, 56]);
        assert_eq!(
            &paint.pixels[index..index + 4],
            &[pixel[0], pixel[1], pixel[2], 255]
        );
        // A neighboring center outside the bridge keeps its underlying water/terrain;
        // the chosen bridge is not blurred into that center's samples.
        assert_eq!(&paint.pixels[index + 4..index + 8], &[0; 4]);
        paint.bridges[0].working = false;
        paint.paint();
        assert_eq!(&paint.pixels[index..index + 4], &[0; 4]);
        assert_eq!(paint.terrain_color(&water, index), [12, 34, 56]);
        paint.bridges[0].working = true;
        paint.paint();
        assert_eq!(&paint.pixels[index..index + 3], &pixel);
    }

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/radar/bridges/tests/installed_items.rs"
    ));

    #[test]
    fn bridge_color_uses_native_repeated_addition_for_each_clipped_neighborhood() {
        // An encoded channel chosen to expose the difference from returning the
        // original channel or replacing repeated addition with multiplication.
        let color = [85.0 / 255.0; 3];
        assert_eq!(pixel_color(color, [0, 0]), [85; 3]);
        assert_eq!(pixel_color(color, [0, 64]), [85; 3]);
        assert_eq!(pixel_color(color, [64, 64]), [84; 3]);
    }
}
