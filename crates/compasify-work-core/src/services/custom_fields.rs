use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::model::create;
use laravel::time::civil::{Date, DateTime};
use laravel::time::{Timestamp, tz::TimeZone};
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::models::{
    ActivityAction, CustomField, CustomFieldContext, CustomFieldType, FieldScreen, FieldScreenScheme, Issue,
    IssueActivity, OrganizationMember, Project,
};

#[derive(Clone, Debug, Serialize)]
pub struct ResolvedCustomFieldDto {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub field_key: String,
    pub field_type: CustomFieldType,
    pub description: Option<String>,
    pub options: Vec<String>,
    pub formula_config: Value,
    pub is_computed: bool,
    pub is_required: bool,
    pub default_value: Option<Value>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ScreenFieldEntryDto {
    pub field: String,
    pub custom_field_id: Option<u64>,
    pub required: bool,
    pub label: Option<String>,
}

pub struct CustomFieldService;

pub fn is_people_field(field_type: CustomFieldType) -> bool {
    matches!(
        field_type,
        CustomFieldType::UserPicker | CustomFieldType::MultiUserPicker
    )
}

pub fn is_usable_non_people_default(field: &ResolvedCustomFieldDto, value: &Value) -> bool {
    !is_people_field(field.field_type)
        && !value.is_null()
        && normalize_value(field, value.clone(), &HashMap::new()).is_ok_and(|value| !value.is_empty())
}

impl CustomFieldService {
    pub async fn applicable_fields(
        organization_id: u64,
        project_id: u64,
        issue_type_id: u64,
    ) -> laravel::Result<Vec<ResolvedCustomFieldDto>> {
        let fields = CustomField::query()
            .filter(CustomField::organization_id.eq(organization_id))
            .with(CustomField::contexts)
            .order_by(CustomField::id)
            .get()
            .await?;

        let mut resolved = Vec::new();
        for cf in fields {
            if let Some((is_required, default_value)) = match_context(&cf.contexts, project_id, issue_type_id) {
                let options = parse_string_options(&cf.options);
                resolved.push(ResolvedCustomFieldDto {
                    id: cf.id,
                    organization_id,
                    name: cf.name,
                    field_key: cf.field_key,
                    field_type: cf.field_type,
                    description: cf.description,
                    options,
                    formula_config: cf.formula_config,
                    is_computed: cf.is_computed || matches!(cf.field_type, CustomFieldType::Formula | CustomFieldType::Rollup),
                    is_required,
                    default_value,
                });
            }
        }
        Ok(resolved)
    }

    pub async fn resolve_project_screen_fields(
        project: &Project,
        kind: &str,
    ) -> laravel::Result<Vec<ScreenFieldEntryDto>> {
        let Some(scheme_id) = project.field_screen_scheme_id else {
            return Ok(Vec::new());
        };
        let Some(scheme) = FieldScreenScheme::find(scheme_id).await? else {
            return Ok(Vec::new());
        };
        let screen_id = match kind {
            "create" => scheme.create_screen_id,
            "edit" => scheme.edit_screen_id,
            "view" => scheme.view_screen_id,
            _ => None,
        };
        let Some(sid) = screen_id else {
            return Ok(Vec::new());
        };
        Self::load_screen_entries(sid).await
    }

    pub async fn load_screen_entries(screen_id: u64) -> laravel::Result<Vec<ScreenFieldEntryDto>> {
        let Some(screen) = FieldScreen::find(screen_id).await? else {
            return Ok(Vec::new());
        };
        Ok(parse_screen_fields(&screen.fields_config))
    }

    pub fn parse_custom_field_id_from_key(key: &str) -> Option<u64> {
        let trimmed = key.trim();
        if let Some(rest) = trimmed.strip_prefix("cf_") {
            return rest.parse::<u64>().ok();
        }
        if let Some(inner) = trimmed
            .strip_prefix("cf[")
            .or_else(|| trimmed.strip_prefix("CF["))
            .and_then(|s| s.strip_suffix(']'))
        {
            return inner.trim().parse::<u64>().ok();
        }
        None
    }

    pub async fn issue_fields(
        project: &Project,
        issue_type_id: u64,
        screen: &str,
    ) -> laravel::Result<Vec<ResolvedCustomFieldDto>> {
        let mut fields = Self::applicable_fields(project.organization_id, project.id, issue_type_id).await?;
        let screen_fields = Self::resolve_project_screen_fields(project, screen).await?;
        let required_ids: HashSet<u64> = screen_fields
            .iter()
            .filter(|field| field.required)
            .filter_map(|field| {
                field
                    .custom_field_id
                    .or_else(|| Self::parse_custom_field_id_from_key(&field.field))
            })
            .collect();
        for field in &mut fields {
            field.is_required |= required_ids.contains(&field.id);
        }
        Ok(fields)
    }

    /// Normalize & validate incoming custom field map (`{ "cf_1": ..., "cf[1]": ..., "<field_key>": ... }`)
    /// into canonical `HashMap<u64, Value>`.
    pub async fn prepare_create_values(
        organization_id: u64,
        project: &Project,
        issue_type_id: u64,
        raw_values: &Map<String, Value>,
        public_intake: bool,
    ) -> laravel::Result<HashMap<u64, NormalizedCustomValue>> {
        let applicable = Self::issue_fields(project, issue_type_id, "create").await?;

        let org_user_names = if public_intake {
            HashMap::new()
        } else {
            load_org_user_names(organization_id).await?
        };
        let mut prepared = HashMap::new();

        for cf in applicable {
            if public_intake && is_people_field(cf.field_type) {
                if cf.is_required {
                    invalid!(custom_fields => "This issue type is unavailable for public intake.");
                }
                continue;
            }
            let supplied = find_raw_value(raw_values, cf.id, &cf.field_key);
            let effective = supplied.or(cf.default_value.as_ref()).filter(|value| !value.is_null());

            let required = cf.is_required;
            match effective {
                Some(val) => {
                    let norm = normalize_value(&cf, val.clone(), &org_user_names)?;
                    if norm.is_empty() {
                        if required {
                            invalid!(custom_fields => format!("Custom field '{}' is required.", cf.name));
                        }
                    } else {
                        prepared.insert(cf.id, norm);
                    }
                }
                None if required => {
                    invalid!(custom_fields => format!("Custom field '{}' is required.", cf.name));
                }
                None => {}
            }
        }

        Ok(prepared)
    }

    pub async fn prepare_update_values(
        issue: &Issue,
        project: &Project,
        raw_values: &Map<String, Value>,
    ) -> laravel::Result<HashMap<u64, NormalizedCustomValue>> {
        let applicable = Self::issue_fields(project, issue.issue_type_id, "edit").await?;

        let org_user_names = load_org_user_names(issue.organization_id).await?;
        let mut prepared = HashMap::new();

        for cf in applicable {
            if cf.is_computed || matches!(cf.field_type, CustomFieldType::Formula | CustomFieldType::Rollup) {
                continue;
            }
            if let Some(val) = find_raw_value(raw_values, cf.id, &cf.field_key) {
                let required = cf.is_required;
                if val.is_null() {
                    if required {
                        invalid!(custom_fields => format!("Custom field '{}' is required.", cf.name));
                    }
                    prepared.insert(cf.id, NormalizedCustomValue::empty());
                } else {
                    let norm = normalize_value(&cf, val.clone(), &org_user_names)?;
                    if norm.is_empty() && required {
                        invalid!(custom_fields => format!("Custom field '{}' is required.", cf.name));
                    }
                    prepared.insert(cf.id, norm);
                }
            }
        }

        Ok(prepared)
    }

    /// Dual-storage sync: atomically updates `issue_custom_field_values` AND `issues.custom_fields` JSONB
    /// inside an active `db::transaction` (or creates one if called standalone).
    pub async fn sync_values_in_tx(
        issue_id: u64,
        existing_json: &Value,
        updates: &HashMap<u64, NormalizedCustomValue>,
    ) -> laravel::Result<Value> {
        if updates.is_empty() {
            return Ok(existing_json.clone());
        }

        let iid = issue_id as i64;
        let now = laravel::now();
        let mut patch_map = Map::new();
        let mut removed_keys = Vec::new();

        for (&cf_id, norm) in updates {
            let cf_key = format!("cf_{cf_id}");
            let cf_id_i64 = cf_id as i64;

            if norm.is_empty() {
                removed_keys.push(cf_key);
                db::query!(
                    "DELETE FROM issue_custom_field_values
                     WHERE issue_id = {iid} AND custom_field_id = {cf_id_i64}"
                )
                .delete()
                .await?;
            } else {
                patch_map.insert(cf_key, norm.value_json.clone());
                let val_json = norm.value_json.clone();
                let val_text = norm.value_text.clone();
                let val_num = norm.value_number;
                let val_date = norm.value_date;

                db::query!(
                    "INSERT INTO issue_custom_field_values
                        (issue_id, custom_field_id, value_json, value_text, value_number, value_date, created_at, updated_at)
                     VALUES
                        ({iid}, {cf_id_i64}, {val_json}, {val_text}, {val_num}, {val_date}, {now}, {now})
                     ON CONFLICT (issue_id, custom_field_id) DO UPDATE SET
                        value_json = EXCLUDED.value_json,
                        value_text = EXCLUDED.value_text,
                        value_number = EXCLUDED.value_number,
                        value_date = EXCLUDED.value_date,
                        updated_at = EXCLUDED.updated_at"
                )
                .insert()
                .await?;
            }
        }

        #[derive(db::FromRow)]
        struct CustomFieldsRow {
            custom_fields: Value,
        }

        let mut next_json = existing_json.clone();
        if !patch_map.is_empty() {
            let patch_val = Value::Object(patch_map);
            if let Some(row) = db::query!(
                "UPDATE issues
                 SET custom_fields = COALESCE(custom_fields, '{{}}'::jsonb) || {patch_val}, updated_at = {now}
                 WHERE id = {iid}
                 RETURNING custom_fields"
            )
            .update_returning_as::<CustomFieldsRow>()
            .await?
            {
                next_json = row.custom_fields;
            }
        }
        for key in &removed_keys {
            if let Some(row) = db::query!(
                "UPDATE issues
                 SET custom_fields = COALESCE(custom_fields, '{{}}'::jsonb) - {key}, updated_at = {now}
                 WHERE id = {iid}
                 RETURNING custom_fields"
            )
            .update_returning_as::<CustomFieldsRow>()
            .await?
            {
                next_json = row.custom_fields;
            }
        }

        Ok(next_json)
    }

    /// Writes per-custom-field `IssueActivity` rows (`field_name = "cf_<id>"`)
    /// so JQL v2 `WAS` / `WAS NOT` / `CHANGED` history queries work natively on
    /// every custom field alongside standard fields.
    pub async fn record_custom_field_activities_in_tx(
        issue_id: u64,
        actor_id: Option<u64>,
        action: ActivityAction,
        old_json: &Value,
        updates: &HashMap<u64, NormalizedCustomValue>,
    ) -> laravel::Result<()> {
        if updates.is_empty() {
            return Ok(());
        }
        let now = laravel::now();
        let old_map = old_json.as_object();
        let mut cf_ids: Vec<u64> = updates.keys().copied().collect();
        cf_ids.sort_unstable();

        for cf_id in cf_ids {
            let norm = &updates[&cf_id];
            let cf_key = format!("cf_{cf_id}");
            let old_val = old_map.and_then(|m| m.get(&cf_key)).cloned().filter(|v| !v.is_null());
            let new_val = if norm.is_empty() {
                None
            } else {
                Some(norm.value_json.clone())
            };
            if action != ActivityAction::Created && old_val == new_val {
                continue;
            }
            let old_display = old_val.as_ref().and_then(format_cf_display);
            let new_display = norm
                .value_text
                .clone()
                .or_else(|| new_val.as_ref().and_then(format_cf_display));
            create!(IssueActivity {
                issue_id,
                actor_id,
                action,
                field_name: Some(cf_key),
                old_value: if action == ActivityAction::Created { None } else { old_val },
                new_value: new_val,
                old_display: if action == ActivityAction::Created { None } else { old_display },
                new_display,
                created_at: &now,
            })
            .await?;
        }
        Ok(())
    }
}

fn format_cf_display(val: &Value) -> Option<String> {
    match val {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Number(n) => Some(n.to_string()),
        Value::Array(arr) => {
            let parts: Vec<String> = arr.iter().filter_map(format_cf_display).collect();
            if parts.is_empty() { None } else { Some(parts.join(", ")) }
        }
        Value::Object(_) => Some(val.to_string()),
    }
}

#[derive(Clone, Debug)]
pub struct NormalizedCustomValue {
    pub value_json: Value,
    pub value_text: Option<String>,
    pub value_number: Option<f64>,
    pub value_date: Option<Timestamp>,
    pub cleared: bool,
}

impl NormalizedCustomValue {
    pub fn empty() -> Self {
        Self {
            value_json: Value::Null,
            value_text: None,
            value_number: None,
            value_date: None,
            cleared: true,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.cleared
    }
}

fn match_context(
    contexts: &[CustomFieldContext],
    project_id: u64,
    issue_type_id: u64,
) -> Option<(bool, Option<Value>)> {
    if contexts.is_empty() {
        return Some((false, None));
    }

    let mut best: Option<(u8, bool, Option<Value>)> = None;
    for ctx in contexts {
        let proj_ids = parse_u64_list(ctx.project_ids.as_ref());
        let type_ids = parse_u64_list(ctx.issue_type_ids.as_ref());

        let proj_match = proj_ids.is_empty() || proj_ids.contains(&project_id);
        let type_match = type_ids.is_empty() || type_ids.contains(&issue_type_id);
        if !proj_match || !type_match {
            continue;
        }

        let specificity = (!proj_ids.is_empty() as u8) + (!type_ids.is_empty() as u8);
        if best.as_ref().is_none_or(|b| specificity >= b.0) {
            best = Some((specificity, ctx.is_required, ctx.default_value.clone()));
        }
    }

    best.map(|(_, req, def)| (req, def))
}

fn parse_u64_list(val: Option<&Value>) -> Vec<u64> {
    let Some(arr) = val.and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter().filter_map(Value::as_u64).collect()
}

pub fn parse_string_options(val: &Value) -> Vec<String> {
    let Some(arr) = val.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            item.as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        })
        .collect()
}

pub fn parse_screen_fields(val: &Value) -> Vec<ScreenFieldEntryDto> {
    let Some(arr) = val.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let obj = item.as_object()?;
            let cf_id = obj.get("custom_field_id").and_then(Value::as_u64);
            let field = obj
                .get("field")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .or_else(|| cf_id.map(|id| format!("cf_{id}")))?;
            let required = obj.get("required").and_then(Value::as_bool).unwrap_or(false);
            let label = obj.get("label").and_then(Value::as_str).map(str::to_owned);
            Some(ScreenFieldEntryDto {
                field,
                custom_field_id: cf_id,
                required,
                label,
            })
        })
        .collect()
}

fn find_raw_value<'a>(raw: &'a Map<String, Value>, id: u64, field_key: &str) -> Option<&'a Value> {
    let cf_under = format!("cf_{id}");
    let cf_bracket = format!("cf[{id}]");
    raw.get(&cf_under)
        .or_else(|| raw.get(&cf_bracket))
        .or_else(|| raw.get(field_key))
        .or_else(|| raw.get(&id.to_string()))
}

async fn load_org_user_names(organization_id: u64) -> laravel::Result<HashMap<u64, String>> {
    let members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(organization_id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    Ok(members.into_iter().map(|m| (m.user_id, m.user.name.clone())).collect())
}

fn normalize_value(
    cf: &ResolvedCustomFieldDto,
    raw: Value,
    org_users: &HashMap<u64, String>,
) -> laravel::Result<NormalizedCustomValue> {
    match cf.field_type {
        CustomFieldType::ShortText | CustomFieldType::Paragraph => {
            let s = match raw {
                Value::String(s) => s.trim().to_owned(),
                Value::Number(n) => n.to_string(),
                Value::Bool(b) => b.to_string(),
                _ => invalid!(custom_fields => format!("Invalid text value for '{}'.", cf.name)),
            };
            if s.is_empty() {
                return Ok(NormalizedCustomValue::empty());
            }
            Ok(NormalizedCustomValue {
                value_json: Value::String(s.clone()),
                value_text: Some(s),
                value_number: None,
                value_date: None,
                cleared: false,
            })
        }
        CustomFieldType::Url => {
            let s = match raw {
                Value::String(s) => s.trim().to_owned(),
                _ => invalid!(custom_fields => format!("Invalid URL for '{}'.", cf.name)),
            };
            if s.is_empty() {
                return Ok(NormalizedCustomValue::empty());
            }
            if !s.starts_with("http://") && !s.starts_with("https://") {
                invalid!(custom_fields => format!("URL for '{}' must start with http:// or https://.", cf.name));
            }
            Ok(NormalizedCustomValue {
                value_json: Value::String(s.clone()),
                value_text: Some(s),
                value_number: None,
                value_date: None,
                cleared: false,
            })
        }
        CustomFieldType::Number => {
            let num = match raw {
                Value::Number(n) => n.as_f64().ok_or_else(|| laravel::Error::msg("Invalid number"))?,
                Value::String(ref s) => {
                    let trimmed = s.trim();
                    if trimmed.is_empty() {
                        return Ok(NormalizedCustomValue::empty());
                    }
                    match trimmed.parse::<f64>() {
                        Ok(v) if v.is_finite() => v,
                        _ => invalid!(custom_fields => format!("Invalid number for '{}'.", cf.name)),
                    }
                }
                _ => invalid!(custom_fields => format!("Invalid number for '{}'.", cf.name)),
            };
            Ok(NormalizedCustomValue {
                value_json: json!(num),
                value_text: Some(num.to_string()),
                value_number: Some(num),
                value_date: None,
                cleared: false,
            })
        }
        CustomFieldType::Date => {
            let s = match raw {
                Value::String(s) => s.trim().to_owned(),
                _ => invalid!(custom_fields => format!("Invalid date for '{}'.", cf.name)),
            };
            if s.is_empty() {
                return Ok(NormalizedCustomValue::empty());
            }
            let date_part = s.get(..10).unwrap_or(&s);
            let Ok(date) = date_part.parse::<Date>() else {
                invalid!(custom_fields => format!("Invalid YYYY-MM-DD date for '{}'.", cf.name));
            };
            let ts = date
                .at(0, 0, 0, 0)
                .to_zoned_datetime(TimeZone::UTC)
                .map_err(|e| laravel::Error::msg(e.to_string()))?
                .timestamp();
            let normalized = date.to_string();
            Ok(NormalizedCustomValue {
                value_json: Value::String(normalized.clone()),
                value_text: Some(normalized),
                value_number: None,
                value_date: Some(ts),
                cleared: false,
            })
        }
        CustomFieldType::Datetime => {
            let s = match raw {
                Value::String(s) => s.trim().to_owned(),
                _ => invalid!(custom_fields => format!("Invalid datetime for '{}'.", cf.name)),
            };
            if s.is_empty() {
                return Ok(NormalizedCustomValue::empty());
            }
            let ts = if let Ok(ts) = s.parse::<Timestamp>() {
                ts
            } else if let Ok(dt) = s.parse::<DateTime>() {
                dt.to_zoned_datetime(TimeZone::UTC)
                    .map_err(|e| laravel::Error::msg(e.to_string()))?
                    .timestamp()
            } else if let Ok(d) = s.parse::<Date>() {
                d.at(0, 0, 0, 0)
                    .to_zoned_datetime(TimeZone::UTC)
                    .map_err(|e| laravel::Error::msg(e.to_string()))?
                    .timestamp()
            } else {
                invalid!(custom_fields => format!("Invalid datetime for '{}'.", cf.name));
            };
            let iso = ts.to_string();
            Ok(NormalizedCustomValue {
                value_json: Value::String(iso.clone()),
                value_text: Some(iso),
                value_number: None,
                value_date: Some(ts),
                cleared: false,
            })
        }
        CustomFieldType::SingleSelect | CustomFieldType::Radio => {
            let s = match raw {
                Value::String(s) => s.trim().to_owned(),
                _ => invalid!(custom_fields => format!("Invalid option for '{}'.", cf.name)),
            };
            if s.is_empty() {
                return Ok(NormalizedCustomValue::empty());
            }
            if !cf.options.is_empty() && !cf.options.iter().any(|opt| opt == &s) {
                invalid!(custom_fields => format!("Option '{}' is not valid for '{}'.", s, cf.name));
            }
            Ok(NormalizedCustomValue {
                value_json: Value::String(s.clone()),
                value_text: Some(s),
                value_number: None,
                value_date: None,
                cleared: false,
            })
        }
        CustomFieldType::MultiSelect | CustomFieldType::Labels => {
            let items: Vec<String> = match raw {
                Value::Array(arr) => arr
                    .into_iter()
                    .filter_map(|v| v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned))
                    .collect(),
                Value::String(s) => s
                    .split(',')
                    .map(str::trim)
                    .filter(|p| !p.is_empty())
                    .map(str::to_owned)
                    .collect(),
                _ => invalid!(custom_fields => format!("Expected array of values for '{}'.", cf.name)),
            };
            if items.is_empty() {
                return Ok(NormalizedCustomValue::empty());
            }
            if cf.field_type == CustomFieldType::MultiSelect && !cf.options.is_empty() {
                for item in &items {
                    if !cf.options.iter().any(|opt| opt == item) {
                        invalid!(custom_fields => format!("Option '{}' is not valid for '{}'.", item, cf.name));
                    }
                }
            }
            let joined = items.join(", ");
            Ok(NormalizedCustomValue {
                value_json: json!(items),
                value_text: Some(joined),
                value_number: None,
                value_date: None,
                cleared: false,
            })
        }
        CustomFieldType::Checkbox => {
            if let Value::Array(arr) = raw {
                let items: Vec<String> = arr
                    .into_iter()
                    .filter_map(|v| v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned))
                    .collect();
                if items.is_empty() {
                    return Ok(NormalizedCustomValue::empty());
                }
                if !cf.options.is_empty() {
                    for item in &items {
                        if !cf.options.iter().any(|opt| opt == item) {
                            invalid!(custom_fields => format!("Option '{}' is not valid for '{}'.", item, cf.name));
                        }
                    }
                }
                let joined = items.join(", ");
                return Ok(NormalizedCustomValue {
                    value_json: json!(items),
                    value_text: Some(joined),
                    value_number: None,
                    value_date: None,
                    cleared: false,
                });
            }
            let b = match raw {
                Value::Bool(b) => b,
                Value::String(ref s) => match s.trim().to_ascii_lowercase().as_str() {
                    "true" | "1" | "yes" => true,
                    "false" | "0" | "no" => false,
                    "" => return Ok(NormalizedCustomValue::empty()),
                    _ => invalid!(custom_fields => format!("Invalid boolean value for '{}'.", cf.name)),
                },
                _ => invalid!(custom_fields => format!("Invalid checkbox value for '{}'.", cf.name)),
            };
            Ok(NormalizedCustomValue {
                value_json: json!(b),
                value_text: Some(b.to_string()),
                value_number: None,
                value_date: None,
                cleared: false,
            })
        }
        CustomFieldType::UserPicker => {
            let uid = match raw {
                Value::Number(n) => n.as_u64(),
                Value::String(ref s) => {
                    let t = s.trim();
                    if t.is_empty() {
                        return Ok(NormalizedCustomValue::empty());
                    }
                    t.parse::<u64>().ok()
                }
                _ => None,
            };
            let Some(uid) = uid else {
                invalid!(custom_fields => format!("Expected user ID for '{}'.", cf.name));
            };
            let Some(user_name) = org_users.get(&uid) else {
                invalid!(custom_fields => format!("Selected user is not a member of this organization for '{}'.", cf.name));
            };
            Ok(NormalizedCustomValue {
                value_json: json!(uid),
                value_text: Some(user_name.clone()),
                value_number: None,
                value_date: None,
                cleared: false,
            })
        }
        CustomFieldType::MultiUserPicker => {
            let uids: Vec<u64> = match raw {
                Value::Array(arr) => {
                    let mut out = Vec::new();
                    for item in arr {
                        let parsed = item
                            .as_u64()
                            .or_else(|| item.as_str().and_then(|s| s.trim().parse::<u64>().ok()));
                        if let Some(id) = parsed {
                            out.push(id);
                        }
                    }
                    out
                }
                Value::String(s) => s.split(',').filter_map(|p| p.trim().parse::<u64>().ok()).collect(),
                _ => invalid!(custom_fields => format!("Expected list of user IDs for '{}'.", cf.name)),
            };
            if uids.is_empty() {
                return Ok(NormalizedCustomValue::empty());
            }
            let mut names = Vec::with_capacity(uids.len());
            for &uid in &uids {
                let Some(name) = org_users.get(&uid) else {
                    invalid!(custom_fields => format!("User #{uid} is not a member of this organization for '{}'.", cf.name));
                };
                names.push(name.clone());
            }
            Ok(NormalizedCustomValue {
                value_json: json!(uids),
                value_text: Some(names.join(", ")),
                value_number: None,
                value_date: None,
                cleared: false,
            })
        }
        CustomFieldType::Formula | CustomFieldType::Rollup => Ok(NormalizedCustomValue::empty()),
    }
}
