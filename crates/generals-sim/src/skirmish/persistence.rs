//! Versioned port snapshots of the complete mutable simulation graph.
//!
//! SH 2bfaea60 `GameState::init` / `xferSnapshot` / `loadPostProcess`:
//! restore object identities and pending module state before resuming updates.
//! This is a port format, not an original `.sav` binary decoder.
use super::Skirmish;
use bincode::Options;
use serde::{Deserialize, Serialize};

pub(crate) mod array;
pub(crate) mod condition;
mod logic;
mod state;
mod validate;

const MAGIC: &[u8; 8] = b"ZHRSAVE\0";
const VERSION: u32 = 2;
// Admission limit for the port file format, independent of gameplay capacities.
pub const MAX_BYTES: u64 = 256 * 1024 * 1024;
const HEADER_BYTES: usize = 8 + 4 + 8 + 32;
pub const SOURCE_REVISION: &str = "2bfaea60b3b9d5a798a0d0a1aff7ea61b6cee3ed";

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub map: [u8; 32],
    pub rules: [u8; 32],
    pub content: [u8; 32],
    pub executable: [u8; 32],
    pub source: String,
    pub engine: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Metadata {
    pub identity: Identity,
    pub frame: u64,
}

#[derive(Debug)]
pub struct Error(String);

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
impl From<bincode::Error> for Error {
    fn from(error: bincode::Error) -> Self {
        Self(error.to_string())
    }
}

fn codec() -> impl Options {
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_little_endian()
        .reject_trailing_bytes()
        .with_limit(MAX_BYTES)
}

/// Digest the actual installed, resolved rules used by this simulation.
/// # Errors
/// Rejects a rule graph larger than the supported save payload.
pub fn identity(
    game: &Skirmish,
    map: [u8; 32],
    content: [u8; 32],
    executable: [u8; 32],
) -> Result<Identity, Error> {
    let rules = codec().serialize(&(
        &game.catalog,
        &game.delivery_lists,
        &game.command_buttons,
        &game.command_set_products,
        &game.disabled_sounds,
        &game.rules,
        &game.ai_rules,
        &game.progression,
        &game.opponent_rules,
        game.is_shell(),
        game.map_scripts.definitions(),
        &game.layout,
    ))?;
    Ok(Identity {
        map,
        content,
        executable,
        rules: *blake3::hash(&rules).as_bytes(),
        source: SOURCE_REVISION.into(),
        engine: env!("CARGO_PKG_VERSION").into(),
    })
}

#[derive(Serialize)]
struct Borrowed<'a> {
    metadata: &'a Metadata,
    state: &'a Skirmish,
}

#[derive(Deserialize)]
struct Decoded {
    metadata: Metadata,
    state: state::Snapshot,
}

/// Save only between complete logic frames. Installed rules remain external.
/// # Errors
/// Rejects an active update, incompatible identity, or oversized state.
pub fn encode(game: &Skirmish, identity: &Identity) -> Result<Vec<u8>, Error> {
    if game.logic_update || game.map_loading {
        return Err(Error(
            "Cannot save during a simulation update or map load".into(),
        ));
    }
    let expected = self::identity(game, identity.map, identity.content, identity.executable)?;
    if expected != *identity {
        return Err(Error("Save rules or engine identity changed".into()));
    }
    let metadata = Metadata {
        identity: identity.clone(),
        frame: game.tick,
    };
    let payload = codec().serialize(&Borrowed {
        metadata: &metadata,
        state: game,
    })?;
    let mut bytes = Vec::with_capacity(HEADER_BYTES + payload.len());
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&VERSION.to_le_bytes());
    bytes.extend_from_slice(
        &u64::try_from(payload.len())
            .map_err(|error| Error(error.to_string()))?
            .to_le_bytes(),
    );
    bytes.extend_from_slice(blake3::hash(&payload).as_bytes());
    bytes.extend_from_slice(&payload);
    Ok(bytes)
}

fn payload<'a>(bytes: &'a [u8], versions: &[u32]) -> Result<&'a [u8], Error> {
    if bytes.len() < HEADER_BYTES || &bytes[..8] != MAGIC {
        return Err(Error("Not a Zero Hour Recast save file".into()));
    }
    let version = u32::from_le_bytes(bytes[8..12].try_into().expect("fixed header"));
    if !versions.contains(&version) {
        return Err(Error(format!("Unsupported save version {version}")));
    }
    let length = u64::from_le_bytes(bytes[12..20].try_into().expect("fixed header"));
    if length > MAX_BYTES || usize::try_from(length).ok() != Some(bytes.len() - HEADER_BYTES) {
        return Err(Error("Invalid save payload length".into()));
    }
    let payload = &bytes[HEADER_BYTES..];
    if blake3::hash(payload).as_bytes() != &bytes[20..HEADER_BYTES] {
        return Err(Error("Save checksum mismatch".into()));
    }
    Ok(payload)
}

/// Inspect compatibility metadata without constructing or replacing a live world.
/// # Errors
/// Rejects damaged files and unsupported format versions.
pub fn inspect(bytes: &[u8]) -> Result<Metadata, Error> {
    // V1 has the same metadata prefix. Listing it does not admit its old state layout.
    let payload = payload(bytes, &[1, VERSION])?;
    codec()
        .allow_trailing_bytes()
        .deserialize(payload)
        .map_err(Into::into)
}

/// Read a supported metadata format version without admitting its state layout.
/// # Errors
/// Rejects damaged envelopes and unknown versions.
pub fn inspect_version(bytes: &[u8]) -> Result<u32, Error> {
    payload(bytes, &[1, VERSION])?;
    Ok(u32::from_le_bytes(
        bytes
            .get(8..12)
            .ok_or_else(|| Error("Invalid save header".into()))?
            .try_into()
            .map_err(|_| Error("Invalid save header".into()))?,
    ))
}

/// Decode and validate into a new world; the caller replaces its live world only on success.
/// The baseline must be freshly constructed from the selected map and installed rules.
/// # Errors
/// Rejects incompatible content, corrupt state, or invalid referenced identities.
pub fn restore(bytes: &[u8], baseline: Skirmish, expected: &Identity) -> Result<Skirmish, Error> {
    let decoded: Decoded = codec().deserialize(payload(bytes, &[VERSION])?)?;
    if decoded.metadata.identity != *expected
        || self::identity(
            &baseline,
            expected.map,
            expected.content,
            expected.executable,
        )? != *expected
    {
        return Err(Error(
            "Save map, installed rules, source revision or engine differs".into(),
        ));
    }
    let game = decoded
        .state
        .install(baseline)
        .map_err(|message| Error(message.into()))?;
    if game.tick != decoded.metadata.frame {
        return Err(Error("Save frame mismatch".into()));
    }
    validate::world(&game).map_err(|message| Error(message.into()))?;
    Ok(game)
}

/// Check authoritative state at the same completed logic-frame boundary.
/// # Errors
/// Rejects a graph exceeding the format size limit.
pub fn digest(game: &Skirmish) -> Result<[u8; 32], Error> {
    logic::digest(game)
}

/// External player preference captured at the replay command boundary.
#[must_use]
pub fn retaliation(game: &Skirmish) -> &[bool] {
    &game.retaliation_enabled
}

/// Apply the original recorded preference before scripts and command admission.
/// # Errors
/// Rejects a player count different from the loaded match.
pub fn restore_retaliation(game: &mut Skirmish, values: &[bool]) -> Result<(), Error> {
    if values.len() != game.players.len() {
        return Err(Error("Replay player preferences differ".into()));
    }
    game.retaliation_enabled.copy_from_slice(values);
    Ok(())
}

#[cfg(test)]
mod tests;

/// Original lobby order and options needed to reconstruct installed rule bindings.
#[derive(Serialize, Deserialize)]
pub struct Reconstruction {
    slots: Vec<super::PlayerSlot>,
    choices: Vec<super::Faction>,
    seed: u32,
    cash: u32,
    superweapons: u32,
}

impl Reconstruction {
    #[must_use]
    pub fn capture(game: &Skirmish) -> Self {
        Self {
            slots: game.original_lobby_slots.clone(),
            choices: game.faction_choices.clone(),
            seed: game.layout.random_seed,
            cash: game.rules.starting_cash,
            superweapons: game.superweapon_limit,
        }
    }

    /// Bind the same resolved catalog and AI setup before installing mutable state.
    /// # Errors
    /// Rejects incompatible lobby slots or faction definitions in the fresh baseline.
    pub fn apply(&self, game: &mut Skirmish) -> Result<(), Error> {
        game.configure_faction_choices(self.choices.clone())
            .map_err(|message| Error(message.into()))?;
        game.set_random_seed(self.seed);
        game.set_match_options(self.cash, self.superweapons);
        game.reset_slots(self.slots.clone())
            .map_err(|message| Error(message.into()))
    }
}
