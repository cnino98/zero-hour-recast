//! Legacy views have no script continuation; new views require the full extension.
use crate::persistence::{decode_value, encode_value};
use serde::{Serialize, de::DeserializeOwned};

// First legacy field is a finite f32 camera coordinate. This NaN prefix cannot
// collide with a valid old view, including negative/large map coordinates.
const MAGIC: [u8; 8] = [0x50, 0x56, 0xc0, 0x7f, b'R', b'S', b'L', b'T'];
const VERSION: u8 = 1;

pub(super) fn encode<T: Serialize, E: Serialize>(
    view: &T,
    extension: &E,
) -> Result<Vec<u8>, String> {
    let mut bytes = MAGIC.to_vec();
    bytes.extend(encode_value(&(VERSION, view, extension))?);
    Ok(bytes)
}

pub(super) fn decode<T: DeserializeOwned, E: DeserializeOwned>(
    bytes: &[u8],
) -> Result<(T, Option<E>), String> {
    if let Some(payload) = bytes.strip_prefix(&MAGIC) {
        if payload.first().copied() != Some(VERSION) {
            return Err("Unsupported saved presentation version".into());
        }
        let (_, view, extension): (u8, T, E) = decode_value(payload)?;
        Ok((view, Some(extension)))
    } else {
        decode_value(bytes).map(|view| (view, None))
    }
}

#[cfg(test)]
mod tests {
    use super::{MAGIC, decode, encode};
    use crate::persistence::encode_value;

    #[test]
    fn legacy_absence_and_malformed_new_extension_are_distinct() {
        let old = encode_value(&[1.0_f32, -2.0]).unwrap();
        let (view, extra) = decode::<[f32; 2], Vec<u8>>(&old).unwrap();
        assert_eq!(
            view.map(f32::to_bits),
            [1.0_f32.to_bits(), (-2.0_f32).to_bits()]
        );
        assert!(extra.is_none());
        let mut current = encode(&view, &vec![7_u8, 9]).unwrap();
        assert_eq!(
            decode::<[f32; 2], Vec<u8>>(&current).unwrap().1.unwrap(),
            [7, 9]
        );
        assert!(decode::<[f32; 2], Vec<u8>>(&current[..current.len() - 1]).is_err());
        current[MAGIC.len()] = 2;
        assert!(decode::<[f32; 2], Vec<u8>>(&current).is_err());
        current.push(0);
        assert!(decode::<[f32; 2], Vec<u8>>(&current).is_err());
    }
}
