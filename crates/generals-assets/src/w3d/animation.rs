//! Raw, timecoded, adaptive and morph W3D animation: EA `HRawAnimClass`, `MotionChannelClass`, `BitChannelClass`
//! and `Fast_Slerp`, GPL-3.0-or-later, `SuperHackers` revision 2bfaea60.
use super::{
    Chunks, Error, MAX_PIVOTS, chunk_ids, hierarchy_header, parse_hierarchy, read_float, read_name,
    read_u16, read_u32, set_once, top_level_chunk,
};
use num_traits::ToPrimitive;
use std::{collections::BTreeMap, sync::Arc};

// HRawAnimClass frame conversion; preserve the native Win32 rounding bias.
const NATIVE_FRAME_ROUNDING_BIAS: f32 = 0.499_999;
const QUATERNION_CHANNEL: u16 = 6;
const ANIMATION_HEADER_BYTES: usize = 44;
const MIN_ANIMATION_VERSION: u32 = 0x0003_0000;
// WWMath lookup table resolutions and Cached_Slerp branch threshold.
const SIN_TABLE_STEPS: f32 = 1024.0;
const SIN_TABLE_LAST_INDEX: u16 = 1023;
const SIN_TABLE_LENGTH: u16 = 1024;
const ACOS_TABLE_LAST_INDEX: u16 = 511;
const ACOS_DIRECT_THRESHOLD: f32 = 0.975;
const ACOS_TABLE_SCALE: f32 = 512.0;
const CACHED_SLERP_LINEAR_THRESHOLD: f64 = 0.001;
// quat.cpp::Fast_Slerp compares against the binary32 WWMATH_EPSILON product.
const FAST_SLERP_LINEAR_THRESHOLD: f32 = 0.000_1 * 0.000_1;

#[derive(Clone)]
pub struct Clip {
    pub name: String,
    pub hierarchy: String,
    pub frame_count: u16,
    pub frame_rate: f32,
    channels: BTreeMap<(usize, u16), Channel>,
    visibility: BTreeMap<usize, Visibility>,
    compressed: Option<Arc<super::compressed::Compressed>>,
    morph: Option<Arc<super::morph::Morph>>,
    pivot_count: Option<usize>,
}

#[derive(Clone)]
struct Channel {
    first: u16,
    last: u16,
    width: usize,
    values: Vec<f32>,
}

#[derive(Clone)]
struct Visibility {
    first: u16,
    last: u16,
    default: bool,
    bits: Vec<u8>,
}

impl Clip {
    /// Reads one hierarchy animation, including chunks embedded in a model.
    /// Morph pose dependencies are resolved by `load_asset` or `bind_morph_poses`.
    /// # Errors
    /// Rejects old raw formats, invalid frame ranges, nonfinite channels,
    /// invalid quaternion dimensions and truncated channel payloads.
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        Self::load(bytes)?.ok_or(Error::Unsupported("animation chunk missing"))
    }

    /// Returns no handle for framed data without hierarchy animation chunks,
    /// as `WW3DAssetManager::Get_HAnim` does after loading a static model.
    /// # Errors
    /// Retains malformed and unsupported animation errors; morphs are not absence.
    pub fn load(bytes: &[u8]) -> Result<Option<Self>, Error> {
        if bytes.is_empty() {
            return Err(Error::InvalidChunk("empty animation input"));
        }
        if let Some(bytes) = top_level_chunk(bytes, chunk_ids::MORPH_ANIMATION)? {
            let morph = super::morph::Morph::parse(bytes)?;
            return Ok(Some(Self {
                name: morph.name.clone(),
                hierarchy: morph.hierarchy.clone(),
                frame_count: morph.frames,
                frame_rate: morph.rate,
                channels: BTreeMap::new(),
                visibility: BTreeMap::new(),
                compressed: None,
                morph: Some(Arc::new(morph)),
                pivot_count: None,
            }));
        }
        let Some(bytes) = top_level_chunk(bytes, chunk_ids::ANIMATION)? else {
            let Some(body) = top_level_chunk(bytes, chunk_ids::COMPRESSED_ANIMATION)? else {
                return Ok(None);
            };
            let compressed = super::compressed::Compressed::parse(body)?;
            return Ok(Some(Self {
                name: compressed.name.clone(),
                hierarchy: compressed.hierarchy.clone(),
                frame_count: compressed.frame_count,
                frame_rate: f32::from(compressed.frame_rate),
                channels: BTreeMap::new(),
                visibility: BTreeMap::new(),
                compressed: Some(Arc::new(compressed)),
                morph: None,
                pivot_count: None,
            }));
        };
        let mut header = None;
        for chunk in Chunks::new(bytes) {
            let chunk = chunk?;
            if chunk.id == chunk_ids::ANIMATION_HEADER {
                set_once(&mut header, chunk.body)?;
            }
        }
        let header = header.ok_or(Error::InvalidChunk("animation header missing"))?;
        if header.len() != ANIMATION_HEADER_BYTES || read_u32(header, 0)? < MIN_ANIMATION_VERSION {
            return Err(Error::Unsupported("animation header version/size"));
        }
        let frame_count = u16::try_from(read_u32(header, 36)?)
            .map_err(|_| Error::LimitExceeded("animation frames"))?;
        let frame_rate = u16::try_from(read_u32(header, 40)?)
            .map_err(|_| Error::LimitExceeded("animation frame rate"))?;
        if frame_count == 0 || frame_rate == 0 {
            return Err(Error::InvalidChunk("empty animation duration"));
        }
        let hierarchy = read_name(&header[20..36])?;
        let name = format!("{hierarchy}.{}", read_name(&header[4..20])?);
        let mut clip = Self {
            name,
            hierarchy,
            frame_count,
            frame_rate: f32::from(frame_rate),
            channels: BTreeMap::new(),
            visibility: BTreeMap::new(),
            compressed: None,
            morph: None,
            pivot_count: None,
        };
        for chunk in Chunks::new(bytes) {
            let chunk = chunk?;
            match chunk.id {
                chunk_ids::ANIMATION_CHANNEL => {
                    let (pivot, kind, channel) = channel(chunk.body, frame_count)?;
                    clip.channels.insert((pivot, kind), channel);
                }
                chunk_ids::BIT_CHANNEL => {
                    let (pivot, visibility) = visibility(chunk.body, frame_count)?;
                    clip.visibility.insert(pivot, visibility);
                }
                _ => {}
            }
        }
        Ok(Some(clip))
    }

    /// Resolves the animation's declared hierarchy, as the original asset manager
    /// does when loading an animation. It may differ from a drawable's hierarchy.
    /// # Errors
    /// Rejects missing/misnamed hierarchies and malformed pivot data.
    pub fn bind_hierarchy(&mut self, bytes: &[u8]) -> Result<(), Error> {
        let body = top_level_chunk(bytes, chunk_ids::HIERARCHY)?
            .ok_or(Error::InvalidChunk("animation hierarchy missing"))?;
        let header = hierarchy_header(body)?;
        if !read_name(&header[4..20])?.eq_ignore_ascii_case(&self.hierarchy) {
            return Err(Error::InvalidChunk(
                "animation hierarchy asset name mismatch",
            ));
        }
        self.pivot_count = Some(parse_hierarchy(body)?.len());
        Ok(())
    }

    /// Names resolved by `Get_HAnim` for morph pose channels, in serialized order.
    pub fn morph_pose_names(&self) -> Vec<String> {
        self.morph.as_ref().map_or_else(Vec::new, |morph| {
            morph
                .channels
                .iter()
                .map(|channel| channel.name.clone())
                .collect()
        })
    }

    /// Bind original pose clips after resolving this morph's declared hierarchy.
    /// # Errors
    /// Rejects unresolved hierarchies, wrong pose names and invalid pivot routing.
    pub fn bind_morph_poses(&mut self, poses: Vec<Self>) -> Result<(), Error> {
        let Some(morph) = &mut self.morph else {
            return Ok(());
        };
        let count = self
            .pivot_count
            .ok_or(Error::InvalidChunk("morph hierarchy unresolved"))?;
        Arc::make_mut(morph).bind(poses, count)
    }

    pub(super) fn pivot_limit(&self, model_name: &str, model_count: usize) -> Result<usize, Error> {
        if self.morph.as_ref().is_some_and(|morph| !morph.resolved()) {
            return Err(Error::InvalidChunk("morph pose dependencies unresolved"));
        }
        self.pivot_count.map_or_else(
            || {
                if self.hierarchy.eq_ignore_ascii_case(model_name) {
                    // Matching model metadata already resolves this same hierarchy.
                    Ok(model_count)
                } else {
                    Err(Error::InvalidChunk(
                        "animation hierarchy metadata unresolved",
                    ))
                }
            },
            Ok,
        )
    }

    pub(super) fn sample(&self, pivot: usize, frame: f32) -> ([f32; 3], [f32; 4], bool) {
        if let Some(morph) = &self.morph {
            return morph.sample(pivot, frame);
        }
        if let Some(compressed) = &self.compressed {
            return compressed.sample(pivot, frame);
        }
        // Original Win32 Float_To_Long uses x87 nearest-even conversion.
        let first = floor_index(
            (frame - NATIVE_FRAME_ROUNDING_BIAS)
                .round_ties_even()
                .max(0.0),
            self.frame_count - 1,
        );
        let next = if first + 1 == self.frame_count {
            0
        } else {
            first + 1
        };
        let ratio = frame - f32::from(first);
        let translation = std::array::from_fn(|axis| {
            let kind = u16::try_from(axis).expect("three translation axes");
            let a = self.value(pivot, kind, first)[0];
            let b = self.value(pivot, kind, next)[0];
            let scaled = (b - a) * ratio;
            a + scaled
        });
        let a = self.value(pivot, QUATERNION_CHANNEL, first);
        let b = self.value(pivot, QUATERNION_CHANNEL, next);
        let rotation = if ratio.to_bits().trailing_zeros() >= 31 {
            a
        } else {
            slerp(a, b, ratio)
        };
        let visible = self.visibility.get(&pivot).is_none_or(|channel| {
            let frame = floor_index(frame, self.frame_count - 1);
            if frame < channel.first || frame > channel.last {
                channel.default
            } else {
                let bit = usize::from(frame - channel.first);
                channel.bits[bit / 8] & (1 << (bit % 8)) != 0
            }
        });
        (translation, rotation, visible)
    }

    fn value(&self, pivot: usize, kind: u16, frame: u16) -> [f32; 4] {
        let identity = if kind == QUATERNION_CHANNEL {
            [0.0, 0.0, 0.0, 1.0]
        } else {
            [0.0; 4]
        };
        let Some(channel) = self.channels.get(&(pivot, kind)) else {
            return identity;
        };
        if frame < channel.first || frame > channel.last {
            return identity;
        }
        let start = usize::from(frame - channel.first) * channel.width;
        let mut value = identity;
        value[..channel.width].copy_from_slice(&channel.values[start..start + channel.width]);
        value
    }
}

fn range(bytes: &[u8], frames: u16) -> Result<(u16, u16), Error> {
    let first = read_u16(bytes, 0)?;
    let last = read_u16(bytes, 2)?;
    if first > last || last >= frames {
        return Err(Error::InvalidChunk("animation channel frame range"));
    }
    Ok((first, last))
}

fn channel(bytes: &[u8], frames: u16) -> Result<(usize, u16, Channel), Error> {
    let (first, last) = range(bytes, frames)?;
    let width = usize::from(read_u16(bytes, 4)?);
    let kind = read_u16(bytes, 6)?;
    let pivot = usize::from(read_u16(bytes, 8)?);
    if pivot >= MAX_PIVOTS {
        return Err(Error::LimitExceeded("animation pivot"));
    }
    if !matches!((kind, width), (0..=2, 1) | (QUATERNION_CHANNEL, 4)) {
        return Err(Error::Unsupported("animation channel kind/dimension"));
    }
    let count = usize::from(last - first + 1) * width;
    if bytes.len() < 12 + count * 4 {
        return Err(Error::Truncated);
    }
    // The original exporter sometimes appends excess floats; the reader skips them.
    let values = (0..count)
        .map(|index| read_float(bytes, 12 + index * 4))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((
        pivot,
        kind,
        Channel {
            first,
            last,
            width,
            values,
        },
    ))
}

fn visibility(bytes: &[u8], frames: u16) -> Result<(usize, Visibility), Error> {
    let (first, last) = range(bytes, frames)?;
    if read_u16(bytes, 4)? != 0 {
        return Err(Error::Unsupported("animation visibility kind"));
    }
    let pivot = usize::from(read_u16(bytes, 6)?);
    if pivot >= MAX_PIVOTS {
        return Err(Error::LimitExceeded("animation pivot"));
    }
    let default = *bytes.get(8).ok_or(Error::Truncated)?;
    if default > 1 {
        return Err(Error::InvalidChunk("animation visibility default"));
    }
    let count = (usize::from(last - first) + 1).div_ceil(8);
    let bits = bytes.get(9..9 + count).ok_or(Error::Truncated)?.to_vec();
    Ok((
        pivot,
        Visibility {
            first,
            last,
            default: default != 0,
            bits,
        },
    ))
}

fn floor_index(value: f32, maximum: u16) -> u16 {
    let mut low = 0;
    let mut high = maximum;
    while low < high {
        let middle = low + (high - low).div_ceil(2);
        if f32::from(middle) <= value {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    low
}

// WWMath::Init stores binary32 table entries. Evaluate the transcendental
// functions in double precision, then round at the table or Acos return
// boundary. Platform sinf/acosf can differ by a bit, changing Fast_Slerp's
// rounded sine times its reciprocal even on an exact frame.
fn fast_sin(value: f32) -> f32 {
    let value =
        (value * (SIN_TABLE_STEPS / (2.0 * std::f32::consts::PI))).rem_euclid(SIN_TABLE_STEPS);
    let index = floor_index(value, SIN_TABLE_LAST_INDEX);
    let fraction = value - f32::from(index);
    let table = |index: u16| {
        let angle = f32::from(index) * 2.0 * std::f32::consts::PI / SIN_TABLE_STEPS;
        f64::from(angle).sin().to_f32().expect("WWMath sine")
    };
    let left = (1.0 - fraction) * table(index);
    let right = fraction * table((index + 1) % SIN_TABLE_LENGTH);
    left + right
}

fn fast_acos(value: f32) -> f32 {
    let acos = |cosine: f32| f64::from(cosine).acos().to_f32().expect("WWMath acos");
    if value.abs() > ACOS_DIRECT_THRESHOLD {
        return acos(value);
    }
    let scaled = value * ACOS_TABLE_SCALE;
    let index = floor_index(scaled, ACOS_TABLE_LAST_INDEX);
    let fraction = scaled - f32::from(index);
    let left = (1.0 - fraction) * acos(f32::from(index) / ACOS_TABLE_SCALE);
    let right = fraction * acos(f32::from(index + 1) / ACOS_TABLE_SCALE);
    left + right
}

/// `quat.cpp::Cached_Slerp`, including its retained theta denominator.
/// `ParticleEmitter` uses this cached path; animation channels use ordinary slerp.
///
/// # Panics
/// Panics if a trigonometric result cannot be converted to native binary32.
#[must_use]
pub fn cached_slerp(a: [f32; 4], b: [f32; 4], mut fraction: f32) -> [f32; 4] {
    let products = std::array::from_fn::<_, 4, _>(|index| a[index] * b[index]);
    let first = products[0] + products[1];
    let second = first + products[2];
    let dot = second + products[3];
    let cosine = dot.abs();
    let weight = if f64::from(1.0_f32 - cosine) < CACHED_SLERP_LINEAR_THRESHOLD {
        1.0 - fraction
    } else {
        let theta = f64::from(cosine).acos().to_f32().expect("native acos");
        let inverse = 1.0 / theta;
        let angle = fraction * theta;
        let weight = f64::from(theta - angle)
            .sin()
            .to_f32()
            .expect("native sine")
            * inverse;
        fraction = f64::from(angle).sin().to_f32().expect("native sine") * inverse;
        weight
    };
    if dot < 0.0 {
        fraction = -fraction;
    }
    std::array::from_fn(|index| {
        let left = weight * a[index];
        let right = fraction * b[index];
        left + right
    })
}

pub(super) fn slerp(a: [f32; 4], b: [f32; 4], mut fraction: f32) -> [f32; 4] {
    let dot = a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>();
    let cosine = dot.abs();
    let weight = if 1.0 - cosine < FAST_SLERP_LINEAR_THRESHOLD {
        1.0 - fraction
    } else {
        let angle = fast_acos(cosine);
        let inverse = 1.0 / fast_sin(angle);
        let scaled_angle = fraction * angle;
        let weight = fast_sin(angle - scaled_angle) * inverse;
        fraction = fast_sin(scaled_angle) * inverse;
        weight
    };
    if dot < 0.0 {
        fraction = -fraction;
    }
    std::array::from_fn(|index| {
        let left = weight * a[index];
        let right = fraction * b[index];
        left + right
    })
}

#[cfg(test)]
mod tests {
    use super::{Clip, Error};

    #[test]
    fn cached_emitter_slerp_uses_native_double_epsilon_and_retains_linear_weighting() {
        let scalar = 0.9995_f32;
        let square = scalar * scalar;
        let rotation = [0.0, 0.0, (1.0 - square).sqrt(), scalar];
        let sampled = super::cached_slerp([0.0, 0.0, 0.0, 1.0], rotation, 0.25);
        let z = 0.25 * rotation[2];
        let w_product = 0.25 * rotation[3];
        let w = 0.75 + w_product;
        assert_eq!(
            sampled.map(f32::to_bits),
            [0.0_f32, 0.0, z, w].map(f32::to_bits)
        );
    }

    fn chunk(id: u32, body: &[u8]) -> Vec<u8> {
        let mut bytes = id.to_le_bytes().to_vec();
        let size = u32::try_from(body.len()).unwrap() | if id == 0x200 { 0x8000_0000 } else { 0 };
        bytes.extend(size.to_le_bytes());
        bytes.extend(body);
        bytes
    }

    fn animation(channel: &[u8], visibility: &[u8]) -> Vec<u8> {
        let mut header = [0; 44];
        header[..4].copy_from_slice(&0x0004_0001_u32.to_le_bytes());
        header[4..8].copy_from_slice(b"MOVE");
        header[20..23].copy_from_slice(b"RIG");
        header[36..40].copy_from_slice(&3_u32.to_le_bytes());
        header[40..].copy_from_slice(&30_u32.to_le_bytes());
        let mut body = chunk(0x201, &header);
        body.extend(chunk(0x202, channel));
        if !visibility.is_empty() {
            body.extend(chunk(0x203, visibility));
        }
        chunk(0x200, &body)
    }

    fn x_channel() -> Vec<u8> {
        let mut bytes = Vec::new();
        for value in [0_u16, 2, 1, 0, 1, 0] {
            bytes.extend(value.to_le_bytes());
        }
        for value in [0_f32, 10.0, 20.0] {
            bytes.extend(value.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn fractional_translation_wraps_to_first_frame_and_uses_visibility_default() {
        let visibility = [1, 0, 1, 0, 0, 0, 1, 0, 1, 0];
        let clip = Clip::parse(&animation(&x_channel(), &visibility)).unwrap();
        let (translation, _, visible) = clip.sample(1, 1.5);
        assert!((translation[0] - 15.0).abs() < 0.000_01);
        assert!(!visible);
        let (translation, _, visible) = clip.sample(1, 2.5);
        assert!((translation[0] - 10.0).abs() < 0.000_01);
        assert!(visible);
    }

    #[test]
    fn truncated_channel_and_out_of_duration_range_are_rejected() {
        let mut channel = x_channel();
        channel.pop();
        assert!(matches!(
            Clip::parse(&animation(&channel, &[])),
            Err(Error::Truncated)
        ));
        let mut channel = x_channel();
        channel[2..4].copy_from_slice(&3_u16.to_le_bytes());
        assert!(matches!(
            Clip::parse(&animation(&channel, &[])),
            Err(Error::InvalidChunk("animation channel frame range"))
        ));
    }

    #[test]
    fn raw_quaternion_channels_admit_native_zero_and_small_stored_values() {
        // MotionChannelClass::Load_W3D copies finite quaternion components
        // without a length test or normalization.
        for rotation in [[0.0_f32; 4], [0.0, 0.0, 0.0, 0.000_1]] {
            let mut channel = Vec::new();
            for value in [0_u16, 2, 4, 6, 1, 0] {
                channel.extend(value.to_le_bytes());
            }
            for _ in 0..3 {
                for component in rotation {
                    channel.extend(component.to_le_bytes());
                }
            }
            let clip = Clip::parse(&animation(&channel, &[])).unwrap();
            assert_eq!(
                clip.sample(1, 0.0).1.map(f32::to_bits),
                rotation.map(f32::to_bits)
            );
            assert!(clip.sample(1, 0.5).1.into_iter().all(f32::is_finite));
        }
    }

    #[test]
    fn quaternion_shortest_arc_handles_opposite_encodings() {
        let q = [0.0, 0.0, 0.707_106_77, 0.707_106_77];
        let interpolated = super::slerp(q, q.map(|value| -value), 0.5);
        for (actual, expected) in interpolated.into_iter().zip(q) {
            assert!((actual - expected).abs() < 0.000_001);
        }
    }
    #[test]
    fn optional_animation_load_distinguishes_static_data_from_invalid_animation() {
        let static_data = chunk(0x100, &[0; 4]);
        assert!(Clip::load(&static_data).unwrap().is_none());
        assert!(Clip::parse(&static_data).is_err());
        let raw = animation(&x_channel(), &[]);
        assert!(Clip::load(&raw).unwrap().is_some());
        assert!(Clip::load(&raw[..raw.len() - 1]).is_err());
        assert!(Clip::load(&chunk(0x200, &[])).is_err());
        assert!(Clip::load(&[]).is_err());
        let morph = [0xc0, 2, 0, 0, 0, 0, 0, 0x80];
        assert!(matches!(
            Clip::load(&morph),
            Err(Error::InvalidChunk("morph header missing"))
        ));
        let unsupported = [0x80, 2, 0, 0, 0, 0, 0, 0x80];
        assert!(Clip::load(&unsupported).is_err());
    }
}
