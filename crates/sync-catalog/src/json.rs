//! Decode once with duplicate-name rejection at every nesting level. A
//! last-wins map must not silently replace a scope, cursor or permission.
use crate::{Failure, Result};
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value};
use std::fmt;

pub(super) fn decode(bytes: &[u8]) -> Result<Value> {
    serde_json::from_slice::<Strict>(bytes)
        .map(|v| v.0)
        .map_err(|_| Failure::Invalid)
}

struct Strict(Value);
struct Decoder;
impl<'de> Deserialize<'de> for Strict {
    fn deserialize<D: Deserializer<'de>>(de: D) -> std::result::Result<Self, D::Error> {
        de.deserialize_any(Decoder).map(Strict)
    }
}
impl<'de> Visitor<'de> for Decoder {
    type Value = Value;
    fn expecting(&self, w: &mut fmt::Formatter) -> fmt::Result {
        w.write_str("unambiguous JSON")
    }
    fn visit_unit<E>(self) -> std::result::Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_bool<E>(self, v: bool) -> std::result::Result<Value, E> {
        Ok(Value::Bool(v))
    }
    fn visit_i64<E>(self, v: i64) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_u64<E>(self, v: u64) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_f64<E: de::Error>(self, v: f64) -> std::result::Result<Value, E> {
        Number::from_f64(v)
            .map(Value::Number)
            .ok_or_else(|| E::custom("invalid number"))
    }
    fn visit_str<E>(self, v: &str) -> std::result::Result<Value, E> {
        Ok(Value::String(v.to_owned()))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<Value, A::Error> {
        let mut values = Vec::new();
        while let Some(Strict(v)) = seq.next_element()? {
            values.push(v);
        }
        Ok(Value::Array(values))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Value, A::Error> {
        let mut result = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if result.contains_key(&key) {
                return Err(de::Error::custom("duplicate property"));
            }
            result.insert(key, map.next_value::<Strict>()?.0);
        }
        Ok(Value::Object(result))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ambiguous_or_trailing_json_is_not_evidence() {
        assert_eq!(decode(br#"[{"item":{"n":1,"n":2}}]"#), Err(Failure::Invalid));
        assert_eq!(decode(b"{}{}"), Err(Failure::Invalid));
        assert_eq!(
            decode(br#"[true,false,null,1,-2,0.5,"ok"]"#).unwrap(),
            serde_json::json!([true, false, null, 1, -2, 0.5, "ok"])
        );
    }
}
