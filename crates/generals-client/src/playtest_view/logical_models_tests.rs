//! Compare all retained prepared source parts without retaining a second full scene.
#[cfg(local_validation)]
use super::*;

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/playtest_view/logical_models_tests/installed_items.rs"
));
