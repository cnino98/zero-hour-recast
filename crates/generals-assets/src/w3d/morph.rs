//! SH 2bfaea60 `HMorphAnimClass` and `TimeCodedMorphKeysClass`.
//! The native loader ignores Version; serialized pivot routing controls channels.
use super::{
    Chunks, Error, MAX_PIVOTS,
    animation::{Clip, slerp},
    read_float, read_name, read_u32, set_once,
};
use num_traits::ToPrimitive;

#[derive(Clone)]
pub(super) struct Morph {
    pub name: String,
    pub hierarchy: String,
    pub frames: u16,
    pub rate: f32,
    pub channels: Vec<Channel>,
    routing: Vec<usize>,
}
#[derive(Clone)]
pub(super) struct Channel {
    pub name: String,
    keys: Vec<(u32, u32)>,
    pose: Option<Clip>,
}

impl Morph {
    pub(super) fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let mut header = None;
        let mut channels = Vec::new();
        let mut routing = None;
        for part in Chunks::new(bytes) {
            let part = part?;
            match part.id {
                0x2c1 => set_once(&mut header, part.body)?,
                0x2c2 => {
                    part.require_container()?;
                    channels.push(Channel::parse(part.body)?);
                }
                0x2c5 => set_once(&mut routing, part.body)?,
                _ => {}
            }
        }
        let header = header.ok_or(Error::InvalidChunk("morph header missing"))?;
        if header.len() != 48 {
            return Err(Error::InvalidChunk("morph header size"));
        }
        let frames = u16::try_from(read_u32(header, 36)?)
            .map_err(|_| Error::LimitExceeded("morph frame count"))?;
        let rate = read_float(header, 40)?;
        let count = usize::try_from(read_u32(header, 44)?)
            .map_err(|_| Error::LimitExceeded("morph channels"))?;
        if frames == 0 || rate <= 0.0 || count == 0 || count > MAX_PIVOTS || count != channels.len()
        {
            return Err(Error::InvalidChunk("morph duration/channel count"));
        }
        let hierarchy = read_name(&header[20..36])?;
        let name = format!("{hierarchy}.{}", read_name(&header[4..20])?);
        let routing = routing.unwrap_or_default();
        if routing.len() % 4 != 0 || routing.len() / 4 > MAX_PIVOTS {
            return Err(Error::InvalidChunk("morph pivot routing size"));
        }
        let routing = (0..routing.len() / 4)
            .map(|i| {
                let channel = usize::try_from(read_u32(routing, i * 4)?)
                    .map_err(|_| Error::InvalidChunk("morph channel index"))?;
                if channel >= count {
                    return Err(Error::InvalidChunk("morph channel index"));
                }
                Ok(channel)
            })
            .collect::<Result<Vec<_>, Error>>()?;
        Ok(Self {
            name,
            hierarchy,
            frames,
            rate,
            channels,
            routing,
        })
    }

    pub(super) fn bind(&mut self, poses: Vec<Clip>, pivots: usize) -> Result<(), Error> {
        if poses.len() != self.channels.len() || self.routing.len() > pivots {
            return Err(Error::InvalidChunk("morph pose/routing count"));
        }
        self.routing.resize(pivots, 0);
        for (channel, pose) in self.channels.iter_mut().zip(poses) {
            if !channel.name.eq_ignore_ascii_case(&pose.name) {
                return Err(Error::InvalidChunk("morph pose name mismatch"));
            }
            if pose.pivot_limit(&self.hierarchy, pivots)? < pivots {
                return Err(Error::InvalidChunk("morph pose hierarchy too short"));
            }
            channel.pose = Some(pose);
        }
        Ok(())
    }

    pub(super) fn resolved(&self) -> bool {
        self.channels.iter().all(|channel| channel.pose.is_some())
    }

    pub(super) fn sample(&self, pivot: usize, frame: f32) -> ([f32; 3], [f32; 4], bool) {
        let channel = &self.channels[self.routing[pivot]];
        let (first, next, ratio) = channel.interval(frame);
        let pose = channel.pose.as_ref().expect("bound morph poses");
        let (a, qa, _) = pose.sample(pivot, first.to_f32().expect("u32 frame"));
        let (b, qb, _) = pose.sample(pivot, next.to_f32().expect("u32 frame"));
        (
            std::array::from_fn(|i| {
                let delta = (b[i] - a[i]) * ratio;
                a[i] + delta
            }),
            slerp(qa, qb, ratio),
            true,
        )
    }
}

impl Channel {
    fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let mut name = None;
        let mut keys = None;
        for part in Chunks::new(bytes) {
            let part = part?;
            match part.id {
                0x2c3 => set_once(&mut name, part.body)?,
                0x2c4 => set_once(&mut keys, part.body)?,
                _ => {}
            }
        }
        let name = read_name(name.ok_or(Error::InvalidChunk("morph pose name missing"))?)?;
        let bytes = keys.ok_or(Error::InvalidChunk("morph keys missing"))?;
        if bytes.is_empty() || bytes.len() % 8 != 0 || bytes.len() / 8 > usize::from(u16::MAX) {
            return Err(Error::InvalidChunk("morph key count"));
        }
        let mut keys: Vec<(u32, u32)> = Vec::new();
        for index in 0..bytes.len() / 8 {
            let key = (read_u32(bytes, index * 8)?, read_u32(bytes, index * 8 + 4)?);
            if keys.last().is_some_and(|prior| prior.0 >= key.0) {
                return Err(Error::InvalidChunk("morph key order"));
            }
            keys.push(key);
        }
        Ok(Self {
            name,
            keys,
            pose: None,
        })
    }
    fn interval(&self, frame: f32) -> (u32, u32, f32) {
        let first = self.keys[0];
        let last = self.keys[self.keys.len() - 1];
        if frame < 0.0 {
            return (first.1, first.1, 0.0);
        }
        if frame >= last.0.to_f32().expect("u32 frame") {
            return (last.1, last.1, 0.0);
        }
        let index = self
            .keys
            .partition_point(|key| key.0.to_f32().expect("u32 frame") <= frame)
            .saturating_sub(1);
        let (a, b) = (self.keys[index], self.keys[index + 1]);
        (
            a.1,
            b.1,
            (frame - a.0.to_f32().expect("u32 frame"))
                / (b.0 - a.0).to_f32().expect("u32 duration"),
        )
    }
}
