//! SH 2bfaea60 `AdaptiveDeltaMotionChannelClass` (motchan.cpp:848–1260).
//! Cache and cross-component packet control flow intentionally match native.
use super::{Error, MAX_PIVOTS, animation::slerp, read_float, read_u32};
use num_traits::ToPrimitive;
use std::sync::Mutex;

pub(super) struct Adaptive {
    frames: u32,
    width: usize,
    scale: f32,
    data: Vec<u8>,
    cache: Mutex<Cache>,
}
struct Cache {
    frame: u32,
    values: [[f32; 4]; 2],
}

impl Adaptive {
    pub(super) fn parse(bytes: &[u8]) -> Result<(usize, u8, Self), Error> {
        let frames = read_u32(bytes, 0)?;
        let pivot = usize::from(u16::from_le_bytes(
            bytes
                .get(4..6)
                .ok_or(Error::Truncated)?
                .try_into()
                .expect("two bytes"),
        ));
        let width = usize::from(*bytes.get(6).ok_or(Error::Truncated)?);
        let kind = *bytes.get(7).ok_or(Error::Truncated)?;
        if frames == 0 || frames > u32::from(u16::MAX) || pivot >= MAX_PIVOTS {
            return Err(Error::LimitExceeded("adaptive animation frames/pivot"));
        }
        if !matches!((kind, width), (0..=2, 1) | (6, 4)) {
            return Err(Error::Unsupported(
                "adaptive animation channel kind/dimension",
            ));
        }
        let scale = read_float(bytes, 8)?;
        let packets = usize::try_from((frames - 1).div_ceil(16)).expect("bounded frames");
        let length = width * 4 + packets * 9 * width;
        let data = bytes.get(12..12 + length).ok_or(Error::Truncated)?.to_vec();
        for component in 0..width {
            read_float(&data, component * 4)?;
        }
        Ok((
            pivot,
            kind,
            Self {
                frames,
                width,
                scale,
                data,
                cache: Mutex::new(Cache {
                    frame: 0x7fff_ffff,
                    values: [[0.0; 4]; 2],
                }),
            },
        ))
    }

    fn decompress(&self, start: Option<(u32, [f32; 4])>, target: u32) -> [f32; 4] {
        let mut output = [0.0; 4];
        // Native declares this outside the component loop. Once component zero
        // reaches target, later components stop after their first packet.
        let mut done = false;
        for (component, result) in output.iter_mut().enumerate().take(self.width) {
            let (mut frame, mut value) = start.map_or_else(
                || {
                    (
                        1,
                        read_float(&self.data, component * 4).expect("validated seed"),
                    )
                },
                |(frame, values)| (frame + 1, values[component]),
            );
            let mut nibble = (frame - 1) % 16;
            let mut packet = self.width * 4
                + component * 9
                + usize::try_from((frame - 1) / 16).expect("bounded frame") * 9 * self.width;
            while frame <= target {
                let filter = filter(self.data[packet]) * self.scale;
                while nibble < 16 {
                    let byte = self.data[packet + 1 + usize::try_from(nibble / 2).expect("nibble")];
                    let bits = (byte >> ((nibble % 2) * 4)) & 15;
                    let factor = if bits & 8 == 0 {
                        i16::from(bits)
                    } else {
                        i16::from(bits) - 16
                    };
                    let delta = f32::from(factor) * filter;
                    value += delta;
                    if frame == target {
                        done = true;
                        break;
                    }
                    frame += 1;
                    nibble += 1;
                }
                nibble = 0;
                if done {
                    break;
                }
                packet += 9 * self.width;
            }
            *result = value;
        }
        output
    }

    fn getframe(&self, cache: &mut Cache, requested: u32, component: usize) -> f32 {
        let frame = requested.min(self.frames - 1);
        if cache.frame == frame {
            return cache.values[0][component];
        }
        if cache.frame + 1 == frame {
            return cache.values[1][component];
        }
        if frame < cache.frame {
            cache.values[0] = self.decompress(None, frame);
            if frame != self.frames - 1 {
                cache.values[1] = self.decompress(Some((frame, cache.values[0])), frame + 1);
            }
            cache.frame = frame;
            return cache.values[0][component];
        }
        if frame == cache.frame + 2 {
            cache.values[0] = cache.values[1];
            cache.frame += 1;
            cache.values[1] = self.decompress(Some((cache.frame, cache.values[0])), frame);
            return cache.values[1][component];
        }
        // Native copies the cached NEXT frame, but passes CacheFrame as its
        // index. Preserve that observable extra delta on a forward seek.
        cache.values[0] = self.decompress(Some((cache.frame, cache.values[1])), frame);
        cache.frame = frame;
        if frame != self.frames - 1 {
            cache.values[1] = self.decompress(Some((frame, cache.values[0])), frame + 1);
        }
        cache.values[0][component]
    }

    pub(super) fn sample(&self, frame: f32) -> [f32; 4] {
        let first = frame.max(0.0).to_u32().unwrap_or(u32::MAX - 1);
        let ratio = frame - first.to_f32().expect("u32 frame");
        let mut cache = self.cache.lock().expect("adaptive animation cache");
        let a = std::array::from_fn(|component| {
            if component < self.width {
                self.getframe(&mut cache, first, component)
            } else {
                0.0
            }
        });
        let b = std::array::from_fn(|component| {
            if component < self.width {
                self.getframe(&mut cache, first.saturating_add(1), component)
            } else {
                0.0
            }
        });
        if self.width == 4 {
            slerp(a, b, ratio)
        } else {
            {
                let delta = (b[0] - a[0]) * ratio;
                [a[0] + delta, 0.0, 0.0, 0.0]
            }
        }
    }
}

fn filter(index: u8) -> f32 {
    const FIRST: [f32; 16] = [
        1e-8,
        1e-7,
        1e-6,
        1e-5,
        1e-4,
        1e-3,
        1e-2,
        1e-1,
        1.0,
        10.0,
        100.0,
        1_000.0,
        10_000.0,
        100_000.0,
        1_000_000.0,
        10_000_000.0,
    ];
    if index < 16 {
        FIRST[usize::from(index)]
    } else {
        let ratio = f32::from(index - 16) / 240.0;
        // DEG_TO_RAD promotes the product to double with the binary32 WWMATH_PI.
        // WWMath::Sin accepts and returns a float before the subtraction.
        let radians = 90.0 * f64::from(ratio) * f64::from(std::f32::consts::PI) / 180.0;
        let angle = radians.to_f32().expect("adaptive filter angle");
        1.0 - f64::from(angle)
            .sin()
            .to_f32()
            .expect("adaptive filter sine")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adaptive_filter_converts_degrees_before_rounding_to_native_sine_input() {
        // The second quaternion packet uses entry 121. WWMath's DEG_TO_RAD
        // yields angle bits 0x3f2f_ede0. A pre-rounded PI/180 changes this tap.
        assert_eq!(filter(121).to_bits(), 0x3ebb_30cc);
    }

    #[test]
    fn original_adaptive_packet_reader_and_cached_samples_match_native_histories() {
        let text = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/reference/fixtures/w3d-adaptive-delta.tsv"
        ));
        let mut channels = std::collections::BTreeMap::new();
        let mut active = None;
        let mut decoder = None;
        let mut checked = 0;
        for line in text.lines() {
            if let Some(header) = line.strip_prefix("# channel ") {
                let mut fields = header.split_whitespace();
                let width: usize = fields.next().unwrap().parse().unwrap();
                let hex = fields.next().unwrap();
                let bytes = (0..hex.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                    .collect::<Vec<_>>();
                channels.insert(width, bytes);
            } else if !line.starts_with('#') && !line.trim().is_empty() {
                let fields = line
                    .split_whitespace()
                    .map(|field| field.parse::<u32>().unwrap())
                    .collect::<Vec<_>>();
                let (run, width) = (fields[0], usize::try_from(fields[1]).unwrap());
                if active != Some(run) {
                    decoder = Some(Adaptive::parse(&channels[&width]).unwrap().2);
                    active = Some(run);
                }
                let result = decoder.as_ref().unwrap().sample(f32::from_bits(fields[2]));
                assert_eq!(
                    result[..width]
                        .iter()
                        .map(|value| value.to_bits())
                        .collect::<Vec<_>>(),
                    fields[3..],
                    "adaptive run{run} frame{:?}",
                    f32::from_bits(fields[2])
                );
                checked += 1;
            }
        }
        assert_eq!(checked, 24);
    }
}
