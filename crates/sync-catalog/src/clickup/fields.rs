//! Definitions and values are joined by field UUID, never names or array positions.
use std::collections::{BTreeMap, BTreeSet};

use integration_sync::{Field, Key};
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use uuid::Uuid;

use crate::columns::{Graph, name, text};
use crate::{Failure, Result};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Fields {
    fields: Vec<Custom>,
}

#[derive(Deserialize)]
pub(super) struct Custom {
    id: String,
    name: String,
    r#type: String,
    type_config: Config,
    // Field-level access is independent of the space, list and task ACL.
    // Reject explicit restrictions on either copy of the definition.
    #[serde(default)]
    private: bool,
    #[serde(default, alias = "isPrivate")]
    is_private: bool,
    #[serde(default, alias = "hideFromGuests")]
    hide_from_guests: bool,
    #[serde(default, deserialize_with = "present")]
    permissions: Option<Value>,
    #[serde(default)]
    applied_objects: Vec<Value>,
    #[serde(default, deserialize_with = "present")]
    value: Option<Value>,
}

fn present<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Option<Value>, D::Error> {
    Value::deserialize(d).map(Some)
}

#[derive(Deserialize)]
struct Config {
    #[serde(default)]
    options: Vec<Choice>,
}
#[derive(Deserialize)]
struct Choice {
    id: String,
    name: String,
    orderindex: u32,
}

#[derive(Eq, PartialEq)]
struct Definition {
    name: String,
    kind: String,
    choices: BTreeMap<u32, (String, String)>,
}

fn valid_uuid(value: &str) -> bool {
    Uuid::parse_str(value).is_ok_and(|u| !u.is_nil() && u.to_string() == value)
}

impl Custom {
    fn definition(&self) -> Result<Definition> {
        if self.private || self.is_private || self.hide_from_guests || self.permissions.is_some() {
            return Err(Failure::Permission);
        }
        if !self.applied_objects.is_empty()
            || !valid_uuid(&self.id)
            || !matches!(self.r#type.as_str(), "short_text" | "number" | "checkbox" | "drop_down")
        {
            return Err(Failure::Unsupported);
        }
        let mut choices = BTreeMap::new();
        let mut ids = BTreeSet::new();
        let options = &self.type_config.options;
        if options.len() > 100 || (self.r#type == "drop_down") == options.is_empty() {
            return Err(Failure::Invalid);
        }
        for option in options {
            if !valid_uuid(&option.id)
                || !ids.insert(&option.id)
                || option.orderindex as usize >= options.len()
                || choices
                    .insert(option.orderindex, (option.id.clone(), option.name.clone()))
                    .is_some()
            {
                return Err(Failure::Inconsistent);
            }
        }
        Ok(Definition {
            name: self.name.clone(),
            kind: self.r#type.clone(),
            choices,
        })
    }
}

impl Definition {
    fn decode(&self, value: &Value) -> Result<Field> {
        if value.is_null() {
            return Ok(Field::Null);
        }
        match (self.kind.as_str(), value) {
            ("short_text", Value::String(s)) => text(s),
            ("checkbox", Value::Bool(b)) => Ok(Field::Bool(*b)),
            ("number", Value::Number(n)) => n.as_i64().map(Field::Integer).ok_or(Failure::Unsupported),
            ("number", Value::String(s)) => s
                .parse::<i64>()
                .ok()
                .filter(|n| n.to_string() == *s)
                .map(Field::Integer)
                .ok_or(Failure::Unsupported),
            ("drop_down", Value::Number(n)) => {
                let order = n.as_u64().and_then(|v| u32::try_from(v).ok()).ok_or(Failure::Invalid)?;
                let (id, _) = self.choices.get(&order).ok_or(Failure::Inconsistent)?;
                Ok(Field::Text(id.clone()))
            }
            _ => Err(Failure::Unsupported),
        }
    }
}

pub(super) struct Definitions(BTreeMap<String, Definition>);

impl Fields {
    pub(super) fn register(self, graph: &mut Graph, list: &Key) -> Result<Definitions> {
        if self.fields.len() > 64 {
            return Err(Failure::Limit);
        }
        let mut definitions = BTreeMap::new();
        for field in self.fields {
            let definition = field.definition()?;
            if field.value.is_some() {
                return Err(Failure::Invalid);
            }
            let key = Key::global("custom_field", &field.id);
            let mut labels = BTreeMap::new();
            for (id, label) in definition.choices.values() {
                labels.insert(id.clone(), name(label)?);
            }
            graph.add(
                &key,
                None,
                [
                    ("name", name(&field.name)?),
                    ("type", Field::Text(field.r#type)),
                    ("choices", Field::Object(labels)),
                ],
            )?;
            graph.link(&key, "list", list)?;
            definitions.insert(field.id, definition);
        }
        Ok(Definitions(definitions))
    }
}

impl Definitions {
    pub(super) fn values(&self, graph: &mut Graph, task: &Key, fields: &[Custom]) -> Result<Field> {
        if fields.len() != self.0.len() {
            return Err(Failure::Inconsistent);
        }
        let mut result = BTreeMap::new();
        for field in fields {
            let expected = self.0.get(&field.id).ok_or(Failure::Inconsistent)?;
            if field.definition()? != *expected {
                return Err(Failure::Inconsistent);
            }
            // The edge records applicability even when ClickUp omits the value.
            graph.link(task, "custom_field", &Key::global("custom_field", &field.id))?;
            if let Some(value) = field.value.as_ref() {
                result.insert(field.id.clone(), expected.decode(value)?);
            }
        }
        Ok(Field::Object(result))
    }
}
