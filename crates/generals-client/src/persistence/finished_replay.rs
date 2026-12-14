//! A score-screen copy is bound to the completed recorder, never an arbitrary old file.
use super::storage;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct FinishedReplay {
    pub(crate) generation: u32,
    pub(crate) path: PathBuf,
    checksum: blake3::Hash,
}
impl FinishedReplay {
    pub(crate) fn read(path: PathBuf, generation: u32) -> Result<Self, String> {
        let bytes = storage::read(&path)?;
        storage::unpack(storage::REPLAY_MAGIC, &bytes)?;
        Ok(Self {
            generation,
            path,
            checksum: blake3::hash(&bytes),
        })
    }

    /// Preserve the exact finished envelope, refusing stale source bytes and unconfirmed replacements.
    pub(crate) fn copy_to(&self, destination: &Path, overwrite: bool) -> Result<bool, String> {
        let bytes = storage::read(&self.path)?;
        if blake3::hash(&bytes) != self.checksum {
            return Err("The completed replay has changed".into());
        }
        if self.path == destination {
            return Ok(false);
        }
        // A replay name may not redirect an overwrite through a link or a directory.
        match std::fs::symlink_metadata(destination) {
            Ok(metadata) if !metadata.file_type().is_file() => {
                return Err("Replay destination is not a regular file".into());
            }
            Ok(_) if !overwrite => return Err("Replay already exists".into()),
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
        if overwrite {
            storage::write_atomic(destination, &bytes)?;
        } else {
            storage::write_new(destination, &bytes)?;
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finished_copy_keeps_exact_bytes_and_refuses_stale_or_unconfirmed_overwrite() {
        let root =
            std::env::temp_dir().join(format!("generals-finished-replay-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let source = root.join("LastReplay.rep");
        let destination = root.join("named.rep");
        let bytes = storage::pack(storage::REPLAY_MAGIC, b"completed recording").unwrap();
        storage::write_atomic(&source, &bytes).unwrap();
        let finished = FinishedReplay::read(source.clone(), 9).unwrap();
        assert!(!finished.copy_to(&source, true).unwrap());
        assert!(finished.copy_to(&destination, false).unwrap());
        assert_eq!(std::fs::read(&destination).unwrap(), bytes);
        assert!(finished.copy_to(&destination, false).is_err());
        assert!(finished.copy_to(&destination, true).unwrap());
        storage::write_atomic(
            &source,
            &storage::pack(storage::REPLAY_MAGIC, b"another game").unwrap(),
        )
        .unwrap();
        assert!(finished.copy_to(&destination, true).is_err());
        assert_eq!(std::fs::read(&destination).unwrap(), bytes);
        std::fs::remove_dir_all(root).unwrap();
    }
}
