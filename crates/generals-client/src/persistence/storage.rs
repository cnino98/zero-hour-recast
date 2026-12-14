//! Bounded file envelopes and durable replace-on-success writes.
use bincode::Options;
use generals_sim::skirmish::persistence::MAX_BYTES;
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

pub(super) const SAVE_MAGIC: [u8; 8] = *b"ZHRSKRM\0";
pub(super) const REPLAY_MAGIC: [u8; 8] = *b"ZHRREPL\0";
pub(super) const VERSION: u32 = 1;
const REPLAY_VERSION: u32 = 2;

pub(super) fn version(magic: [u8; 8]) -> u32 {
    if magic == REPLAY_MAGIC {
        REPLAY_VERSION
    } else {
        VERSION
    }
}
const HEADER_BYTES: usize = 52;
static TEMPORARY_SERIAL: AtomicU64 = AtomicU64::new(0);

pub(super) fn pack(magic: [u8; 8], value: &impl serde::Serialize) -> Result<Vec<u8>, String> {
    // The fixed-width tuple prefix is the on-disk header. Encode directly into
    // the final envelope so a large save never needs a second payload buffer.
    let header = u64::try_from(HEADER_BYTES).expect("header fits u64");
    let mut bytes = super::codec()
        .with_limit(MAX_BYTES + header)
        .serialize(&(magic, version(magic), 0_u64, [0_u8; 32], value))
        .map_err(|error| error.to_string())?;
    let (prefix, payload) = bytes.split_at_mut(HEADER_BYTES);
    let length = u64::try_from(payload.len()).map_err(|error| error.to_string())?;
    prefix[12..20].copy_from_slice(&length.to_le_bytes());
    prefix[20..].copy_from_slice(blake3::hash(payload).as_bytes());
    Ok(bytes)
}

pub(super) fn unpack(magic: [u8; 8], bytes: &[u8]) -> Result<&[u8], String> {
    let (stored_version, payload) = inspect(magic, bytes)?;
    if stored_version != version(magic) {
        return Err(format!("Unsupported save/replay version {stored_version}"));
    }
    Ok(payload)
}

pub(super) fn inspect(magic: [u8; 8], bytes: &[u8]) -> Result<(u32, &[u8]), String> {
    if bytes.len() < HEADER_BYTES || bytes[..8] != magic {
        return Err("Not a supported save or replay file".into());
    }
    let version = u32::from_le_bytes(bytes[8..12].try_into().expect("fixed header"));
    if version == 0 || version > self::version(magic) {
        return Err(format!("Unsupported save/replay version {version}"));
    }
    let length = u64::from_le_bytes(bytes[12..20].try_into().expect("fixed header"));
    if length > MAX_BYTES || usize::try_from(length).ok() != Some(bytes.len() - HEADER_BYTES) {
        return Err("Invalid save/replay payload length".into());
    }
    let payload = &bytes[HEADER_BYTES..];
    if blake3::hash(payload).as_bytes() != &bytes[20..HEADER_BYTES] {
        return Err("Save/replay checksum mismatch".into());
    }
    Ok((version, payload))
}

pub(super) fn read(path: &Path) -> Result<Vec<u8>, String> {
    let file = fs::File::open(path).map_err(|error| error.to_string())?;
    let maximum = MAX_BYTES + u64::try_from(HEADER_BYTES).expect("header fits u64");
    if file.metadata().map_err(|error| error.to_string())?.len() > maximum {
        return Err("Save/replay file exceeds the supported size".into());
    }
    let mut bytes = Vec::new();
    file.take(maximum + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if u64::try_from(bytes.len()).map_err(|error| error.to_string())? > maximum {
        return Err("Save/replay file grew beyond the supported size".into());
    }
    Ok(bytes)
}

pub(super) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    write(path, bytes, true)
}

pub(super) fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    write(path, bytes, false)
}

fn write(path: &Path, bytes: &[u8], replace: bool) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let serial = TEMPORARY_SERIAL.fetch_add(1, Ordering::Relaxed);
    let temporary = parent.join(format!(".save-{}-{serial}.tmp", std::process::id()));
    // A create_new collision belongs to another writer and must never be removed.
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|error| error.to_string())?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        if replace {
            fs::rename(&temporary, path)?;
        } else {
            // Both names are on the same filesystem. Linking publishes complete
            // synced bytes atomically and fails if another writer won the name.
            fs::hard_link(&temporary, path)?;
            fs::remove_file(&temporary)?;
        }
        #[cfg(unix)]
        fs::File::open(parent)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map_err(|error: std::io::Error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encoded_envelope_is_byte_identical_to_the_original_fixed_header_and_payload() {
        let state = ("Alpine Assault", vec![10_u32, 12, 14], Some(2458_u64));
        let payload = crate::persistence::encode_value(&state).unwrap();
        let mut original = b"ZHRSKRM\0".to_vec();
        original.extend(1_u32.to_le_bytes());
        original.extend(u64::try_from(payload.len()).unwrap().to_le_bytes());
        original.extend(blake3::hash(&payload).as_bytes());
        original.extend(payload);
        assert_eq!(pack(SAVE_MAGIC, &state).unwrap(), original);
    }

    #[test]
    fn recording_v2_rejects_v1_playback_but_keeps_checked_metadata_and_save_v1() {
        let current = pack(REPLAY_MAGIC, b"recording").unwrap();
        assert_eq!(inspect(REPLAY_MAGIC, &current).unwrap().0, 2);
        assert_eq!(unpack(REPLAY_MAGIC, &current).unwrap(), b"recording");
        let mut old = current;
        old[8..12].copy_from_slice(&1_u32.to_le_bytes());
        assert_eq!(
            inspect(REPLAY_MAGIC, &old).unwrap(),
            (1, b"recording".as_slice())
        );
        assert_eq!(
            unpack(REPLAY_MAGIC, &old).unwrap_err(),
            "Unsupported save/replay version 1"
        );
        *old.last_mut().unwrap() ^= 1;
        assert!(inspect(REPLAY_MAGIC, &old).is_err());
        let save = pack(SAVE_MAGIC, b"unchanged snapshot").unwrap();
        assert_eq!(inspect(SAVE_MAGIC, &save).unwrap().0, 1);
        assert_eq!(unpack(SAVE_MAGIC, &save).unwrap(), b"unchanged snapshot");
    }

    #[test]
    fn allocated_save_name_never_replaces_a_concurrent_file() {
        let serial = TEMPORARY_SERIAL.fetch_add(1, Ordering::Relaxed);
        let directory =
            std::env::temp_dir().join(format!("recast-save-{}-{serial}", std::process::id()));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("00000000.sav");
        write_new(&path, b"first complete snapshot").unwrap();
        assert!(write_new(&path, b"second complete snapshot").is_err());
        assert_eq!(fs::read(&path).unwrap(), b"first complete snapshot");
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
        write_atomic(&path, b"explicit replacement").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"explicit replacement");
        fs::remove_file(path).unwrap();
        fs::remove_dir(directory).unwrap();
    }
    #[test]
    fn envelope_rejects_corruption_wrong_kind_version_and_trailing_bytes() {
        let bytes = pack(SAVE_MAGIC, b"completed frame").unwrap();
        assert_eq!(unpack(SAVE_MAGIC, &bytes).unwrap(), b"completed frame");
        assert!(unpack(REPLAY_MAGIC, &bytes).is_err());
        for length in [0, 7, 51, bytes.len() - 1] {
            assert!(unpack(SAVE_MAGIC, &bytes[..length]).is_err());
        }
        let mut corrupt = bytes.clone();
        *corrupt.last_mut().unwrap() ^= 1;
        assert!(
            unpack(SAVE_MAGIC, &corrupt)
                .unwrap_err()
                .contains("checksum")
        );
        let mut wrong_version = bytes.clone();
        wrong_version[8..12].copy_from_slice(&2_u32.to_le_bytes());
        assert!(
            unpack(SAVE_MAGIC, &wrong_version)
                .unwrap_err()
                .contains("version 2")
        );
        let mut trailing = bytes;
        trailing.push(0);
        assert!(unpack(SAVE_MAGIC, &trailing).is_err());
    }
}
