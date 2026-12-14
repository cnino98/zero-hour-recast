//! Portable command arguments without enabling Bevy's unrelated serialization features.
use serde::{Deserialize, Deserializer, de::Error};

pub type PowerName = &'static str;

pub fn power<'de, D: Deserializer<'de>>(deserializer: D) -> Result<&'static str, D::Error> {
    let name = String::deserialize(deserializer)?;
    crate::control_bar::supported_power(&name)
        .ok_or_else(|| D::Error::custom("unknown saved command power"))
}

pub mod vec2 {
    use bevy::prelude::Vec2;
    use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
    use std::borrow::Borrow;
    pub fn serialize<S: Serializer>(
        point: impl Borrow<Vec2>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        point.borrow().to_array().serialize(serializer)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec2, D::Error> {
        let point = <[f32; 2]>::deserialize(deserializer)?;
        if !point.into_iter().all(f32::is_finite) {
            return Err(D::Error::custom("nonfinite command position"));
        }
        Ok(Vec2::from_array(point))
    }
}

pub mod vec3 {
    use bevy::prelude::Vec3;
    use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
    pub fn serialize<S: Serializer>(point: &Vec3, serializer: S) -> Result<S::Ok, S::Error> {
        point.to_array().serialize(serializer)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec3, D::Error> {
        let point = <[f32; 3]>::deserialize(deserializer)?;
        if !point.into_iter().all(f32::is_finite) {
            return Err(D::Error::custom("nonfinite command position"));
        }
        Ok(Vec3::from_array(point))
    }
}

pub mod optional_vec3 {
    use bevy::prelude::Vec3;
    use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
    use std::borrow::Borrow;
    pub fn serialize<S: Serializer>(
        point: impl Borrow<Option<Vec3>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        point
            .borrow()
            .map(|point| point.to_array())
            .serialize(serializer)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Vec3>, D::Error> {
        let point = Option::<[f32; 3]>::deserialize(deserializer)?;
        if point.is_some_and(|point| !point.into_iter().all(f32::is_finite)) {
            return Err(D::Error::custom("nonfinite command position"));
        }
        Ok(point.map(Vec3::from_array))
    }
}
