//! Shared slow-tick sampling used by installed benchmarks.
mod slow_ticks;

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/opponent_verification/performance.rs"
));
