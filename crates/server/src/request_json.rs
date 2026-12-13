//! Bounded JSON objects for mutation routes and authenticated GitHub hooks.
//! Keep the original field names and value types for the endpoint validators.

use crate::error::ApiError;
use axum::http::StatusCode;
use serde::de::{DeserializeSeed, Error, MapAccess, SeqAccess, Visitor};
use serde::Deserializer;
use serde_json::{Map, Value};

pub(crate) const MAX_JSON_BODY_BYTES: usize = 2 * 1024 * 1024; // Axum's Bytes limit.
                                                               // A compact array of small values can expand far beyond the wire size.
                                                               // Charge the root and each nested value before allocating its contents.
const MAX_VALUES: usize = 65_536;

pub(crate) fn parse_json_object(body: &[u8]) -> Result<Map<String, Value>, ApiError> {
    if body.len() > MAX_JSON_BODY_BYTES {
        return Err(ApiError {
            status: StatusCode::PAYLOAD_TOO_LARGE,
            message: "JSON body is too large".into(),
            code: None,
        });
    }
    let invalid = || ApiError::bad_request("expected one bounded JSON object with unique keys");
    let mut decoder = serde_json::Deserializer::from_slice(body);
    let mut budget = Budget(MAX_VALUES - 1);
    // deserialize_map requires an object and retains serde_json's recursion guard.
    let value = decoder
        .deserialize_map(&mut budget)
        .map_err(|_| invalid())?;
    decoder.end().map_err(|_| invalid())?;
    match value {
        Value::Object(map) => Ok(map),
        _ => Err(invalid()),
    }
}

struct Budget(usize);

impl<'de> DeserializeSeed<'de> for &mut Budget {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, decoder: D) -> Result<Value, D::Error> {
        self.0 = self
            .0
            .checked_sub(1)
            .ok_or_else(|| D::Error::custom("too many values"))?;
        decoder.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for &mut Budget {
    type Value = Value;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut input: A) -> Result<Value, A::Error> {
        let mut fields = Map::new();
        while let Some(key) = input.next_key::<String>()? {
            if fields.contains_key(&key) {
                return Err(A::Error::custom("duplicate object key"));
            }
            fields.insert(key, input.next_value_seed(&mut *self)?);
        }
        Ok(Value::Object(fields))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut input: A) -> Result<Value, A::Error> {
        let mut values = Vec::new();
        while let Some(value) = input.next_element_seed(&mut *self)? {
            values.push(value);
        }
        Ok(Value::Array(values))
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_f64<E>(self, value: f64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_str<E>(self, value: &str) -> Result<Value, E> {
        Ok(value.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserve_scalar_types_and_reject_duplicate_keys_at_any_depth() {
        let input = br#"{"a":[null,true,-42,18446744073709551615,1.25,"a\nb",{"b":2}]}"#;
        assert_eq!(
            Value::Object(parse_json_object(input).unwrap()),
            serde_json::from_slice::<Value>(input).unwrap()
        );
        for duplicate in [r#"{"x":1,"x":2}"#, r#"{"a":[{"x":1,"\u0078":2}]}"#] {
            assert_eq!(
                parse_json_object(duplicate.as_bytes()).unwrap_err().status,
                StatusCode::BAD_REQUEST
            );
        }
    }

    #[test]
    fn value_budget_is_shared_across_siblings() {
        // Root, two arrays, one scalar in the first, and the remaining values in the second.
        let prefix = format!(r#"{{"a":[0],"b":[{}"#, "0,".repeat(MAX_VALUES - 5));
        assert!(parse_json_object(format!("{prefix}0]}}").as_bytes()).is_ok());
        let excessive = format!("{prefix}0,0]}}");
        assert_eq!(
            parse_json_object(excessive.as_bytes()).unwrap_err().status,
            StatusCode::BAD_REQUEST
        );
    }
}
