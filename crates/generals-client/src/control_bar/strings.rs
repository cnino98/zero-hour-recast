//! Bounded original CSF string-table decoding.
use super::{BTreeMap, Error, MAX_CSF_LABELS, MAX_CSF_VARIANTS};

pub(super) fn take<'a>(bytes: &mut &'a [u8], count: usize) -> Result<&'a [u8], Box<dyn Error>> {
    let (head, rest) = bytes.split_at_checked(count).ok_or("truncated CSF")?;
    *bytes = rest;
    Ok(head)
}

pub(super) fn integer(bytes: &mut &[u8]) -> Result<usize, Box<dyn Error>> {
    Ok(usize::try_from(u32::from_le_bytes(
        take(bytes, 4)?.try_into()?,
    ))?)
}

pub fn strings(mut bytes: &[u8]) -> Result<BTreeMap<String, String>, Box<dyn Error>> {
    // GameTextManager::parseCSF: first string per label, inverted UTF-16LE.
    if take(&mut bytes, 4)? != b" FSC" || integer(&mut bytes)? != 3 {
        return Err("unsupported CSF header".into());
    }
    let count = integer(&mut bytes)?;
    if count > MAX_CSF_LABELS {
        return Err("excessive CSF labels".into());
    }
    take(&mut bytes, 12)?;
    let mut result = BTreeMap::new();
    for _ in 0..count {
        if take(&mut bytes, 4)? != b" LBL" {
            return Err("invalid CSF label".into());
        }
        let variants = integer(&mut bytes)?;
        if variants > MAX_CSF_VARIANTS {
            return Err("excessive CSF variants".into());
        }
        let length = integer(&mut bytes)?;
        let label = std::str::from_utf8(take(&mut bytes, length)?)?.to_ascii_lowercase();
        for variant in 0..variants {
            let kind = take(&mut bytes, 4)?;
            if kind != b" RTS" && kind != b"WRTS" {
                return Err("invalid CSF string".into());
            }
            let length = integer(&mut bytes)?
                .checked_mul(2)
                .ok_or("CSF length overflow")?;
            let encoded = take(&mut bytes, length)?;
            if variant == 0 {
                let units: Vec<_> = encoded
                    .chunks_exact(2)
                    .map(|pair| !u16::from_le_bytes([pair[0], pair[1]]))
                    .collect();
                result.insert(label.clone(), String::from_utf16(&units)?);
            }
            if kind == b"WRTS" {
                let length = integer(&mut bytes)?;
                take(&mut bytes, length)?;
            }
        }
    }
    Ok(result)
}
