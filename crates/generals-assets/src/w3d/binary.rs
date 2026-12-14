//! Bounded W3D chunk records and little-endian scalar decoding.
use super::{CHUNK_HEADER_BYTES, CONTAINER_FLAG, Error};

pub(super) struct Chunk<'a> {
    pub(super) id: u32,
    pub(super) body: &'a [u8],
    pub(super) container: bool,
}

impl Chunk<'_> {
    pub(super) const fn require_container(&self) -> Result<(), Error> {
        if self.container {
            Ok(())
        } else {
            Err(Error::InvalidChunk("missing container flag"))
        }
    }
}

pub(super) struct Chunks<'a> {
    pub(super) remaining: &'a [u8],
}

impl<'a> Chunks<'a> {
    pub(super) const fn new(bytes: &'a [u8]) -> Self {
        Self { remaining: bytes }
    }
}

impl<'a> Iterator for Chunks<'a> {
    type Item = Result<Chunk<'a>, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining.is_empty() {
            return None;
        }
        let input = std::mem::take(&mut self.remaining);
        let result = (|| {
            let id = read_u32(input, 0)?;
            let size_flags = read_u32(input, 4)?;
            let size = usize::try_from(size_flags & !CONTAINER_FLAG)
                .map_err(|_| Error::LimitExceeded("chunk size"))?;
            let end = CHUNK_HEADER_BYTES
                .checked_add(size)
                .ok_or(Error::Truncated)?;
            let body = input.get(CHUNK_HEADER_BYTES..end).ok_or(Error::Truncated)?;
            self.remaining = input.get(end..).ok_or(Error::Truncated)?;
            Ok(Chunk {
                id,
                body,
                container: size_flags & CONTAINER_FLAG != 0,
            })
        })();
        Some(result)
    }
}

pub(super) const fn set_once<'a>(
    slot: &mut Option<&'a [u8]>,
    bytes: &'a [u8],
) -> Result<(), Error> {
    if slot.replace(bytes).is_some() {
        Err(Error::InvalidChunk("duplicate required chunk"))
    } else {
        Ok(())
    }
}

pub(super) fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, Error> {
    let end = offset.checked_add(2).ok_or(Error::Truncated)?;
    let value: [u8; 2] = bytes
        .get(offset..end)
        .ok_or(Error::Truncated)?
        .try_into()
        .map_err(|_| Error::Truncated)?;
    Ok(u16::from_le_bytes(value))
}

pub(super) fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, Error> {
    let end = offset.checked_add(4).ok_or(Error::Truncated)?;
    let value: [u8; 4] = bytes
        .get(offset..end)
        .ok_or(Error::Truncated)?
        .try_into()
        .map_err(|_| Error::Truncated)?;
    Ok(u32::from_le_bytes(value))
}

pub(super) fn read_float(bytes: &[u8], offset: usize) -> Result<f32, Error> {
    let value = f32::from_bits(read_u32(bytes, offset)?);
    if value.is_finite() {
        Ok(value)
    } else {
        Err(Error::NonFinite)
    }
}

pub(super) fn read_vector(bytes: &[u8], offset: usize) -> Result<[f32; 3], Error> {
    Ok([
        read_float(bytes, offset)?,
        read_float(bytes, offset + 4)?,
        read_float(bytes, offset + 8)?,
    ])
}

pub(super) fn read_name(bytes: &[u8]) -> Result<String, Error> {
    let end = bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(bytes.len());
    let name =
        std::str::from_utf8(&bytes[..end]).map_err(|_| Error::Unsupported("non-UTF-8 name"))?;
    Ok(name.to_owned())
}

pub(super) fn read_count(
    bytes: &[u8],
    offset: usize,
    limit: usize,
    kind: &'static str,
) -> Result<usize, Error> {
    let count =
        usize::try_from(read_u32(bytes, offset)?).map_err(|_| Error::LimitExceeded(kind))?;
    if count > limit {
        Err(Error::LimitExceeded(kind))
    } else {
        Ok(count)
    }
}
