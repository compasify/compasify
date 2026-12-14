//! Preserve source configuration and lexical values independently of the
//! destination's search projection (notably f64 and normalized dates).
use super::{BTreeMap, BTreeSet, Date, Failure, Manifest, Result, Value, require, unique, valid_label};
use serde::{Deserialize, Serialize};

const ALL: [&str; 13] = [
    "string",
    "text",
    "link",
    "int",
    "float",
    "date",
    "list",
    "bool",
    "enumeration",
    "user",
    "version",
    "attachment",
    "progressbar",
];

/// Core format registry verified against Redmine's field_format.rb for these
/// branches. A plugin or unknown branch needs explicit fixtures before use.
pub fn formats(version: &str) -> Result<&'static [&'static str]> {
    let parts = version.split('.').collect::<Vec<_>>();
    require(parts.len() == 3 && parts[2].parse::<u32>().is_ok())?;
    match (parts[0], parts[1]) {
        ("6", "0") => Ok(&ALL[..12]),
        ("6", "1") | ("7", "0") => Ok(&ALL),
        _ => Err(Failure::Configuration),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Definition {
    pub id: i64,
    pub name: String,
    pub customized_type: String,
    pub field_format: String,
    pub visible: bool,
    pub multiple: bool,
    pub is_required: bool,
    #[serde(flatten)]
    pub config: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FieldValue {
    pub id: i64,
    pub value: Value,
}

fn scalar(v: &Value) -> Result<String> {
    match v {
        Value::String(s) => Ok(s.clone()),
        Value::Bool(_) | Value::Number(_) => Ok(v.to_string()),
        _ => Err(Failure::InvalidResponse),
    }
}

impl Definition {
    pub fn options(&self) -> Result<Vec<String>> {
        if !matches!(self.field_format.as_str(), "enumeration" | "list") {
            return Ok(vec![]);
        }
        let values = self
            .config
            .get("possible_values")
            .and_then(Value::as_array)
            .ok_or(Failure::InvalidResponse)?;
        let mut seen = BTreeSet::new();
        let mut result = vec![];
        for option in values {
            let raw = option.get("value").unwrap_or(option);
            let text = scalar(raw)?;
            require(!text.trim().is_empty() && seen.insert(text.clone()))?;
            if self.field_format == "enumeration" {
                require(text.parse::<i64>().is_ok_and(|v| v > 0))?;
            }
            result.push(text);
        }
        require(!result.is_empty())?;
        Ok(result)
    }

    pub fn native_type(&self) -> Result<&'static str> {
        Ok(match (self.field_format.as_str(), self.multiple) {
            ("list" | "enumeration", false) => "single_select",
            ("list" | "enumeration" | "version", true) => "multi_select",
            ("user", true) => "multi_user_picker",
            ("user", false) => "user_picker",
            ("string" | "version" | "attachment", false) => "short_text",
            ("text", false) => "paragraph",
            ("int" | "float" | "progressbar", false) => "number",
            ("link", false) => "url",
            ("bool", false) => "checkbox",
            ("date", false) => "date",
            _ => return Err(Failure::Configuration),
        })
    }

    fn check(&self, value: &Value, issue: i64, project: i64, refs: &Refs<'_>) -> Result<()> {
        if value.is_null() || value == "" {
            return require(!self.is_required);
        }
        let list = if self.multiple {
            value.as_array().ok_or(Failure::InvalidResponse)?.as_slice()
        } else {
            std::slice::from_ref(value)
        };
        require(!self.is_required || !list.is_empty())?;
        let mut seen = BTreeSet::new();
        for raw in list {
            let text = scalar(raw)?;
            let n = text.parse::<i64>().ok();
            require(!text.contains('\0') && !text.trim().is_empty() && seen.insert(text.clone()))?;
            let valid = match self.field_format.as_str() {
                "string" | "text" => raw.is_string(),
                "link" => url::Url::parse(&text).is_ok_and(|u| {
                    matches!(u.scheme(), "http" | "https")
                        && u.has_host()
                        && u.username().is_empty()
                        && u.password().is_none()
                }),
                "int" => n.is_some(),
                "float" => text.parse::<f64>().is_ok_and(f64::is_finite),
                "date" => text.parse::<Date>().is_ok_and(|d| d.to_string() == text),
                "bool" => matches!(text.as_str(), "1" | "0" | "false" | "true"),
                "progressbar" => n.is_some_and(|v| (0..=100).contains(&v)),
                "list" | "enumeration" => self.options()?.contains(&text),
                "user" => n.is_some_and(|v| refs.users.contains(&v)),
                "version" => n.is_some_and(|v| refs.versions.get(&v) == Some(&project)),
                "attachment" => n.is_some_and(|v| refs.files.get(&v) == Some(&issue)),
                _ => false,
            };
            require(valid)?;
        }
        Ok(())
    }
}

struct Refs<'a> {
    users: &'a BTreeSet<i64>,
    versions: &'a BTreeMap<i64, i64>,
    files: &'a BTreeMap<i64, i64>,
}

pub(super) fn validate(
    manifest: &Manifest,
    users: &BTreeSet<i64>,
    versions: &BTreeMap<i64, i64>,
    files: &BTreeMap<i64, i64>,
) -> Result<()> {
    let catalog = formats(&manifest.version)?;
    require(
        catalog.len() == manifest.formats.len()
            && catalog.iter().all(|s| manifest.formats.iter().any(|name| name == s)),
    )?;
    unique(manifest.definitions.iter().map(|d| d.id))?;
    let mut defs = BTreeMap::new();
    for d in &manifest.definitions {
        require(catalog.contains(&d.field_format.as_str()) && valid_label(&d.name) && d.customized_type == "issue")?;
        // Hidden, role-specific and context-limited fields must not silently
        // become project-wide visible fields on the receiving service.
        if !d.visible
            || [
                "roles",
                "role_ids",
                "project_ids",
                "projects",
                "trackers",
                "tracker_ids",
            ]
            .iter()
            .any(|k| {
                d.config
                    .get(*k)
                    .is_some_and(|value| !value.as_array().is_some_and(Vec::is_empty))
            })
        {
            return Err(Failure::Denied);
        }
        d.native_type()?;
        d.options()?;
        defs.insert(d.id, d);
    }
    let refs = Refs { users, versions, files };
    for issue in &manifest.issues {
        let present = unique(issue.custom_fields.iter().map(|v| v.id))?;
        require(defs.values().all(|d| !d.is_required || present.contains(&d.id)))?;
        for v in &issue.custom_fields {
            defs.get(&v.id)
                .ok_or(Failure::InvalidResponse)?
                .check(&v.value, issue.id, issue.project_id, &refs)?;
        }
    }
    Ok(())
}
