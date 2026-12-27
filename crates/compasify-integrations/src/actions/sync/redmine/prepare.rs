//! Creates what imported issues refer to before the first issue is written: custom
//! fields, restricted security levels, project parents and source names.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use compasify_core::models::{GranteeType, PermissionSchemeGrant, ProjectPermission};
use compasify_work_core::services::project_hierarchy::validate_parent_project;
use laravel::model::create;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::{db, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sync_redmine::graph::Definition;
use sync_redmine::staged::{NamedId, StagedAttachment, StagedIssue};

use super::import::{authorize_mapping, ensure_historical_author, load_staged_ids, truncate_chars};
use super::report::Report;
use super::runs::{Next, Run};
use super::{live_client, lock};
use crate::actions::importer::ensure_project_allows_issue_type;
use crate::models::{
    Component, IssueSecurityLevel, IssueSecurityLevelMember, IssueSecurityScheme, Project, SecurityMemberType, Version,
    VersionStatus,
};
use crate::services::custom_fields::NormalizedCustomValue;

/// Where the values of one source custom field are stored.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(super) struct Field {
    pub id: i64,
    pub kind: String,
    /// Readable text for values that the source stores as numeric references.
    pub labels: BTreeMap<String, String>,
    pub is_file: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(super) struct SourceVersion {
    pub description: Option<String>,
    pub closed: bool,
    pub due_date: Option<Date>,
    pub updated_on: Option<Timestamp>,
}

/// Custom fields as they are used by the approved issues.
struct UsedField {
    name: String,
    values: BTreeSet<String>,
    many: bool,
}

type Names = BTreeMap<String, BTreeMap<i64, String>>;

pub(super) async fn setup(run: &mut Run) -> laravel::Result<Next> {
    let (issues, client) = db::transaction(async |_| {
        let conn = lock(run.actor, run.connection).await?;
        let issues = load_staged_ids(&conn, &run.ids).await?;
        let wanted = issues
            .iter()
            .any(|issue| !issue.custom_fields.is_empty() || issue.fixed_version.is_some());
        let client = if wanted {
            Some(live_client(run.actor, run.connection).await?)
        } else {
            None
        };
        Ok((issues, client))
    })
    .await?;

    let mut used: BTreeMap<i64, UsedField> = BTreeMap::new();
    for field in issues.iter().flat_map(|issue| &issue.custom_fields) {
        let entry = used.entry(field.id).or_insert_with(|| UsedField {
            name: field.name.clone(),
            values: BTreeSet::new(),
            many: false,
        });
        entry.many |= field.values.len() > 1;
        entry.values.extend(field.values.iter().cloned());
    }
    let mut definitions: HashMap<i64, Definition> = HashMap::new();
    let mut names = source_names(&issues);
    if let Some(client) = &client {
        if !used.is_empty() {
            match client.issue_fields().await {
                Ok(rows) => definitions = rows.into_iter().map(|row| (row.id, row)).collect(),
                Err(error) => run.report.warn(0, "field_definitions_unavailable", "", error.code()),
            }
        }
        let releases: BTreeSet<i64> = issues
            .iter()
            .filter(|issue| issue.fixed_version.is_some())
            .map(|issue| issue.project_id)
            .collect();
        for project in releases {
            match client.versions(project).await {
                Ok(rows) => {
                    for row in rows {
                        names.entry("version".to_owned()).or_default().insert(row.id, row.name);
                        run.memo.versions.insert(
                            row.id,
                            SourceVersion {
                                description: row.description,
                                closed: row.closed,
                                due_date: row.due_date,
                                updated_on: row.updated_on,
                            },
                        );
                    }
                }
                Err(error) => run
                    .report
                    .warn(project, "version_details_unavailable", "", error.code()),
            }
        }
    }

    db::transaction(async |_| {
        let conn = lock(run.actor, run.connection).await?;
        let mut targets = authorize_mapping(run.actor, run.connection, &run.mapping, true).await?;
        allow_issue_types(run, &issues, &mut targets).await?;
        remember_people(run, &issues).await?;

        let discovery = conn.discovery()?;
        nest_projects(run, &discovery.projects, &targets).await?;

        let private: BTreeSet<i64> = issues
            .iter()
            .filter(|issue| issue.is_private)
            .filter_map(|issue| run.mapping.projects.get(&issue.project_id).copied())
            .collect();
        for target in private {
            if let Some(project) = targets.get(&target)
                && let Some(level) = ensure_private_level(project).await?
            {
                run.memo.private_levels.insert(target, level);
            }
        }

        let target_ids: Vec<i64> = targets.keys().copied().collect();
        for (source, usage) in &used {
            let definition = definitions.get(source);
            if definition.is_some_and(|d| !d.visible) {
                // Redmine shows this field only to some roles. A normal field would reveal it.
                run.report.warn(0, "hidden_fields_skipped", usage.name.clone(), "");
                continue;
            }
            names
                .entry("field".to_owned())
                .or_default()
                .insert(*source, usage.name.clone());
            let shape = field_shape(usage, definition, &names);
            let field = ensure_field(run, *source, usage, shape, &target_ids).await?;
            run.memo.fields.insert(*source, field);
        }
        run.memo.names.clone_from(&names);
        run.enter("issues");
        run.save().await
    })
    .await?;
    Ok(Next::More)
}

fn source_names(issues: &[StagedIssue]) -> Names {
    let mut names = Names::new();
    let mut remember = |kind: &str, named: &NamedId| {
        names
            .entry(kind.to_owned())
            .or_default()
            .entry(named.id)
            .or_insert_with(|| named.name.clone());
    };
    for issue in issues {
        remember("tracker", &issue.tracker);
        remember("status", &issue.status);
        remember("priority", &issue.priority);
        for person in people(issue) {
            remember("user", person);
        }
        if let Some(version) = &issue.fixed_version {
            remember("version", version);
        }
        if let Some(category) = &issue.category {
            remember("category", category);
        }
    }
    names
}

fn people(issue: &StagedIssue) -> Vec<&NamedId> {
    issue
        .author
        .iter()
        .chain(&issue.assigned_to)
        .chain(issue.journals.iter().filter_map(|journal| journal.author.as_ref()))
        .chain(issue.attachments.iter().filter_map(|file| file.author.as_ref()))
        .collect()
}

async fn remember_people(run: &Run, issues: &[StagedIssue]) -> laravel::Result<()> {
    let mut cache = HashMap::new();
    for person in issues.iter().flat_map(people) {
        ensure_historical_author(
            run.actor.org,
            run.connection,
            &person.id.to_string(),
            &person.name,
            run.mapping.users.get(&person.id).copied(),
            &mut cache,
        )
        .await?;
    }
    Ok(())
}

async fn allow_issue_types(
    run: &Run,
    issues: &[StagedIssue],
    targets: &mut HashMap<i64, Project>,
) -> laravel::Result<()> {
    let mut cache: HashMap<String, Project> = targets.values().map(|p| (p.key.clone(), p.clone())).collect();
    let needed: BTreeSet<(i64, i64)> = issues
        .iter()
        .filter_map(|issue| {
            Some((
                *run.mapping.projects.get(&issue.project_id)?,
                *run.mapping.trackers.get(&issue.tracker.id)?,
            ))
        })
        .collect();
    for (target, kind) in needed {
        if let Some(project) = targets.get(&target).cloned() {
            let updated = ensure_project_allows_issue_type(project, kind as u64, &mut cache).await?;
            targets.insert(target, updated);
        }
    }
    Ok(())
}

/// Repeats the source tree for targets that have no parent yet. When a parent was not
/// imported, the closest imported ancestor takes its place.
async fn nest_projects(
    run: &mut Run,
    source: &[sync_redmine::Project],
    targets: &HashMap<i64, Project>,
) -> laravel::Result<()> {
    let parents: BTreeMap<i64, i64> = source
        .iter()
        .filter_map(|project| Some((project.id, project.parent_id?)))
        .collect();
    for (child, target) in run.source_projects() {
        let Some(parent) = imported_ancestor(child, &parents, &run.mapping.projects) else {
            continue;
        };
        if parent == target || targets.get(&target).is_none_or(|p| p.parent_project_id.is_some()) {
            continue;
        }
        let organization = run.actor.org as u64;
        if validate_parent_project(organization, Some(target as u64), parent as u64)
            .await
            .is_err()
        {
            run.report.warn(child, "project_parents_skipped", "", "");
            continue;
        }
        let nested = db::query!(
            "UPDATE projects SET parent_project_id={parent} WHERE id={target} AND parent_project_id IS NULL"
        )
        .update()
        .await?;
        run.report.add(child, "projects_nested", nested as usize);
    }
    Ok(())
}

fn imported_ancestor(child: i64, parents: &BTreeMap<i64, i64>, mapping: &BTreeMap<i64, i64>) -> Option<i64> {
    let mut seen = BTreeSet::from([child]);
    let mut current = child;
    while let Some(&parent) = parents.get(&current) {
        if !seen.insert(parent) {
            return None;
        }
        if let Some(&target) = mapping.get(&parent) {
            return Some(target);
        }
        current = parent;
    }
    None
}

/// Finds or creates the level that only project administrators, the reporter and the
/// assignee can see. Returns `None` when that cannot be guaranteed.
async fn ensure_private_level(project: &Project) -> laravel::Result<Option<i64>> {
    let grants = PermissionSchemeGrant::query()
        .filter(
            PermissionSchemeGrant::permission_scheme_id.eq(project.permission_scheme_id)
                & PermissionSchemeGrant::permission.eq(ProjectPermission::AdministerProjects),
        )
        .get()
        .await?;
    let mut allowed: Vec<(SecurityMemberType, Option<u64>)> = vec![
        (SecurityMemberType::Reporter, None),
        (SecurityMemberType::Assignee, None),
    ];
    for grant in grants {
        let member = match (grant.grantee_type, grant.grantee_id) {
            // Everyone administers this project, so no level would keep the issue private.
            (GranteeType::AnyLoggedIn, _) => return Ok(None),
            (GranteeType::User, Some(id)) => (SecurityMemberType::User, Some(id)),
            (GranteeType::Group, Some(id)) => (SecurityMemberType::Group, Some(id)),
            (GranteeType::ProjectRole, Some(id)) => (SecurityMemberType::ProjectRole, Some(id)),
            (GranteeType::ProjectLead, _) => (SecurityMemberType::ProjectLead, None),
            _ => continue,
        };
        if !allowed.contains(&member) {
            allowed.push(member);
        }
    }

    let project_id = project.id as i64;
    let current = db::query!("SELECT issue_security_scheme_id FROM projects WHERE id={project_id} FOR UPDATE")
        .scalar::<Option<i64>>()
        .await?
        .flatten();
    let scheme_id = match current {
        Some(id) => id as u64,
        None => {
            let name = truncate_chars(&format!("{} issue security", project.key), 255);
            let scheme = create!(IssueSecurityScheme {
                organization_id: project.organization_id,
                name: &name,
                description: Some("Created by the Redmine import to protect private issues."),
            })
            .await?;
            let id = scheme.id as i64;
            db::query!("UPDATE projects SET issue_security_scheme_id={id} WHERE id={project_id}")
                .update()
                .await?;
            scheme.id
        }
    };

    let name = format!("Redmine private ({})", project.key);
    let level = IssueSecurityLevel::first_where(
        IssueSecurityLevel::issue_security_scheme_id.eq(scheme_id) & IssueSecurityLevel::name.eq(&name),
    )
    .await?;
    let level = match level {
        Some(level) => level,
        None => {
            create!(IssueSecurityLevel {
                issue_security_scheme_id: scheme_id,
                name: &name,
                description: Some("Project administrators, the reporter and the assignee."),
                is_default: false,
            })
            .await?
        }
    };
    let members = IssueSecurityLevelMember::query()
        .filter(IssueSecurityLevelMember::issue_security_level_id.eq(level.id))
        .get()
        .await?;
    if members.is_empty() {
        for (member_type, member_id) in allowed {
            create!(IssueSecurityLevelMember {
                issue_security_level_id: level.id,
                member_type,
                member_id,
            })
            .await?;
        }
    } else if members
        .iter()
        .any(|member| !allowed.contains(&(member.member_type, member.member_id)))
    {
        // Somebody opened the level to more people since the last import.
        return Ok(None);
    }
    Ok(Some(level.id as i64))
}

#[derive(Default)]
struct Shape {
    kind: &'static str,
    options: Vec<String>,
    labels: BTreeMap<String, String>,
    is_file: bool,
}

fn field_shape(usage: &UsedField, definition: Option<&Definition>, names: &Names) -> Shape {
    let text = Shape {
        kind: "short_text",
        ..Default::default()
    };
    let Some(definition) = definition else {
        return text;
    };
    let named = |kind: &str| {
        usage
            .values
            .iter()
            .filter_map(|value| {
                let id = value.parse::<i64>().ok()?;
                let name = names.get(kind).and_then(|known| known.get(&id)).cloned();
                Some((value.clone(), name.unwrap_or_else(|| format!("#{id}"))))
            })
            .collect::<BTreeMap<_, _>>()
    };
    match definition.field_format.as_str() {
        "user" => Shape {
            labels: named("user"),
            ..text
        },
        "version" => Shape {
            labels: named("version"),
            ..text
        },
        "attachment" => Shape { is_file: true, ..text },
        "list" | "enumeration" => choice_shape(usage, definition),
        _ => Shape {
            kind: definition
                .native_type()
                .ok()
                .filter(|_| !usage.many)
                .unwrap_or("short_text"),
            ..text
        },
    }
}

fn choice_shape(usage: &UsedField, definition: &Definition) -> Shape {
    let mut labels = BTreeMap::new();
    let mut options: Vec<String> = Vec::new();
    let mut offer = |option: &str| {
        let option = option.trim().to_owned();
        if !option.is_empty() && !options.contains(&option) {
            options.push(option);
        }
    };
    let configured = definition.config.get("possible_values").and_then(Value::as_array);
    for option in configured.into_iter().flatten() {
        let raw = option.get("value").unwrap_or(option);
        let value = raw.as_str().map_or_else(|| raw.to_string(), str::to_owned);
        let label = option.get("label").and_then(Value::as_str).unwrap_or(&value).to_owned();
        offer(&label);
        labels.insert(value, label);
    }
    // Values removed from the list can still be present on old issues.
    for value in &usage.values {
        offer(labels.get(value).unwrap_or(value));
    }
    Shape {
        kind: if definition.multiple || usage.many {
            "multi_select"
        } else {
            "single_select"
        },
        options,
        labels,
        is_file: false,
    }
}

/// Reuses the field created by an earlier import of the same connection.
async fn ensure_field(
    run: &Run,
    source: i64,
    usage: &UsedField,
    shape: Shape,
    targets: &[i64],
) -> laravel::Result<Field> {
    #[derive(db::FromRow)]
    struct Existing {
        id: i64,
        kind: String,
        options: Value,
    }
    let org = run.actor.org;
    let connection = run.connection;
    let key = format!("redmine_{connection}_{source}");
    let name = truncate_chars(&usage.name, 255);
    let kind = shape.kind;
    let options = json!(shape.options);
    let projects = json!(targets);
    let created = db::query!(
        "INSERT INTO custom_fields(organization_id,name,field_key,field_type,options,created_at,updated_at)
         VALUES({org},{name},{key},{kind},{options},clock_timestamp(),clock_timestamp()) ON CONFLICT DO NOTHING
         RETURNING id"
    )
    .scalar::<i64>()
    .await?;
    let (id, kind) = if let Some(id) = created {
        db::query!(
            "INSERT INTO custom_field_contexts(custom_field_id,project_ids,is_required,created_at,updated_at)
             VALUES({id},{projects},false,clock_timestamp(),clock_timestamp())"
        )
        .statement()
        .await?;
        (id, kind.to_owned())
    } else {
        let existing = db::query!(
            "SELECT id,field_type::text AS kind,COALESCE(options,'[]'::jsonb) AS options FROM custom_fields
             WHERE organization_id={org} AND field_key={key} FOR UPDATE"
        )
        .select_one_as::<Existing>()
        .await?
        .or_abort(409)?;
        let id = existing.id;
        let mut known: Vec<String> = serde_json::from_value(existing.options).unwrap_or_default();
        let before = known.len();
        if existing.kind.ends_with("_select") {
            for option in shape.options {
                if !known.contains(&option) {
                    known.push(option);
                }
            }
        }
        if known.len() != before {
            let options = json!(known);
            db::query!("UPDATE custom_fields SET options={options},updated_at=clock_timestamp() WHERE id={id}")
                .update()
                .await?;
        }
        db::query!(
            "UPDATE custom_field_contexts SET project_ids=(
                SELECT jsonb_agg(DISTINCT merged.value) FROM (
                    SELECT jsonb_array_elements(project_ids) AS value
                    UNION SELECT jsonb_array_elements({projects}::jsonb)
                ) merged),updated_at=clock_timestamp()
             WHERE id=(SELECT min(id) FROM custom_field_contexts WHERE custom_field_id={id})
               AND jsonb_typeof(project_ids)='array' AND jsonb_array_length(project_ids)>0
               AND NOT project_ids @> {projects}::jsonb"
        )
        .update()
        .await?;
        (id, existing.kind)
    };
    Ok(Field {
        id,
        kind,
        labels: shape.labels,
        is_file: shape.is_file,
    })
}

/// Converts source text to a stored value, or `None` when it does not fit the field.
pub(super) fn field_value(
    field: &Field,
    values: &[String],
    files: &[StagedAttachment],
) -> Option<NormalizedCustomValue> {
    let readable: Vec<String> = values
        .iter()
        .map(|value| {
            if field.is_file {
                return files
                    .iter()
                    .find(|file| file.id.to_string() == *value)
                    .map_or_else(|| format!("#{value}"), |file| file.filename.clone());
            }
            field.labels.get(value).unwrap_or(value).trim().to_owned()
        })
        .collect();
    let joined = readable.join(", ");
    let mut stored = NormalizedCustomValue {
        value_json: json!(joined),
        value_text: Some(joined.clone()),
        value_number: None,
        value_date: None,
        cleared: false,
    };
    match field.kind.as_str() {
        "short_text" | "paragraph" => {}
        "single_select" if readable.len() == 1 => {}
        "url" if joined.starts_with("http://") || joined.starts_with("https://") => {}
        "multi_select" => stored.value_json = json!(readable),
        "number" => {
            let number = joined.parse::<f64>().ok().filter(|n| n.is_finite())?;
            stored.value_json = json!(number);
            stored.value_text = Some(number.to_string());
            stored.value_number = Some(number);
        }
        "checkbox" => {
            let checked = match joined.as_str() {
                "1" | "true" => true,
                "0" | "false" => false,
                _ => return None,
            };
            stored.value_json = json!(checked);
            stored.value_text = Some(checked.to_string());
        }
        "date" => {
            let day = joined.parse::<Date>().ok()?;
            stored.value_json = json!(day.to_string());
            stored.value_text = Some(day.to_string());
            stored.value_date = format!("{day}T00:00:00Z").parse::<Timestamp>().ok();
        }
        _ => return None,
    }
    Some(stored)
}

/// Uses the release of the same name when the target project already has one.
pub(super) async fn ensure_version(
    project: i64,
    name: &str,
    source: Option<&SourceVersion>,
    report: &mut Report,
    source_project: i64,
) -> laravel::Result<i64> {
    let name = truncate_chars(name, 255);
    let existing = db::query!("SELECT id FROM versions WHERE project_id={project} AND name={name}")
        .scalar::<i64>()
        .await?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let closed = source.is_some_and(|version| version.closed);
    let released_at = source.filter(|version| version.closed).and_then(|version| {
        version
            .due_date
            .and_then(|day| format!("{day}T00:00:00Z").parse::<Timestamp>().ok())
            .or(version.updated_on)
    });
    let version = create!(Version {
        project_id: project as u64,
        name: &name,
        description: source.and_then(|version| version.description.clone()),
        status: if closed {
            VersionStatus::Released
        } else {
            VersionStatus::Unreleased
        },
        release_date: source.and_then(|version| version.due_date),
        released_at,
    })
    .await?;
    report.add(source_project, "versions_created", 1);
    Ok(version.id as i64)
}

pub(super) async fn ensure_component(
    project: i64,
    name: &str,
    report: &mut Report,
    source_project: i64,
) -> laravel::Result<i64> {
    let name = truncate_chars(name, 255);
    let existing = db::query!("SELECT id FROM components WHERE project_id={project} AND name={name}")
        .scalar::<i64>()
        .await?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let component = create!(Component {
        project_id: project as u64,
        name: &name,
        default_assignee_type: "project_default",
    })
    .await?;
    report.add(source_project, "components_created", 1);
    Ok(component.id as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn definition(format: &str, config: Value) -> Definition {
        let mut row = json!({
            "id": 1, "name": "Field", "customized_type": "issue", "field_format": format,
            "visible": true, "multiple": false, "is_required": false
        });
        row.as_object_mut().unwrap().extend(config.as_object().unwrap().clone());
        serde_json::from_value(row).unwrap()
    }

    fn used(values: &[&str]) -> UsedField {
        UsedField {
            name: "Field".into(),
            values: values.iter().map(|v| (*v).to_owned()).collect(),
            many: false,
        }
    }

    fn convert(definition: Option<&Definition>, value: &str) -> Option<NormalizedCustomValue> {
        let names = BTreeMap::from([("user".to_owned(), BTreeMap::from([(9, "Ann".to_owned())]))]);
        let shape = field_shape(&used(&[value]), definition, &names);
        let field = Field {
            id: 1,
            kind: shape.kind.to_owned(),
            labels: shape.labels,
            is_file: shape.is_file,
        };
        field_value(&field, &[value.to_owned()], &[])
    }

    #[test]
    fn custom_values_keep_their_type_and_show_names_instead_of_source_numbers() {
        let number = definition("float", json!({}));
        assert_eq!(convert(Some(&number), "2.5").unwrap().value_number, Some(2.5));
        assert!(convert(Some(&number), "x").is_none());

        let person = definition("user", json!({}));
        assert_eq!(convert(Some(&person), "9").unwrap().value_json, "Ann");
        assert_eq!(convert(Some(&person), "10").unwrap().value_json, "#10");

        let choice = definition(
            "enumeration",
            json!({"possible_values": [{"value": "3", "label": "High"}]}),
        );
        assert_eq!(convert(Some(&choice), "3").unwrap().value_json, "High");
        assert_eq!(convert(None, "plain").unwrap().value_json, "plain");
    }

    #[test]
    fn list_fields_keep_values_that_were_removed_from_the_list() {
        let list = definition("list", json!({"possible_values": [{"value": "A"}, {"value": "B"}]}));
        let shape = field_shape(&used(&["B", "Old"]), Some(&list), &BTreeMap::new());
        assert_eq!(shape.kind, "single_select");
        assert_eq!(shape.options, ["A", "B", "Old"]);
    }

    #[test]
    fn project_parent_is_the_closest_imported_ancestor() {
        let parents = BTreeMap::from([(3, 2), (2, 1), (5, 6), (6, 5)]);
        let mapping = BTreeMap::from([(1, 100), (3, 300)]);
        assert_eq!(imported_ancestor(3, &parents, &mapping), Some(100));
        assert_eq!(imported_ancestor(1, &parents, &mapping), None);
        assert_eq!(imported_ancestor(5, &parents, &mapping), None);
    }
}
