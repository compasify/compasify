//! Project field instance IDs bind schema to values. Never identify State
//! from its display name, never infer a field type from a JSON string.
use super::{clock, collect, expect, id};
use crate::{
    Failure, Reader, Result,
    hierarchy::{fields, text},
};
use integration_sync::Field;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Definition {
    prototype: String,
    name: String,
    kind: String,
    project_type: &'static str,
    issue_type: &'static str,
    nullable: bool,
}

type Schema = BTreeMap<String, Definition>;

fn types(kind: &str) -> Result<(&'static str, &'static str)> {
    Ok(match kind {
        "state[1]" => ("StateProjectCustomField", "StateIssueCustomField"),
        "enum[1]" => ("EnumProjectCustomField", "SingleEnumIssueCustomField"),
        "enum[*]" => ("EnumProjectCustomField", "MultiEnumIssueCustomField"),
        "version[1]" => ("VersionProjectCustomField", "SingleVersionIssueCustomField"),
        "version[*]" => ("VersionProjectCustomField", "MultiVersionIssueCustomField"),
        "build[1]" => ("BuildProjectCustomField", "SingleBuildIssueCustomField"),
        "build[*]" => ("BuildProjectCustomField", "MultiBuildIssueCustomField"),
        "ownedField[1]" => ("OwnedProjectCustomField", "SingleOwnedIssueCustomField"),
        "ownedField[*]" => ("OwnedProjectCustomField", "MultiOwnedIssueCustomField"),
        "user[1]" => ("UserProjectCustomField", "SingleUserIssueCustomField"),
        "user[*]" => ("UserProjectCustomField", "MultiUserIssueCustomField"),
        "integer" | "string" | "date and time" => ("SimpleProjectCustomField", "SimpleIssueCustomField"),
        "date" => ("SimpleProjectCustomField", "DateIssueCustomField"),
        _ => return Err(Failure::Unsupported),
    })
}

const SCHEMA: &str = "id,project(id),field(id,name,fieldType(id)),isPublic,condition,canBeEmpty";

pub(super) async fn definitions(reader: &mut Reader<'_>, project: &str, state: &str) -> Result<Schema> {
    let mut schema = Schema::new();
    let mut prototypes = BTreeSet::new();
    for row in collect(
        reader,
        &format!("/api/admin/projects/{project}/customFields"),
        SCHEMA,
        64,
    )
    .await?
    {
        let key = id(&row)?;
        expect(&row["project"], "Project")?;
        if id(&row["project"])? != project || row["isPublic"] != true || row.get("condition") != Some(&Value::Null) {
            return Err(Failure::Permission);
        }
        let field = &row["field"];
        expect(field, "CustomField")?;
        expect(&field["fieldType"], "FieldType")?;
        let prototype = id(field)?;
        let kind = text(&field["fieldType"]["id"])?;
        let (project_type, issue_type) = types(kind)?;
        expect(&row, project_type)?;
        if !prototypes.insert(prototype.to_owned()) || (kind == "state[1]") != (key == state) {
            return Err(Failure::Inconsistent);
        }
        schema.insert(
            key.to_owned(),
            Definition {
                prototype: prototype.to_owned(),
                name: text(&field["name"])?.to_owned(),
                kind: kind.to_owned(),
                project_type,
                issue_type,
                nullable: row["canBeEmpty"].as_bool().ok_or(Failure::Invalid)?,
            },
        );
    }
    if !schema.contains_key(state) {
        return Err(Failure::Permission);
    }
    Ok(schema)
}

pub(super) fn metadata(schema: &Schema) -> Field {
    Field::Object(
        schema
            .iter()
            .map(|(id, f)| {
                (
                    id.clone(),
                    Field::Object(fields([
                        ("prototype", Field::Text(f.prototype.clone())),
                        ("name", Field::Text(f.name.clone())),
                        ("type", Field::Text(f.kind.clone())),
                        ("nullable", Field::Bool(f.nullable)),
                    ])),
                )
            })
            .collect(),
    )
}

fn scalar(kind: &str, v: &Value, users: &BTreeSet<String>) -> Result<Field> {
    let item = match kind {
        "integer" => return Ok(Field::Integer(v.as_i64().ok_or(Failure::Invalid)?)),
        "string" => return Ok(Field::Text(text(v)?.to_owned())),
        "date" | "date and time" => return Ok(Field::Time(clock(v)?)),
        "state[1]" => "StateBundleElement",
        "enum[1]" | "enum[*]" => "EnumBundleElement",
        "build[1]" | "build[*]" => "BuildBundleElement",
        "version[1]" | "version[*]" => "VersionBundleElement",
        "ownedField[1]" | "ownedField[*]" => "OwnedBundleElement",
        "user[1]" | "user[*]" => "User",
        _ => return Err(Failure::Unsupported),
    };
    expect(v, item)?;
    let key = id(v)?;
    if item == "User" && !users.contains(key) {
        return Err(Failure::Permission);
    }
    Ok(Field::Text(key.to_owned()))
}

impl Definition {
    fn parse(&self, v: &Value, users: &BTreeSet<String>) -> Result<Field> {
        if v.is_null() && self.nullable {
            return Ok(Field::Null);
        }
        if !self.kind.ends_with("[*]") {
            return scalar(&self.kind, v, users);
        }
        let items = v.as_array().ok_or(Failure::Invalid)?;
        if items.len() > 128 {
            return Err(Failure::Limit);
        }
        if items.is_empty() && !self.nullable {
            return Err(Failure::Inconsistent);
        }
        let mut set = BTreeSet::new();
        for value in items {
            if !set.insert(scalar(&self.kind, value, users)?) {
                return Err(Failure::Inconsistent);
            }
        }
        Ok(Field::Set(set))
    }
}

pub(super) async fn values(
    reader: &mut Reader<'_>,
    issue: &str,
    schema: &Schema,
    users: &BTreeSet<String>,
    state: &str,
) -> Result<(String, Field)> {
    let path = format!("/api/issues/{issue}/customFields");
    let mut values = BTreeMap::new();
    for row in collect(reader, &path, "id,projectCustomField(id,isPublic),value(id)", 64).await? {
        let key = id(&row)?;
        let definition = schema.get(key).ok_or(Failure::Permission)?;
        expect(&row, definition.issue_type)?;
        let reference = &row["projectCustomField"];
        expect(reference, definition.project_type)?;
        if id(reference)? != key || reference["isPublic"] != true {
            return Err(Failure::Permission);
        }
        values.insert(
            key.to_owned(),
            definition.parse(row.get("value").ok_or(Failure::Invalid)?, users)?,
        );
    }
    if values.len() != schema.len() {
        return Err(Failure::Permission);
    }
    let Some(Field::Text(status)) = values.get(state) else {
        return Err(Failure::Invalid);
    };
    Ok((status.clone(), Field::Object(values)))
}
