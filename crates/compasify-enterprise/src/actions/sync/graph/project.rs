use super::{Context, Ids, Placement, Prepared, digest};
use crate::actions::issues::create::{CreateIssueParams, create_historical_issue_in_sprint};
use crate::models::{Issue, IssuePolicy, IssueWatcher, Project, User};
use crate::services::custom_fields::CustomFieldService;
use crate::services::tiptap;
use laravel::{abort_unless, db, prelude::*};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use sync_redmine::graph::{Definition, FieldValue};

pub(super) async fn materialize(
    plan: &mut Prepared,
    replay: bool,
    additions: &std::collections::BTreeSet<i64>,
) -> laravel::Result<()> {
    let ctx = &mut plan.context;
    let m = &plan.manifest;
    let connection = ctx.connection;
    let org = ctx.org;
    for p in m.ordered_projects().map_err(|_| laravel::abort(422))? {
        let source = p.id;
        let project = ctx.projects[&source];
        let parent = p.parent_id;
        if !replay {
            db::query!(
                "INSERT INTO sync_graph_projects(connection_id,source_id,project_id,parent_id)
                VALUES({connection},{source},{project},{parent})"
            )
            .statement()
            .await?;
        }
        db::query!(
            "SELECT project_id FROM sync_graph_projects WHERE connection_id={connection} AND source_id={source}
            AND project_id={project} AND parent_id IS NOT DISTINCT FROM {parent}::bigint FOR UPDATE"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
    }
    for author in &m.users {
        let id = author.id;
        let key = id.to_string();
        let name = &author.name;
        let user = ctx.users.get(&id).copied();
        if !replay || additions.contains(&id) {
            db::query!(
                "INSERT INTO sync_historical_authors(organization_id,connection_id,source_id,display_name,user_id)
                VALUES({org},{connection},{key},{name},{user})"
            )
            .statement()
            .await?;
        }
        let target = db::query!(
            "SELECT id FROM sync_historical_authors WHERE organization_id={org} AND connection_id={connection}
            AND source_id={key} AND display_name={name} AND user_id IS NOT DISTINCT FROM {user}::bigint
            AND role_id IS NULL FOR UPDATE"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        ctx.authors.insert(id, target);
        plan.evidence
            .push(ctx.evidence("author", id, author, "historical_author", target, digest(&(name, user))));
    }
    for item in &m.activities {
        let source = item.id;
        let name = &item.name;
        if !replay {
            db::query!(
                "INSERT INTO sync_graph_activities(connection_id,source_id,name)
                VALUES({connection},{source},{name})"
            )
            .statement()
            .await?;
        }
        let target = db::query!(
            "SELECT id FROM sync_graph_activities WHERE connection_id={connection}
            AND source_id={source} AND name={name} FOR UPDATE"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        ctx.activities.insert(source, target);
        plan.evidence
            .push(ctx.evidence("activity", source, item, "worklog_activity", target, digest(name)));
    }
    for membership in &m.memberships {
        let source = membership.id;
        let project = ctx.projects[&membership.project_id];
        let assignments = json!(plan.memberships[&source]);
        if !replay {
            db::query!(
                "INSERT INTO sync_graph_memberships(connection_id,source_id,project_id,assignment_ids)
                VALUES({connection},{source},{project},{assignments})"
            )
            .statement()
            .await?;
        }
        let target = db::query!(
            "SELECT id FROM sync_graph_memberships WHERE connection_id={connection}
            AND source_id={source} AND project_id={project} AND assignment_ids={assignments} FOR UPDATE"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        plan.evidence.push(ctx.evidence(
            "membership",
            source,
            membership,
            "membership",
            target,
            digest(&assignments),
        ));
    }
    let mut fields = Ids::new();
    for definition in &m.definitions {
        let source = definition.id;
        let (field, version) = field(ctx, definition, &plan.bindings.trackers, replay).await?;
        fields.insert(source, field);
        plan.evidence
            .push(ctx.evidence("custom_field", source, definition, "custom_field", field, version));
    }
    let defs = m.definitions.iter().map(|d| (d.id, d)).collect::<BTreeMap<_, _>>();
    let actor = User::find_or_fail(ctx.actor as u64).await?;
    for source in &m.issues {
        let key = source.id.to_string();
        let author = ctx.authors[&source.author_id];
        let target = if replay {
            let id = db::query!(
                "SELECT issue_id FROM sync_issue_origins WHERE connection_id={connection}
                AND source_id={key} AND author_id={author} FOR UPDATE"
            )
            .scalar::<i64>()
            .await?
            .or_abort(409)?;
            Issue::find_or_fail(id as u64).await?
        } else {
            let raw = values(ctx, &source.custom_fields, &fields, &defs, &plan.bindings.versions)?;
            let reporter =
                User::find_or_fail(ctx.users.get(&source.author_id).copied().unwrap_or(ctx.actor) as u64).await?;
            let project = Project::find_or_fail(ctx.projects[&source.project_id] as u64).await?;
            let (fix_version_ids, sprint) = match source.fixed_version_id.map(|id| plan.bindings.versions[&id]) {
                Some(Placement::Release(id)) => (vec![id as u64], None),
                Some(Placement::Sprint(id)) => (vec![], Some(id as u64)),
                None => (vec![], None),
            };
            let params = CreateIssueParams {
                project,
                reporter,
                issue_type_id: plan.bindings.trackers[&source.tracker_id] as u64,
                status_id: Some(plan.bindings.statuses[&source.status_id] as u64),
                priority_id: Some(plan.bindings.priorities[&source.priority_id] as u64),
                summary: source.subject.clone(),
                description_json: source.description.as_deref().map(tiptap::plain_text_to_doc),
                assignee_id: source.assigned_to_id.map(|id| ctx.users[&id] as u64),
                team_id: None,
                parent_id: None,
                epic_id: None,
                story_points: None,
                original_estimate_minutes: source.estimate_minutes,
                start_date: source.start_date,
                due_date: source.due_date,
                labels: vec![],
                component_ids: source
                    .category_id
                    .map(|id| plan.bindings.categories[&id] as u64)
                    .into_iter()
                    .collect(),
                fix_version_ids,
                affects_version_ids: vec![],
                automation_depth: 0,
            };
            let issue = Box::pin(create_historical_issue_in_sprint(params, &actor, raw, sprint)).await?;
            let id = issue.id as i64;
            db::query!(
                "INSERT INTO sync_issue_origins(issue_id,connection_id,source_id,author_id)
                VALUES({id},{connection},{key},{author})"
            )
            .statement()
            .await?;
            let ratio = i16::from(source.done_ratio);
            db::query!(
                "INSERT INTO sync_graph_issues(connection_id,issue_id,done_ratio)
                VALUES({connection},{id},{ratio})"
            )
            .statement()
            .await?;
            for value in &source.custom_fields {
                let field = fields[&value.id];
                let original = &value.value;
                if let Some(text) = exact_numeric(defs[&value.id], original) {
                    // Keep an exact JSON number and its original lexeme. Only the
                    // native search index is approximate, never the read-back proof.
                    db::query!("UPDATE issue_custom_field_values SET value_json=to_jsonb({text}::text::numeric),value_text={text}
                        WHERE issue_id={id} AND custom_field_id={field}").update().await?;
                    let key = format!("cf_{field}");
                    db::query!("UPDATE issues SET custom_fields=jsonb_set(custom_fields,ARRAY[{key}::text],to_jsonb({text}::text::numeric),false)
                        WHERE id={id}").update().await?;
                }
                db::query!(
                    "INSERT INTO sync_graph_values(connection_id,issue_id,field_id,original)
                    VALUES({connection},{id},{field},{original})"
                )
                .statement()
                .await?;
            }
            issue
        };
        abort_unless(
            target.organization_id == org as u64
                && target.project_id == ctx.projects[&source.project_id] as u64
                && target.deleted_at.is_none()
                && target.archived_at.is_none(),
            409,
        )?;
        actor.authorize(IssuePolicy::view, &target).await?;
        for watcher in &source.watchers {
            let user = User::find_or_fail(ctx.users[watcher] as u64).await?;
            user.authorize(IssuePolicy::view, &target).await?;
            if !replay {
                IssueWatcher::watch(target.id, user.id).await?;
            }
        }
        let raw = values(ctx, &source.custom_fields, &fields, &defs, &plan.bindings.versions)?;
        let precise = source
            .custom_fields
            .iter()
            .filter_map(|v| exact_numeric(defs[&v.id], &v.value).map(|text| (fields[&v.id], text)))
            .collect::<BTreeMap<_, _>>();
        Box::pin(check_projection(&target, raw, &precise)).await?;
        ctx.issues.insert(source.id, target.id as i64);
    }
    Ok(())
}

async fn field(ctx: &Context, d: &Definition, trackers: &Ids, replay: bool) -> laravel::Result<(i64, String)> {
    let org = ctx.org;
    let connection = ctx.connection;
    let source = d.id;
    let config = json!(d);
    let key = format!("redmine_{connection}_{source}");
    let name = &d.name;
    let options = json!(d.options().map_err(|_| laravel::abort(422))?);
    let kind = d.native_type().map_err(|_| laravel::abort(422))?;
    let projects = json!(ctx.projects.values().collect::<Vec<_>>());
    let types = json!(trackers.values().collect::<Vec<_>>());
    let required = d.is_required;
    if !replay {
        let id = db::query!(
            "INSERT INTO custom_fields(organization_id,name,field_key,field_type,options,created_at,updated_at)
            VALUES({org},{name},{key},{kind},{options},clock_timestamp(),clock_timestamp()) ON CONFLICT DO NOTHING
            RETURNING id"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        db::query!("INSERT INTO custom_field_contexts(custom_field_id,project_ids,issue_type_ids,is_required,created_at,updated_at)
            VALUES({id},{projects},{types},{required},clock_timestamp(),clock_timestamp())").statement().await?;
        db::query!(
            "INSERT INTO sync_graph_fields(connection_id,source_id,field_id,definition)
            VALUES({connection},{source},{id},{config})"
        )
        .statement()
        .await?;
    }
    #[derive(db::FromRow)]
    struct Read {
        id: i64,
        version: String,
    }
    let row=db::query!("SELECT c.id,md5(to_jsonb(c)::text || to_jsonb(x)::text || f.definition::text) AS version
        FROM sync_graph_fields f JOIN custom_fields c ON c.id=f.field_id JOIN custom_field_contexts x ON x.custom_field_id=c.id
        WHERE c.organization_id={org} AND f.connection_id={connection} AND f.source_id={source} AND f.definition={config}
          AND c.field_key={key} AND x.project_ids={projects} AND x.issue_type_ids={types}
          AND c.field_type={kind} AND c.options={options} AND c.name={name}
          AND x.is_required={required} AND x.default_value IS NULL
          AND NOT EXISTS (SELECT 1 FROM custom_field_contexts z WHERE z.custom_field_id=c.id AND z.id<>x.id)
        FOR UPDATE OF f,c,x").select_one_as::<Read>().await?.or_abort(409)?;
    Ok((row.id, row.version))
}

fn values(
    ctx: &Context,
    source: &[FieldValue],
    fields: &Ids,
    defs: &BTreeMap<i64, &Definition>,
    versions: &BTreeMap<i64, Placement>,
) -> laravel::Result<Map<String, Value>> {
    let mut out = Map::new();
    for value in source {
        let d = defs[&value.id];
        if value.value.is_null() || value.value == "" || value.value.as_array().is_some_and(Vec::is_empty) {
            continue;
        }
        let one = |raw: &Value| -> laravel::Result<Value> {
            let text = raw.as_str().map(str::to_owned).unwrap_or_else(|| raw.to_string());
            let id = || text.parse::<i64>().map_err(|_| laravel::abort(422));
            Ok(match d.field_format.as_str() {
                "user" => json!(ctx.users.get(&id()?).copied().or_abort(422)?),
                "version" => json!(match versions.get(&id()?).or_abort(422)? {
                    Placement::Release(v) => format!("version:{v}"),
                    Placement::Sprint(v) => format!("sprint:{v}"),
                }),
                "attachment" => json!(format!("redmine-file:{}", id()?)),
                "bool" => json!(matches!(text.as_str(), "true" | "1")),
                _ => json!(text),
            })
        };
        let native = if let Some(many) = value.value.as_array() {
            Value::Array(many.iter().map(one).collect::<laravel::Result<Vec<_>>>()?)
        } else {
            one(&value.value)?
        };
        out.insert(format!("cf_{}", fields[&value.id]), native);
    }
    Ok(out)
}

fn exact_numeric(d: &Definition, v: &Value) -> Option<String> {
    if !matches!(d.field_format.as_str(), "int" | "float" | "progressbar") || v.is_null() || v == "" {
        return None;
    }
    Some(v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string()))
}

async fn check_projection(
    issue: &Issue,
    raw: Map<String, Value>,
    precise: &BTreeMap<i64, String>,
) -> laravel::Result<()> {
    let id = issue.id as i64;
    let project = Project::find_or_fail(issue.project_id).await?;
    let expected =
        CustomFieldService::prepare_create_values(issue.organization_id, &project, issue.issue_type_id, &raw, false)
            .await?;
    let count = db::query!("SELECT count(*) FROM issue_custom_field_values WHERE issue_id={id}")
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
    abort_unless(expected.len() == raw.len() && count as usize == raw.len(), 409)?;
    for (field, norm) in expected {
        let field = field as i64;
        let key = format!("cf_{field}");
        abort_unless(raw.contains_key(&key), 409)?;
        let lexeme = precise.get(&field).cloned();
        let text = lexeme.clone().or(norm.value_text);
        let number = norm.value_number;
        let date = norm.value_date;
        let value = norm.value_json;
        db::query!("SELECT v.id FROM issue_custom_field_values v JOIN issues i ON i.id=v.issue_id
            WHERE v.issue_id={id} AND v.custom_field_id={field}
              AND v.value_json=CASE WHEN {lexeme}::text IS NOT NULL THEN to_jsonb({lexeme}::text::numeric) ELSE {value}::jsonb END
              AND i.custom_fields->{key}::text=v.value_json
              AND v.value_text IS NOT DISTINCT FROM {text}::text
              AND v.value_number IS NOT DISTINCT FROM {number}::double precision
              AND v.value_date IS NOT DISTINCT FROM {date}::timestamptz FOR UPDATE OF v")
            .scalar::<i64>().await?.or_abort(409)?;
    }
    Ok(())
}

async fn issue_version(ctx: &Context, id: i64) -> laravel::Result<String> {
    let connection = ctx.connection;
    let org = ctx.org;
    db::query!("SELECT md5(to_jsonb(i)::text || to_jsonb(o)::text || to_jsonb(g)::text ||
            COALESCE((SELECT jsonb_agg(to_jsonb(f) ORDER BY f.field_id)::text FROM sync_graph_values f WHERE f.issue_id=i.id),'') ||
            COALESCE((SELECT jsonb_agg(to_jsonb(v) ORDER BY v.custom_field_id)::text FROM issue_custom_field_values v WHERE v.issue_id=i.id),'') ||
            COALESCE((SELECT jsonb_agg(w.user_id ORDER BY w.user_id)::text FROM issue_watchers w WHERE w.issue_id=i.id),'') ||
            COALESCE((SELECT jsonb_agg(c.component_id ORDER BY c.component_id)::text FROM issue_components c WHERE c.issue_id=i.id),'') ||
            COALESCE((SELECT jsonb_agg(v.version_id ORDER BY v.version_id)::text FROM issue_fix_versions v WHERE v.issue_id=i.id),''))
        FROM issues i JOIN sync_issue_origins o ON o.issue_id=i.id
        JOIN sync_graph_issues g ON g.issue_id=i.id AND g.connection_id=o.connection_id
        WHERE i.id={id} AND i.organization_id={org} AND o.connection_id={connection}
          AND i.archived_at IS NULL AND i.deleted_at IS NULL FOR UPDATE OF i,o,g")
        .scalar::<String>().await?.or_abort(409)
}

pub(super) async fn verify_issues(plan: &mut Prepared) -> laravel::Result<()> {
    let ctx = &plan.context;
    let connection = ctx.connection;
    for source in &plan.manifest.issues {
        let id = ctx.issues[&source.id];
        let version = issue_version(ctx, id).await?;
        let count =
            db::query!("SELECT count(*) FROM sync_graph_values WHERE issue_id={id} AND connection_id={connection}")
                .scalar::<i64>()
                .await?
                .or_abort(409)?;
        abort_unless(count as usize == source.custom_fields.len(), 409)?;
        let expected = source
            .custom_fields
            .iter()
            .filter(|v| !v.value.is_null() && v.value != "" && !v.value.as_array().is_some_and(Vec::is_empty))
            .count();
        // Refuse silent drops and unrelated defaults. Both native JSON and its
        // typed projection must agree with the imported field set.
        let expected_count = expected as i64;
        let matched = db::query!(
            "SELECT count(*) FROM issue_custom_field_values v JOIN issues i ON i.id=v.issue_id
             JOIN sync_graph_values g ON g.issue_id=i.id AND g.field_id=v.custom_field_id
             WHERE i.id={id} AND g.connection_id={connection} AND
               i.custom_fields->('cf_'||v.custom_field_id::text)=v.value_json AND
               (SELECT count(*) FROM jsonb_object_keys(i.custom_fields))={expected_count}"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        abort_unless(matched as usize == expected, 409)?;
        plan.evidence
            .push(ctx.evidence("issue", source.id, source, "issue", id, version));
    }
    Ok(())
}

/// Original Redmine representation, read from the committed target projection,
/// not from input, a query parameter or the source inventory.
pub async fn read_fields(
    actor: super::Actor,
    connection: i64,
    source: i64,
) -> laravel::Result<Vec<(Definition, Value)>> {
    let super::Actor { user, org } = actor;
    let key = source.to_string();
    db::transaction(async |_|{
        crate::models::SyncPolicy::authorize(user,org).await?;
        let id=db::query!("SELECT i.id FROM sync_connections c JOIN sync_issue_origins o ON o.connection_id=c.id
            JOIN issues i ON i.id=o.issue_id AND i.organization_id=c.organization_id
            WHERE c.id={connection} AND c.organization_id={org} AND c.provider='redmine' AND c.created_by={user}
              AND c.can_read AND NOT c.can_write AND o.source_id={key} AND i.archived_at IS NULL AND i.deleted_at IS NULL
              AND NOT EXISTS(SELECT 1 FROM sync_redmine_connections r WHERE r.connection_id=c.id AND r.reauth_required)
            FOR SHARE OF i,o,c").scalar::<i64>().await?.or_abort(404)?;
        let actor=User::find_or_fail(user as u64).await?;
        let issue=Issue::find_or_fail(id as u64).await?;
        actor.authorize(IssuePolicy::view,&issue).await?;
        let version=issue_version(&Context{org,connection,..Default::default()},id).await?;
        db::query!("SELECT compasify_entity_id FROM external_entity_mappings WHERE organization_id={org}
            AND connection_id={connection} AND source_entity_type='issue' AND source_id={key} AND compasify_entity_id={id}
            AND target_version={version} FOR SHARE").scalar::<i64>().await?.or_abort(409)?;
        #[derive(db::FromRow)]
        struct Pair {definition:Value,original:Value}
        let pairs=db::query!("SELECT f.definition,v.original FROM sync_graph_fields f
            JOIN sync_graph_values v USING(connection_id,field_id) JOIN custom_fields c ON c.id=f.field_id
            WHERE f.connection_id={connection} AND v.issue_id={id} AND c.organization_id={org}
            ORDER BY f.source_id FOR SHARE OF f,v,c").select_as::<Pair>().await?;
        let rules=db::query!("SELECT m.rules->'bindings' FROM sync_graph_imports g
            JOIN sync_runs r ON r.connection_id=g.connection_id AND g.run_id=r.id
            JOIN sync_mapping_revisions m ON m.connection_id=r.connection_id AND m.id=r.revision_id
            WHERE g.connection_id={connection} FOR SHARE OF g,r,m").scalar::<Value>().await?.or_abort(409)?;
        let bindings:super::Bindings=serde_json::from_value(rules).map_err(|_|laravel::abort(409))?;
        let ctx=Context{org,connection,actor:user,users:bindings.users,projects:bindings.projects,..Default::default()};
        let mut result=vec![];
        let mut fields=Ids::new();
        let mut originals=vec![];
        let mut precise=BTreeMap::new();
        for pair in pairs {
            let d:Definition=serde_json::from_value(pair.definition).map_err(|_|laravel::abort(409))?;
            let (target,version)=field(&ctx,&d,&bindings.trackers,true).await?;
            let key=d.id.to_string();
            db::query!("SELECT compasify_entity_id FROM external_entity_mappings WHERE organization_id={org}
                AND connection_id={connection} AND source_entity_type='custom_field' AND source_id={key}
                AND compasify_entity_id={target} AND target_version={version} FOR SHARE")
                .scalar::<i64>().await?.or_abort(409)?;
            fields.insert(d.id,target);
            if let Some(text)=exact_numeric(&d,&pair.original) { precise.insert(target,text); }
            originals.push(FieldValue{id:d.id,value:pair.original.clone()});
            result.push((d,pair.original));
        }
        let definitions=result.iter().map(|(d,_)|(d.id,d)).collect::<BTreeMap<_,_>>();
        let raw=values(&ctx,&originals,&fields,&definitions,&bindings.versions)?;
        Box::pin(check_projection(&issue,raw,&precise)).await?;
        Ok(result)
    }).await
}
