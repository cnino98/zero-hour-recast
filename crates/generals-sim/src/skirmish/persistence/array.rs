//! Fixed source arrays above serde's built-in length range.
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

pub fn serialize<S: Serializer, T: Serialize, const N: usize>(
    values: &[T; N],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    values.as_slice().serialize(serializer)
}

pub fn deserialize<'de, D: Deserializer<'de>, T: Deserialize<'de>, const N: usize>(
    deserializer: D,
) -> Result<[T; N], D::Error> {
    Vec::<T>::deserialize(deserializer)?
        .try_into()
        .map_err(|_| D::Error::custom("incorrect fixed-array length"))
}

pub mod rows {
    use super::{Serialize, Serializer};

    pub fn serialize<S: Serializer, T: Serialize, const N: usize, const M: usize>(
        values: &[[T; N]; M],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        values
            .iter()
            .map(<[T; N]>::as_slice)
            .collect::<Vec<_>>()
            .serialize(serializer)
    }
}
