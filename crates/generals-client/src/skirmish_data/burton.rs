//! Original paid Burton and its HUD consumers against the installed Zero Hour archives.

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/burton/installed_tests.rs"
));

#[cfg(test)]
#[path = "burton/demo_tests.rs"]
mod demo_tests;
