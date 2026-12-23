//! JSON the way the editor and the stored files have it: whole numbers without a fraction, and fields that can be
//! absent, null or set.
use serde::{Deserialize, Deserializer, Serializer};
use serde_json::Value;

/// Largest integer that a 64-bit float and the editor's numbers hold exactly.
pub const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

/// Whether a number is an integer within MAX_SAFE_INTEGER.
pub fn is_whole(value: f64) -> bool {
    value.fract() == 0.0 && value.abs() <= MAX_SAFE_INTEGER
}

/// Writes a number without a needless fraction: 16, not 16.0.
fn write_number<S: Serializer>(value: f64, serializer: S) -> Result<S::Ok, S::Error> {
    if is_whole(value) {
        serializer.serialize_i64(value as i64)
    } else {
        serializer.serialize_f64(value)
    }
}

/// A number as a JSON value without a needless fraction.
pub fn number_value(value: f64) -> Value {
    if is_whole(value) {
        Value::from(value as i64)
    } else {
        Value::from(value)
    }
}

/// `#[serde(with = "number")]` for an `f64` field.
pub mod number {
    use super::*;
    pub fn serialize<S: Serializer>(value: &f64, serializer: S) -> Result<S::Ok, S::Error> {
        write_number(*value, serializer)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
        f64::deserialize(deserializer)
    }
}

/// `#[serde(with = "optional_number", default, skip_serializing_if = "Option::is_none")]` for an `Option<f64>` field.
pub mod optional_number {
    use super::*;
    pub fn serialize<S: Serializer>(value: &Option<f64>, serializer: S) -> Result<S::Ok, S::Error> {
        match value {
            Some(value) => write_number(*value, serializer),
            None => serializer.serialize_none(),
        }
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<f64>, D::Error> {
        Option::<f64>::deserialize(deserializer)
    }
}

/// A field that can be left out, set to null to clear it, or given a value.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Patch<T> {
    #[default]
    Absent,
    Null,
    Value(T),
}

impl<T: Clone> Patch<T> {
    /// Changes a stored field: absent keeps it, null clears it.
    pub fn apply(&self, field: &mut Option<T>) {
        match self {
            Patch::Absent => {}
            Patch::Null => *field = None,
            Patch::Value(value) => *field = Some(value.clone()),
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Patch<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match Option::<T>::deserialize(deserializer)? {
            Some(value) => Patch::Value(value),
            None => Patch::Null,
        })
    }
}
