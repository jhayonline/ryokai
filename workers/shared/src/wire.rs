//! Serde helpers for the two scalars whose Rust representation and wire
//! representation deliberately differ.
//!
//! `bigint` is an `i64` in Rust and a string in JSON. A pesewa amount fits in a
//! JavaScript number today, but money must not acquire a precision bug as the
//! platform grows, and byte counters will exceed 2^53 long before that. Encoding it
//! as a string removes the question permanently.
//!
//! The generator in `packages/contracts` attaches these to every `bigint` field, so
//! a new amount column cannot be added without the correct encoding.

/// `i64` ⇄ JSON string.
pub mod bigint {
    use serde::{Deserialize, Deserializer, Serializer, de::Error as _};
    use std::borrow::Cow;

    pub fn serialize<S>(value: &i64, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(itoa::Buffer::new().format(*value))
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<i64, D::Error>
    where
        D: Deserializer<'de>,
    {
        // Cow, not &str: a borrowed deserialiser works when reading a byte slice but
        // fails against an owned `serde_json::Value`, which is how the API hands payloads
        // to the workers.
        let raw = Cow::<'_, str>::deserialize(deserializer)?;
        raw.parse::<i64>().map_err(D::Error::custom)
    }
}

/// `Option<i64>` ⇄ JSON string or null.
pub mod bigint_option {
    use serde::{Deserialize, Deserializer, Serializer, de::Error as _};
    use std::borrow::Cow;

    pub fn serialize<S>(value: &Option<i64>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match value {
            Some(n) => serializer.serialize_str(itoa::Buffer::new().format(*n)),
            None => serializer.serialize_none(),
        }
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = Option::<Cow<'_, str>>::deserialize(deserializer)?;
        match raw {
            Some(s) => s.parse::<i64>().map(Some).map_err(D::Error::custom),
            None => Ok(None),
        }
    }
}
