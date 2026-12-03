//! Native radar tile mip colors, height modulation and nine-sample averaging.
use crate::radar::{LAST_RASTER_PIXEL, RASTER_SIZE};
use crate::world_data::{RENDER_TO_SOURCE, SOURCE_TO_RENDER};
use generals_assets::HeightMap;

use super::Terrain;
use crate::source_texture;
use bevy::{prelude::Vec2, render::render_resource::TextureFormat};
use generals_assets::{content, map::PolygonTrigger, virtual_assets::VirtualAssets};
use num_traits::ToPrimitive;
use std::{collections::BTreeMap, error::Error};

const SOURCE_TO_CELL: f32 = 1.0 / HeightMap::CELL_SIZE;

// Radar::newMap samples every second raster point for average terrain height.
const AVERAGE_HEIGHT_SAMPLES: u16 = 64;
// Source terrain tile pixel dimension, unrelated to average-height sample count.
const TILE_TEXELS: u16 = 64;

pub struct RadarSamples {
    colors: Vec<[f32; 3]>,
    heights: Vec<f32>,
    low: f32,
    water_color: [f32; 3],
    step: Vec2,
    pub average: f32,
}

impl Terrain {
    pub(crate) fn radar_bridge_color(
        &self,
        geometry: &generals_sim::terrain::BridgeGeometry,
        color: [f32; 3],
        average: f32,
    ) -> [f32; 3] {
        let corners = geometry.corners;
        let height = (corners[0][2] + corners[1][2] + corners[2][2] + corners[3][2]) / 4.0;
        let low = f32::from(*self.heights.iter().min().expect("loaded terrain heights"))
            * HeightMap::HEIGHT_SCALE;
        let high = f32::from(*self.heights.iter().max().expect("loaded terrain heights"))
            * HeightMap::HEIGHT_SCALE;
        height_color(color, height, average, high, low)
    }

    pub fn radar_samples(
        &self,
        assets: &VirtualAssets,
        water: &[PolygonTrigger],
    ) -> Result<RadarSamples, Box<dyn Error>> {
        let tile_colors = self.radar_tile_colors(assets)?;
        let sample = Vec2::new(f32::from(self.width), f32::from(self.height))
            * HeightMap::CELL_SIZE
            / f32::from(RASTER_SIZE);
        let mut heights = Vec::with_capacity(usize::from(RASTER_SIZE).pow(2));
        for y in 0..RASTER_SIZE {
            for x in 0..RASTER_SIZE {
                let world = Vec2::new(f32::from(x) * sample.x, f32::from(y) * sample.y);
                let height = self.sample(world * SOURCE_TO_RENDER) * RENDER_TO_SOURCE;
                heights.push(height);
            }
        }
        let average = self.radar_average_height(water, sample)?;
        let low = f32::from(*self.heights.iter().min().ok_or("empty radar heights")?)
            * HeightMap::HEIGHT_SCALE;
        let high = f32::from(*self.heights.iter().max().ok_or("empty radar heights")?)
            * HeightMap::HEIGHT_SCALE;
        let water_color = load_water_color(assets)?;
        let mut samples = Vec::with_capacity(usize::from(RASTER_SIZE).pow(2));
        for y in 0..RASTER_SIZE {
            for x in 0..RASTER_SIZE {
                let index = usize::from(y) * usize::from(RASTER_SIZE) + usize::from(x);
                let raw_x = (f32::from(x) * sample.x * SOURCE_TO_CELL)
                    .to_u16()
                    .expect("sample within map")
                    + self.border;
                let raw_y = (f32::from(y) * sample.y * SOURCE_TO_CELL)
                    .to_u16()
                    .expect("sample within map")
                    + self.border;
                let tile = self.tiles.base_tiles[self.index(raw_x, raw_y)] >> 2;
                let color = tile_colors
                    .get(&tile)
                    .ok_or("radar source tile absent")?
                    .map(|value| f32::from(value) / 255.0);
                samples.push(height_color(color, heights[index], average, high, low));
            }
        }
        Ok(RadarSamples {
            colors: samples,
            heights,
            low,
            water_color,
            step: sample,
            average,
        })
    }

    fn radar_average_height(
        &self,
        water: &[PolygonTrigger],
        sample: Vec2,
    ) -> Result<f32, Box<dyn Error>> {
        // Radar::newMap accumulates every second world sample independently of
        // W3DRadar's direct radarToWorld2D texture sampling.
        let mut point = Vec2::ZERO;
        let increment = sample * 2.0;
        let (mut total, mut count) = (0.0, 0_u16);
        for _ in 0..AVERAGE_HEIGHT_SAMPLES {
            point.x = 0.0;
            for _ in 0..AVERAGE_HEIGHT_SAMPLES {
                let height = self.sample(point * SOURCE_TO_RENDER) * RENDER_TO_SOURCE;
                if water_sample(water, point)?.is_none_or(|water| height >= water) {
                    total += height;
                    count += 1;
                }
                point.x += increment.x;
            }
            point.y += increment.y;
        }
        Ok(total / f32::from(count.max(1)))
    }

    fn radar_tile_colors(
        &self,
        assets: &VirtualAssets,
    ) -> Result<BTreeMap<u16, [u8; 3]>, Box<dyn Error>> {
        let definitions = content::scan(assets.read("data/ini/terrain.ini")?)?;
        let mut colors = BTreeMap::new();
        for class in &self.tiles.texture_classes {
            let definition = definitions
                .declarations
                .iter()
                .find(|item| item.kind == "Terrain" && item.name == class.name)
                .ok_or("radar terrain class missing")?;
            let name = crate::skirmish_data::text(&definition.lines, 0, "Texture")?;
            let image = source_texture::load_terrain(
                assets,
                &format!("art/terrain/{name}"),
                u32::from(class.width) * u32::from(TILE_TEXELS),
            )?;
            let bytes =
                rgba_pixels(&image).map_err(|error| format!("radar terrain {name}: {error}"))?;
            let extent = usize::from(class.width) * usize::from(TILE_TEXELS);
            for tile in 0..class.tile_count {
                let left = usize::from(tile % class.width) * usize::from(TILE_TEXELS);
                let bottom = usize::from(tile / class.width) * usize::from(TILE_TEXELS);
                let mut pixels = Vec::with_capacity(usize::from(TILE_TEXELS).pow(2));
                for y in 0..usize::from(TILE_TEXELS) {
                    for x in 0..usize::from(TILE_TEXELS) {
                        let index = ((extent - 1 - bottom - y) * extent + left + x) * 4;
                        pixels.push([bytes[index], bytes[index + 1], bytes[index + 2]]);
                    }
                }
                colors.insert(class.first_tile + tile, mip(pixels));
            }
        }
        Ok(colors)
    }
}

impl RadarSamples {
    pub fn initial_pixels(&self, water: &[PolygonTrigger]) -> Result<Vec<u8>, &'static str> {
        self.pixels(|point| water_sample(water, point))
    }

    pub fn pixels(
        &self,
        mut water: impl FnMut(Vec2) -> Result<Option<f32>, &'static str>,
    ) -> Result<Vec<u8>, &'static str> {
        let mut waters = Vec::with_capacity(usize::from(RASTER_SIZE).pow(2));
        for y in 0..RASTER_SIZE {
            for x in 0..RASTER_SIZE {
                let point = Vec2::new(f32::from(x) * self.step.x, f32::from(y) * self.step.y);
                let index = usize::from(y) * usize::from(RASTER_SIZE) + usize::from(x);
                waters.push(water(point)?.filter(|&level| self.heights[index] < level));
            }
        }
        let mut pixels = vec![0; usize::from(RASTER_SIZE).pow(2) * 4];
        for y in 0..RASTER_SIZE {
            for x in 0..RASTER_SIZE {
                let index = usize::from(y) * usize::from(RASTER_SIZE) + usize::from(x);
                let mut color = [0.0; 3];
                let mut count = 0_u16;
                for row in y.saturating_sub(1)..=(y + 1).min(LAST_RASTER_PIXEL) {
                    for column in x.saturating_sub(1)..=(x + 1).min(LAST_RASTER_PIXEL) {
                        let sample =
                            usize::from(row) * usize::from(RASTER_SIZE) + usize::from(column);
                        if waters[index].is_none() || waters[sample].is_some() {
                            let sample_color = waters[index].map_or_else(
                                || self.colors[sample],
                                |level| {
                                    height_color(
                                        self.water_color,
                                        self.heights[sample],
                                        level,
                                        level,
                                        self.low,
                                    )
                                },
                            );
                            for (target, value) in color.iter_mut().zip(sample_color) {
                                *target += value;
                            }
                            count += 1;
                        }
                    }
                }
                let index = (usize::from(LAST_RASTER_PIXEL - y) * usize::from(RASTER_SIZE)
                    + usize::from(x))
                    * 4;
                for (channel, value) in color.into_iter().enumerate() {
                    pixels[index + channel] = byte(value / f32::from(count.max(1)) * 255.0);
                }
                pixels[index + 3] = 255;
            }
        }
        Ok(pixels)
    }
}

fn water_sample(water: &[PolygonTrigger], point: Vec2) -> Result<Option<f32>, &'static str> {
    let coordinate = |value: f32| {
        (value + 0.5)
            .floor()
            .to_i32()
            .ok_or("radar water query exceeds native coordinate domain")
    };
    super::movement::water_height(water, [coordinate(point.x)?, coordinate(point.y)?])
}

fn rgba_pixels(image: &bevy::prelude::Image) -> Result<&[u8], &'static str> {
    if !matches!(
        image.texture_descriptor.format,
        TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb
    ) {
        return Err("original terrain decoder did not produce RGBA8 pixels");
    }
    // load_terrain already decoded the TGA; preserve encoded channel values.
    // Image::convert does not accept Rgba8Unorm as an output format.
    image.data.as_deref().ok_or("terrain lacks CPU pixels")
}

fn mip(mut pixels: Vec<[u8; 3]>) -> [u8; 3] {
    let mut width = usize::from(TILE_TEXELS);
    while width > 1 {
        let mut next = Vec::with_capacity(pixels.len() / 4);
        for y in (0..width).step_by(2) {
            for x in (0..width).step_by(2) {
                let index = y * width + x;
                next.push(std::array::from_fn(|channel| {
                    let sum = [index, index + 1, index + width, index + width + 1]
                        .map(|index| u16::from(pixels[index][channel]))
                        .into_iter()
                        .sum::<u16>();
                    u8::try_from((sum + 2) / 4).expect("four byte mip")
                }));
            }
        }
        pixels = next;
        width /= 2;
    }
    pixels[0]
}

fn load_water_color(assets: &VirtualAssets) -> Result<[f32; 3], Box<dyn Error>> {
    let file = content::scan(assets.read("data/ini/water.ini")?)?;
    let line = file
        .declarations
        .iter()
        .flat_map(|item| &item.lines)
        .rev()
        .find(|line| {
            line.tokens
                .first()
                .is_some_and(|key| key == "RadarWaterColor")
        })
        .ok_or("missing source RadarWaterColor")?;
    let mut color = [0.0; 3];
    for (target, prefix) in color.iter_mut().zip(["R:", "G:", "B:"]) {
        *target = f32::from(
            line.tokens
                .iter()
                .find_map(|value| value.strip_prefix(prefix))
                .ok_or("invalid radar water color")?
                .parse::<u8>()?,
        ) / 255.0;
    }
    Ok(color)
}

fn height_color(
    color: [f32; 3],
    height: f32,
    mut high: f32,
    middle: f32,
    mut low: f32,
) -> [f32; 3] {
    if high.to_bits() == middle.to_bits() {
        high = middle + 0.1;
    }
    if middle.to_bits() == low.to_bits() {
        low = middle - 0.1;
    }
    if high.to_bits() == low.to_bits() {
        high = low + 0.2;
    }
    let (ratio, target) = if height >= middle {
        (
            (height - middle) / (high - middle),
            color.map(|value| {
                let increment = (1.0 - value) * 0.95;
                value + increment
            }),
        )
    } else {
        (
            (middle - height) / (middle - low),
            color.map(|value| {
                let increment = -value * 0.60;
                value + increment
            }),
        )
    };
    std::array::from_fn(|index| {
        let increment = (target[index] - color[index]) * ratio;
        (color[index] + increment).clamp(0.0, 1.0)
    })
}

fn byte(value: f32) -> u8 {
    let (mut low, mut high) = (0_u8, 255_u8);
    while low < high {
        let middle = low + (high - low) / 2 + 1;
        if f32::from(middle) <= value {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    low
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractional_radar_shore_sample_uses_native_nearest_integer_water_query() {
        let water = [PolygonTrigger {
            name: "Shore".into(),
            layer: String::new(),
            id: 1,
            water: true,
            river: false,
            river_start: 0,
            points: vec![[22, 20, 10], [80, 20, 10], [80, 80, 10], [22, 80, 10]],
        }];
        // Native intersectionX >= point.x excludes this polygon's left edge:
        // truncating22.875 would query22 (outside), rounding queries23 (inside).
        assert_eq!(
            water_sample(&water, Vec2::new(22.875, 50.0)).unwrap(),
            Some(10.0)
        );
        assert_eq!(water_sample(&water, Vec2::new(22.49, 50.0)).unwrap(), None);
    }

    #[test]
    fn bridge_radar_uses_four_corner_height_and_original_height_color_operation_order() {
        let mut terrain = super::super::tests::terrain().unwrap();
        terrain.heights[0] = 160;
        let geometry = generals_sim::terrain::BridgeGeometry {
            from: [0.0, 0.0, 10.0],
            to: [100.0, 0.0, 70.0],
            corners: [
                [0.0, 10.0, 0.0],
                [0.0, -10.0, 20.0],
                [100.0, 10.0, 60.0],
                [100.0, -10.0, 80.0],
            ],
        };
        // Original call order is average=hiZ, map-high=midZ, map-low=loZ.
        // Four-corner mean40, bounds0..100, average25 produce this native float.
        let color = terrain.radar_bridge_color(&geometry, [192.0 / 255.0; 3], 25.0);
        assert_eq!(color.map(f32::to_bits), [0x3ef6_b948; 3]);
    }

    #[test]
    fn radar_reads_original_decoded_tga_bytes_without_unsupported_format_conversion() {
        use bevy::{
            asset::RenderAssetUsages,
            image::{CompressedImageFormats, ImageSampler, ImageType},
            prelude::Image,
        };
        let mut tga = vec![0; 18];
        tga[2] = 2;
        tga[12] = 2;
        tga[14] = 2;
        tga[16] = 24;
        for _ in 0..4 {
            tga.extend_from_slice(&[30, 20, 10]);
        }
        let image = Image::from_buffer(
            &tga,
            ImageType::Extension("tga"),
            CompressedImageFormats::NONE,
            false,
            ImageSampler::nearest(),
            RenderAssetUsages::default(),
        )
        .unwrap();
        assert!(matches!(
            image.texture_descriptor.format,
            TextureFormat::Rgba8Unorm
        ));
        assert_eq!(rgba_pixels(&image).unwrap(), [10, 20, 30, 255].repeat(4));
    }

    #[test]
    fn native_tile_mips_round_each_level_not_only_the_final_average() {
        let mut pixels = vec![[0; 3]; 64 * 64];
        for y in (0..64).step_by(2) {
            for x in (0..64).step_by(2) {
                pixels[y * 64 + x] = [2; 3];
            }
        }
        assert_eq!(mip(pixels), [1; 3]);
    }
}
