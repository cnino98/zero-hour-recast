//! Platform stereo balance over source-positioned PCM; no second distance fade.
//! The balance law follows miniaudio 0.11.26 `ma_stereo_balance_pcm_frames_f32`:
//! unity at center, attenuate only the opposite channel toward either side.
//! Miles' proprietary speaker filtering is not reproduced by this adapter.
use super::looping;
use bevy::prelude::Vec3;
use rodio::{ChannelCount, SampleRate, Source, source::UniformSourceIterator};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

pub(super) fn balance(listener: Vec3, right: Vec3, emitter: Vec3) -> f32 {
    (emitter - listener)
        .normalize_or_zero()
        .dot(right)
        .clamp(-1.0, 1.0)
}

pub(super) enum Decoder {
    Direct(looping::Decoder),
    Stereo(Box<Stereo>),
}

pub(super) struct Stereo {
    source: UniformSourceIterator<looping::Decoder>,
    balance: Arc<AtomicU32>,
    channel: usize,
    gains: [f32; 2],
}

impl Decoder {
    pub(super) fn new(source: looping::Decoder, balance: Option<Arc<AtomicU32>>) -> Self {
        let Some(balance) = balance else {
            return Self::Direct(source);
        };
        let rate = source.sample_rate();
        Self::Stereo(Box::new(Stereo {
            source: UniformSourceIterator::new(source, ChannelCount::new(2).expect("stereo"), rate),
            balance,
            channel: 0,
            gains: [1.0; 2],
        }))
    }
}

impl Iterator for Decoder {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        match self {
            Self::Direct(source) => source.next(),
            Self::Stereo(stereo) => {
                let sample = stereo.source.next()?;
                if stereo.channel == 0 {
                    let pan = f32::from_bits(stereo.balance.load(Ordering::Relaxed));
                    stereo.gains = [1.0 - pan.max(0.0), 1.0 + pan.min(0.0)];
                }
                let sample = sample * stereo.gains[stereo.channel];
                stereo.channel ^= 1;
                Some(sample)
            }
        }
    }
}

impl Source for Decoder {
    fn current_span_len(&self) -> Option<usize> {
        match self {
            Self::Direct(source) => source.current_span_len(),
            Self::Stereo(stereo) => stereo.source.current_span_len(),
        }
    }

    fn channels(&self) -> ChannelCount {
        match self {
            Self::Direct(source) => source.channels(),
            Self::Stereo(stereo) => stereo.source.channels(),
        }
    }

    fn sample_rate(&self) -> SampleRate {
        match self {
            Self::Direct(source) => source.sample_rate(),
            Self::Stereo(stereo) => stereo.source.sample_rate(),
        }
    }

    fn total_duration(&self) -> Option<Duration> {
        match self {
            Self::Direct(source) => source.total_duration(),
            Self::Stereo(stereo) => stereo.source.total_duration(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;

    fn samples(channels: u16, samples: Vec<f32>, pan: Option<Arc<AtomicU32>>) -> Decoder {
        let sample = SamplesBuffer::new(
            ChannelCount::new(channels).unwrap(),
            SampleRate::new(22_050).unwrap(),
            samples,
        );
        Decoder::new(
            looping::Decoder::Once(rodio::source::from_iter(vec![sample])),
            pan,
        )
    }

    #[test]
    fn original_pcm_has_independent_left_center_right_stereo_output() {
        for (position, expected) in [
            (Vec3::NEG_X, [0.25, 0.0, -0.5, 0.0]),
            (Vec3::NEG_Z, [0.25, 0.25, -0.5, -0.5]),
            (Vec3::X, [0.0, 0.25, 0.0, -0.5]),
        ] {
            let pan = Arc::new(AtomicU32::new(
                balance(Vec3::ZERO, Vec3::X, position).to_bits(),
            ));
            let output = samples(1, vec![0.25, -0.5], Some(pan));
            assert_eq!(output.channels().get(), 2);
            assert_eq!(output.sample_rate().get(), 22_050);
            assert_eq!(output.collect::<Vec<_>>(), expected);
        }
    }

    #[test]
    fn balance_preserves_stereo_channels_and_updates_only_at_frame_boundaries() {
        let pan = Arc::new(AtomicU32::new(0.0_f32.to_bits()));
        let mut output = samples(
            2,
            vec![0.25, -0.5, 0.75, -1.0, 0.5, 0.125],
            Some(pan.clone()),
        );
        assert_eq!(output.next(), Some(0.25));
        pan.store(0.5_f32.to_bits(), Ordering::Relaxed);
        assert_eq!(output.next(), Some(-0.5));
        assert_eq!(output.next(), Some(0.375));
        assert_eq!(output.next(), Some(-1.0));
        pan.store((-1.0_f32).to_bits(), Ordering::Relaxed);
        assert_eq!(output.collect::<Vec<_>>(), [0.5, 0.0]);
    }

    #[test]
    fn rotated_listener_changes_sides_without_adding_distance_attenuation() {
        // Direction normalization performs f32 square root/division. Two ULPs
        // at unit gain bound its rounding; no acoustic tolerance is implied.
        for (right, position, expected) in [
            (Vec3::X, Vec3::new(3.0, 0.0, -4.0), 0.6),
            (Vec3::NEG_Z, Vec3::new(3.0, 0.0, -4.0), 0.8),
            (Vec3::NEG_X, Vec3::new(30.0, 0.0, -40.0), -0.6),
        ] {
            assert!((balance(Vec3::ZERO, right, position) - expected).abs() <= 2.0 * f32::EPSILON);
        }
        assert_eq!(
            balance(Vec3::ZERO, Vec3::X, Vec3::Y).to_bits(),
            0.0_f32.to_bits()
        );
        assert_eq!(
            balance(Vec3::ZERO, Vec3::X, Vec3::ZERO).to_bits(),
            0.0_f32.to_bits()
        );
        let output = samples(2, vec![0.25, -0.5], None);
        assert_eq!(output.collect::<Vec<_>>(), [0.25, -0.5]);
    }
}
