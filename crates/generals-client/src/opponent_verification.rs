//! Shared benchmark diagnostics covered by asset-free tests.
mod performance;

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/opponent_verification.rs"
));
