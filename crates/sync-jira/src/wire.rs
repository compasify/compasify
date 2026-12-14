use std::fmt;

use integration_sync::Timestamp;
use serde::de::{DeserializeSeed, Deserializer, Error as _, MapAccess, SeqAccess, Visitor};
use serde_json::Value;

use crate::{Failure, Result};

/// Do not let a later key shadow an earlier permission, cursor, id, or custom value.
pub(crate) fn decode(bytes: &[u8], budget: &mut usize) -> Result<Value> {
    let mut de = serde_json::Deserializer::from_slice(bytes);
    let json = Document(budget)
        .deserialize(&mut de)
        .and_then(|v| de.end().map(|_| v))
        .map_err(|_| if *budget == 0 { Failure::Limit } else { Failure::Invalid })?;
    if !json.is_object()
        || ["warningMessages", "errorMessages", "warnings", "errors"]
            .iter()
            .any(|k| {
                json.get(*k).is_some_and(|v| {
                    !matches!(v, Value::Array(a) if a.is_empty()) && !matches!(v, Value::Object(m) if m.is_empty())
                })
            })
    {
        return Err(Failure::Invalid);
    }
    Ok(json)
}

struct Document<'a>(&'a mut usize);

impl<'de> DeserializeSeed<'de> for Document<'_> {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, de: D) -> std::result::Result<Value, D::Error> {
        *self.0 = self.0.checked_sub(1).ok_or_else(|| D::Error::custom("JSON limit"))?;
        de.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Document<'_> {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("bounded JSON")
    }

    fn visit_unit<E>(self) -> std::result::Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_bool<E>(self, v: bool) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_str<E>(self, v: &str) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_u64<E>(self, v: u64) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_i64<E>(self, v: i64) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_f64<E>(self, v: f64) -> std::result::Result<Value, E> {
        Ok(v.into())
    }

    fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> std::result::Result<Value, S::Error> {
        let mut values = Vec::new();
        while let Some(v) = seq.next_element_seed(Document(self.0))? {
            values.push(v);
        }
        Ok(Value::Array(values))
    }

    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> std::result::Result<Value, M::Error> {
        let mut fields = serde_json::Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if fields.contains_key(&key) {
                return Err(M::Error::custom("duplicate key"));
            }
            fields.insert(key, map.next_value_seed(Document(self.0))?);
        }
        Ok(Value::Object(fields))
    }
}

pub(crate) fn numeric(s: &str) -> Result<i64> {
    let n = s.parse::<i64>().map_err(|_| Failure::Invalid)?;
    if n <= 0 || n.to_string() != s {
        return Err(Failure::Invalid);
    }
    Ok(n)
}

pub(crate) fn id(v: &Value) -> Result<i64> {
    if let Some(s) = v.as_str() {
        return numeric(s);
    }
    v.as_i64().filter(|n| *n > 0).ok_or(Failure::Invalid)
}

pub(crate) fn size(v: &Value) -> Result<usize> {
    v.as_u64().and_then(|n| usize::try_from(n).ok()).ok_or(Failure::Invalid)
}

pub(crate) fn text(v: &Value) -> Result<&str> {
    v.as_str()
        .filter(|s| !s.trim().is_empty() && !s.contains('\0') && s.len() <= 65536)
        .ok_or(Failure::Invalid)
}

pub(crate) fn clock(v: &Value) -> Result<Timestamp> {
    let value = text(v)?;
    let time = value.parse::<Timestamp>().map_err(|_| Failure::Invalid)?;
    if time.subsec_nanosecond() % 1000 != 0 || time.as_millisecond() < 0 {
        return Err(Failure::Invalid);
    }
    Ok(time)
}

pub(crate) fn unrestricted(v: &Value) -> Result<()> {
    if !v.is_object()
        || [
            "visibility",
            "security",
            "roleLevel",
            "groupLevel",
            "viewLevel",
            "restriction",
            "restrictions",
        ]
        .iter()
        .any(|k| v.get(*k).is_some_and(|x| !x.is_null()))
        || [
            "private",
            "isPrivate",
            "restricted",
            "isRestricted",
            "internal",
            "hidden",
            "archived",
            "deleted",
        ]
        .iter()
        .any(|k| v.get(*k).is_some_and(|x| x != false))
        || ["jsdPublic", "public", "visible"]
            .iter()
            .any(|k| v.get(*k).is_some_and(|x| x != true))
    {
        return Err(Failure::Denied);
    }
    Ok(())
}
