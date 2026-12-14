//! Rebind saved native condition names to their existing static identifiers.
use serde::{Deserialize, Deserializer, de::Error};

pub type Name = &'static str;

fn resolve<E: Error>(name: &str) -> Result<&'static str, E> {
    const CONDITIONS: [&str; 18] = [
        "PACKING",
        "UNPACKING",
        "FIRING_A",
        "FIRING_B",
        "FIRING_C",
        "BETWEEN_FIRING_SHOTS_A",
        "BETWEEN_FIRING_SHOTS_B",
        "BETWEEN_FIRING_SHOTS_C",
        "RELOADING_A",
        "RELOADING_B",
        "RELOADING_C",
        "PREATTACK_A",
        "PREATTACK_B",
        "PREATTACK_C",
        "CENTER_TO_RIGHT",
        "CENTER_TO_LEFT",
        "RIGHT_TO_CENTER",
        "LEFT_TO_CENTER",
    ];
    CONDITIONS
        .into_iter()
        .chain(super::super::combat_bike::RIDER_MODELS)
        .find(|candidate| *candidate == name)
        .ok_or_else(|| E::custom("unknown saved native model condition"))
}

pub fn optional<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<&'static str>, D::Error> {
    Option::<String>::deserialize(deserializer)?
        .as_deref()
        .map(resolve)
        .transpose()
}

pub fn slots<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<[Option<&'static str>; 3], D::Error> {
    let values = <[Option<String>; 3]>::deserialize(deserializer)?;
    let [a, b, c] = values;
    Ok([
        a.as_deref().map(resolve).transpose()?,
        b.as_deref().map(resolve).transpose()?,
        c.as_deref().map(resolve).transpose()?,
    ])
}
