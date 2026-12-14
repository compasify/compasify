use super::redmine::Server;
use app::actions::sync::{
    graph::{self, Bindings, Input, Placement},
    wizard::{self, Actor},
};
use laravel::{db, testing::prelude::*};
use serde_json::Value;
use sync_redmine::graph::{Manifest, formats};

// Deliberately independent from the connector's registry and serialization.
// Redmine 6.1 includes progressbar in addition to the original twelve.
const FORMATS: [&str; 13] = [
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
const CREATED: &str = "2025-09-30T12:30:00Z";

fn definitions() -> Vec<Value> {
    FORMATS.iter().enumerate().map(|(i,format)|{
        let mut field=json!({"id":i+1,"name":format,"field_format":format,"visible":true,
            "multiple":*format=="list","is_required":false,"customized_type":"issue","min_length":null,"is_filter":true});
        match *format {
            "list"=>field["possible_values"]=json!([{"value":"alpha"},{"value":"beta"}]),
            "enumeration"=>field["possible_values"]=json!([{"value":"88","label":"Escalated"}]),
            "progressbar"=>field["ratio_interval"]=json!(10),
            _=>{}
        }
        field
    }).collect()
}

fn originals() -> Vec<Value> {
    let values = json!([
        "  preserve whitespace  ",
        "paragraph\nnext",
        "https://example.invalid/item",
        "9007199254740993",
        "12.3400",
        "2024-02-29",
        ["beta", "alpha"],
        "0",
        "88",
        "9",
        "40",
        "90",
        "70"
    ]);
    values
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(i, value)| json!({"id":i+1,"value":value}))
        .collect()
}

pub(super) fn rest_issue(id: i64) -> Value {
    let mut result = json!({"id":id,"project":{"id":7},"tracker":{"id":2},"status":{"id":3},"priority":{"id":4},
        "subject":format!("Restored {id}"),"description":"Plain historical text","author":{"id":9},"is_private":false,
        "start_date":"2026-03-02","due_date":"2026-03-09","done_ratio":70,"estimated_hours":1.5,"created_on":"2025-09-01T01:02:03.123456Z","updated_on":CREATED,
        "assigned_to":{"id":9},"watchers":[{"id":9}],"custom_fields":[],"journals":[],
        "relations":[{"id":79,"issue_id":71,"issue_to_id":72,"relation_type":"precedes","delay":3}],
        "attachments":[]});
    if id == 71 {
        result["category"] = json!({"id":50});
        result["fixed_version"] = json!({"id":40});
        result["custom_fields"] = json!(originals());
        result["attachments"] = json!([{"id":90,"author":{"id":9},"filename":"readme.txt","filesize":3,"created_on":CREATED,
            "digest":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}]);
        result["journals"] = json!([{"id":97,"user":{"id":9},"created_on":CREATED,"private_notes":false,"notes":"Visible",
            "details":[{"property":"cf","name":"1","old_value":"initial","new_value":"changed"}]},
            {"id":98,"user":{"id":10},"created_on":CREATED,"private_notes":true,"notes":"Restricted","details":[]}]);
    } else {
        result["fixed_version"] = json!({"id":41});
    }
    result
}

pub(super) fn catalog() -> Manifest {
    serde_json::from_value(json!({
        "version":"6.1.7","formats":FORMATS,"definitions":definitions(),
        "projects":[{"id":8,"parent_id":7,"name":"Child","is_public":true},{"id":7,"name":"Fixture project","is_public":true}],
        "users":[{"id":9,"name":"Historical contributor"},{"id":10,"name":"Former contributor"}],
        "groups":[{"id":6,"name":"Existing team","user_ids":[9]}],
        "roles":[{"id":5,"name":"Developer"}],
        "memberships":[{"id":17,"project_id":7,"group_id":6,"role_ids":[5]}],
        "trackers":[{"id":2,"name":"Task"}],"statuses":[{"id":3,"name":"Open"}],"priorities":[{"id":4,"name":"Default"}],
        "activities":[{"id":16,"name":"Development"}],
        "versions":[{"id":40,"name":"Release","project_id":7},{"id":41,"name":"Sprint","project_id":7}],
        "categories":[{"id":50,"name":"Native component","project_id":7}],
        "issues":[],"relations":[],"content":[{"kind":"attachment","id":90,"author_id":9,"created_on":CREATED,
          "owner_kind":"issue","owner_id":71,"filename":"readme.txt","size":3,
          "sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad","data_base64":"YWJj"}]
    })).unwrap()
}

pub(super) fn snapshot() -> Manifest {
    let mut data = catalog();
    data.issues = (71..=72)
        .map(|id| {
            serde_json::from_value(json!({
                "id":id,"project_id":7,"tracker_id":2,"status_id":3,"priority_id":4,"author_id":9,
                "subject":format!("Restored {id}"),"description":"Plain historical text","is_private":false,
                "start_date":"2026-03-02","due_date":"2026-03-09","done_ratio":70,"estimate_minutes":90,
                "assigned_to_id":9,"watchers":[9],"custom_fields":if id==71 {originals()} else {vec![]},
                "category_id":if id==71 {Some(50)} else {None},"fixed_version_id":if id==71 {40} else {41}
            }))
            .unwrap()
        })
        .collect();
    data.content.push(json!({"kind":"journal","id":97,"author_id":9,"issue_id":71,"position":0,"created_on":CREATED,
        "private_notes":false,"notes":"Visible","details":[{"property":"cf","name":"1","old_value":"initial","new_value":"changed"}]}));
    data.content.push(
        json!({"kind":"journal","id":98,"author_id":10,"issue_id":71,"position":1,"created_on":CREATED,
        "private_notes":true,"notes":"Restricted","details":[]}),
    );
    data.relations = vec![json!({"id":79,"issue_id":71,"issue_to_id":72,"relation_type":"precedes","delay":3})];
    data
}

#[test]
fn graph_exhaustive_versioned_catalog_and_negative_cases() {
    assert_eq!(formats("6.1.7").unwrap(), FORMATS);
    assert_eq!(formats("7.0.4").unwrap(), FORMATS);
    assert_eq!(formats("6.0.13").unwrap(), &FORMATS[..12]);
    let data = snapshot();
    data.validate().unwrap();
    assert_eq!(
        json!(catalog().with_rest(vec![rest_issue(71), rest_issue(72)]).unwrap()),
        json!(data)
    );
    assert_eq!(
        data.ordered_projects()
            .unwrap()
            .iter()
            .map(|p| p.id)
            .collect::<Vec<_>>(),
        [7, 8]
    );
    let mut scope = data
        .projects
        .iter()
        .map(|p| sync_redmine::Project {
            id: p.id,
            name: p.name.clone(),
            parent_id: p.parent_id,
            is_public: Some(true),
        })
        .collect::<Vec<_>>();
    data.verify_scope(&scope).unwrap();
    for visibility in [None, Some(false)] {
        scope[0].is_public = visibility;
        assert!(data.verify_scope(&scope).is_err());
    }
    scope[0].is_public = Some(true);
    scope[0].parent_id = None;
    assert!(data.verify_scope(&scope).is_err());
    let mut bad = rest_issue(71);
    bad["attachments"][0]["digest"] = json!("0".repeat(64));
    assert!(catalog().with_rest(vec![bad, rest_issue(72)]).is_err());
    for change in 0..15 {
        let mut rejected = data.clone();
        match change {
            0 => rejected.version = "unknown".into(),
            1 => {
                rejected.formats.pop();
            }
            2 => rejected.formats.push("plugin_custom".into()),
            3 => rejected.definitions[1].id = 1,
            4 => rejected.definitions[1].visible = false,
            5 => rejected.issues[0].is_private = true,
            6 => rejected.issues[0].custom_fields[5].value = json!("2023-02-29"),
            7 => rejected.issues[0].custom_fields[9].value = json!("999"),
            8 => rejected.issues[0].custom_fields[6].value = json!(["not approved"]),
            9 => rejected.issues[0].custom_fields[12].value = json!("110"),
            10 => rejected.content[1]["details"][0]["name"] = json!("999"),
            11 => rejected.versions[0].project_id = 8,
            12 => rejected.definitions[0].field_format = "plugin_extra".into(),
            13 => rejected.memberships[0].role_ids = vec![999],
            _ => rejected.projects[0].parent_id = Some(8),
        }
        assert!(rejected.validate().is_err(), "case {change}");
    }
    for field in [
        "is_private",
        "watchers",
        "journals",
        "relations",
        "attachments",
        "custom_fields",
    ] {
        let mut incomplete = rest_issue(71);
        incomplete.as_object_mut().unwrap().remove(field);
        assert!(catalog().with_rest(vec![incomplete, rest_issue(72)]).is_err());
    }
}

pub(super) async fn setup(user: i64) -> laravel::Result<(Actor, Bindings)> {
    let org = db::query!("SELECT organization_id FROM organization_members WHERE user_id={user}")
        .scalar::<i64>()
        .await?
        .unwrap();
    let actor = Actor { user, org };
    let options = wizard::connection(actor, "sample").await?;
    let project = wizard::provision(
        actor,
        options["connection_id"].as_i64().unwrap(),
        "GRAPH",
        "Graph target",
    )
    .await?["id"]
        .as_i64()
        .unwrap();
    let child = wizard::provision(
        actor,
        options["connection_id"].as_i64().unwrap(),
        "CHILD",
        "Child target",
    )
    .await?["id"]
        .as_i64()
        .unwrap();
    let lookup = |kind: &str| options[kind][0]["id"].as_i64().unwrap();
    let group = db::query!(
        "INSERT INTO groups(organization_id,name,slug,created_at,updated_at)
        VALUES({org},'Existing team','existing-team',now(),now()) RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    db::query!("INSERT INTO group_members(group_id,user_id) VALUES({group},{user})")
        .statement()
        .await?;
    let role = db::query!("SELECT id FROM project_roles WHERE organization_id={org} AND name='Developers'")
        .scalar::<i64>()
        .await?
        .unwrap();
    db::query!(
        "INSERT INTO project_role_assignments(project_id,project_role_id,subject_type,subject_id,created_at,updated_at)
        VALUES({project},{role},'group',{group},now(),now())"
    )
    .statement()
    .await?;
    let release = db::query!(
        "INSERT INTO versions(project_id,name,created_at,updated_at) VALUES({project},'Release',now(),now())
        RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    let sprint = db::query!(
        "INSERT INTO sprints(project_id,name,created_at,updated_at) VALUES({project},'Sprint',now(),now())
        RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    let category = db::query!(
        "INSERT INTO components(project_id,name,created_at,updated_at) VALUES({project},'Native component',now(),now())
        RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    Ok((
        actor,
        Bindings {
            projects: [(7, project), (8, child)].into(),
            users: [(9, user)].into(),
            groups: [(6, group)].into(),
            roles: [(5, role)].into(),
            trackers: [(2, lookup("trackers"))].into(),
            statuses: [(3, lookup("statuses"))].into(),
            priorities: [(4, lookup("priorities"))].into(),
            categories: [(50, category)].into(),
            versions: [(40, Placement::Release(release)), (41, Placement::Sprint(sprint))].into(),
        },
    ))
}

#[laravel::test]
async fn graph_real_rest_inventory_and_snapshot_share_one_idempotent_writer() -> laravel::Result<()> {
    let s = Server::start().await;
    s.app
        .scope(async || {
            let (user, connection) = s.approved_graph().await?;
            let (actor, bindings) = setup(user.id as i64).await?;
            let source = Input::Rest(catalog());
            let preview = Box::pin(graph::preview(actor, connection, source.clone(), bindings.clone())).await?;
            assert_eq!((preview.fields, preview.issues, preview.relations), (13, 2, 1));
            s.app.assert_database_empty("issues").await;
            s.app.assert_database_empty("sync_graph_fields").await;
            // Equivalent REST and snapshot object keys (including nested
            // objects) can arrive in different order. Array order still binds.
            let mut reordered = snapshot();
            reordered.content[1]["details"][0] =
                json!({"new_value":"changed","name":"1","old_value":"initial","property":"cf"});
            reordered.relations[0] =
                json!({"delay":3,"issue_to_id":72,"issue_id":71,"relation_type":"precedes","id":79});
            reordered.definitions[8].config.get_mut("possible_values").unwrap()[0] =
                json!({"label":"Escalated","value":"88"});
            let snapshot = Input::Snapshot(reordered.clone());
            assert_eq!(
                Box::pin(graph::preview(actor, connection, snapshot.clone(), bindings.clone())).await?,
                preview
            );
            reordered.issues[0].custom_fields[6].value = json!(["alpha", "beta"]);
            let changed = Box::pin(graph::preview(
                actor,
                connection,
                Input::Snapshot(reordered),
                bindings.clone(),
            ))
            .await?;
            assert_ne!(changed.seal, preview.seal);
            let revision = Box::pin(graph::approve(
                actor,
                connection,
                source.clone(),
                bindings.clone(),
                &preview,
            ))
            .await?;
            for (i, input) in [source.clone(), snapshot.clone(), source, snapshot.clone()]
                .into_iter()
                .enumerate()
            {
                let report = Box::pin(graph::apply(actor, connection, revision, input, bindings.clone())).await?;
                assert_eq!(report.replay, i > 0);
                assert_eq!(report.unresolved_edges, 0);
                let id = report.context.issues[&71];
                let next = report.context.issues[&72];
                let recovered = graph::read_fields(actor, connection, 71).await?;
                assert_eq!(recovered.len(), 13);
                assert_graph_targets(&bindings, connection, id).await?;
                for ((field, value), (original, raw)) in recovered.iter().zip(definitions().iter().zip(originals())) {
                    assert_eq!(json!(field), *original);
                    assert_eq!(value, &raw["value"]);
                }
                assert_eq!(
                    db::query!(
                        "SELECT count(*) FROM issues WHERE project_id IN
                (SELECT project_id FROM sync_graph_projects WHERE connection_id={connection})"
                    )
                    .scalar::<i64>()
                    .await?,
                    Some(2)
                );
                assert_eq!(
                    db::query!("SELECT count(*) FROM issue_custom_field_values WHERE issue_id={id}")
                        .scalar::<i64>()
                        .await?,
                    Some(13)
                );
                assert_eq!(
                    db::query!("SELECT count(*) FROM attachments WHERE issue_id={id}")
                        .scalar::<i64>()
                        .await?,
                    Some(1)
                );
                assert_eq!(
                    db::query!("SELECT count(*) FROM issue_watchers WHERE issue_id IN ({id},{next})")
                        .scalar::<i64>()
                        .await?,
                    Some(2)
                );
                assert_eq!(
                    db::query!(
                        "SELECT count(*) FROM issue_links WHERE source_issue_id={id} AND target_issue_id={next}
                AND delay_days=3"
                    )
                    .scalar::<i64>()
                    .await?,
                    Some(1)
                );
                assert_eq!(
                    db::query!(
                        "SELECT count(*) FROM issues i JOIN sync_graph_issues g ON i.id=g.issue_id
                JOIN issue_fix_versions f ON f.issue_id=i.id JOIN issue_components c ON c.issue_id=i.id
                WHERE i.id={id} AND done_ratio=70 AND original_estimate_minutes=90 AND start_date='2026-03-02'
                AND due_date='2026-03-09' AND assignee_id IS NOT NULL"
                    )
                    .scalar::<i64>()
                    .await?,
                    Some(1)
                );
                assert_eq!(
                    db::query!("SELECT count(*) FROM issues WHERE id={next} AND sprint_id IS NOT NULL")
                        .scalar::<i64>()
                        .await?,
                    Some(1)
                );
                assert_eq!(
                    db::query!("SELECT count(*) FROM project_role_assignments")
                        .scalar::<i64>()
                        .await?,
                    Some(1)
                );
            }
            let field =
                db::query!("SELECT field_id FROM sync_graph_fields WHERE connection_id={connection} AND source_id=7")
                    .scalar::<i64>()
                    .await?
                    .unwrap();
            db::query!("UPDATE custom_fields SET field_type='short_text' WHERE id={field}")
                .update()
                .await?;
            assert!(graph::read_fields(actor, connection, 71).await.is_err());
            db::query!("UPDATE custom_fields SET field_type='multi_select' WHERE id={field}")
                .update()
                .await?;
            db::query!("UPDATE custom_field_contexts SET is_required=true WHERE custom_field_id={field}")
                .update()
                .await?;
            assert!(graph::read_fields(actor, connection, 71).await.is_err());
            db::query!("UPDATE custom_field_contexts SET is_required=false WHERE custom_field_id={field}")
                .update()
                .await?;
            assert!(graph::read_fields(actor, connection, 71).await.is_ok());
            db::query!("UPDATE issues SET summary='Local change' WHERE issue_number=1")
                .update()
                .await?;
            assert!(
                Box::pin(graph::apply(actor, connection, revision, snapshot, bindings))
                    .await
                    .is_err()
            );
            assert_eq!(
                db::query!("SELECT count(*) FROM issues WHERE summary='Local change'")
                    .scalar::<i64>()
                    .await?,
                Some(1)
            );
            Ok(())
        })
        .await
}

#[laravel::test]
async fn graph_rejects_changed_approval_and_revoked_bindings_before_domain_writes() -> laravel::Result<()> {
    let s = Server::start().await;
    s.app
        .scope(async || {
            let (user, connection) = s.approved_graph().await?;
            let (actor, bindings) = setup(user.id as i64).await?;
            let source = Input::Snapshot(snapshot());
            let mut imprecise = snapshot();
            imprecise.content[1]["created_on"] = json!("2025-09-30T12:30:00.000000001Z");
            let error = graph::preview(actor, connection, Input::Snapshot(imprecise), bindings.clone())
                .await
                .unwrap_err();
            assert_eq!(error.status().as_u16(), 422);
            let mut oversized = snapshot();
            oversized.content[0]["size"] = json!(16 * 1024 * 1024 + 1);
            assert!(
                graph::preview(actor, connection, Input::Snapshot(oversized), bindings.clone())
                    .await
                    .is_err()
            );
            let review = graph::preview(actor, connection, source.clone(), bindings.clone()).await?;
            let mut changed = snapshot();
            changed.issues[0].subject = "Changed after approval".into();
            assert!(
                graph::approve(actor, connection, Input::Snapshot(changed), bindings.clone(), &review)
                    .await
                    .is_err()
            );
            let revision = graph::approve(actor, connection, source.clone(), bindings.clone(), &review).await?;
            db::query!("DELETE FROM project_role_assignments WHERE subject_type='group'")
                .delete()
                .await?;
            assert!(
                Box::pin(graph::apply(actor, connection, revision, source, bindings))
                    .await
                    .is_err()
            );
            s.app.assert_database_empty("issues").await;
            s.app.assert_database_empty("sync_graph_imports").await;
            Ok(())
        })
        .await
}

async fn assert_graph_targets(bindings: &Bindings, connection: i64, id: i64) -> laravel::Result<()> {
    let child = bindings.projects[&8];
    let parent = bindings.projects[&7];
    let group = bindings.groups[&6];
    let role = bindings.roles[&5];
    let user = bindings.users[&9];
    let Placement::Release(version) = bindings.versions[&40] else {
        unreachable!()
    };
    assert_eq!(
        db::query!(
            "SELECT count(*) FROM sync_graph_projects c JOIN sync_graph_projects p
        ON p.connection_id=c.connection_id AND p.source_id=c.parent_id WHERE c.connection_id={connection}
        AND c.project_id={child} AND p.project_id={parent}"
        )
        .scalar::<i64>()
        .await?,
        Some(1)
    );
    assert_eq!(
        db::query!(
            "SELECT count(*) FROM sync_graph_memberships g JOIN project_role_assignments a
        ON g.assignment_ids=jsonb_build_array(a.id) AND g.project_id=a.project_id WHERE g.connection_id={connection}
        AND a.subject_type='group' AND a.subject_id={group} AND a.project_role_id={role} AND a.project_id={parent}"
        )
        .scalar::<i64>()
        .await?,
        Some(1)
    );
    for (kind, source, target) in [
        ("project", "7", parent),
        ("project", "8", child),
        ("role", "5", role),
        ("group", "6", group),
        ("user", "9", user),
        ("tracker", "2", bindings.trackers[&2]),
        ("status", "3", bindings.statuses[&3]),
        ("priority", "4", bindings.priorities[&4]),
        ("version", "40", version),
        ("category", "50", bindings.categories[&50]),
        ("issue", "71", id),
    ] {
        assert_eq!(
            db::query!(
                "SELECT compasify_entity_id FROM external_entity_mappings
            WHERE connection_id={connection} AND source_entity_type={kind} AND source_id={source}"
            )
            .scalar::<i64>()
            .await?,
            Some(target)
        );
    }
    assert_eq!(
        db::query!("SELECT count(*) FROM comments WHERE issue_id={id}")
            .scalar::<i64>()
            .await?,
        Some(1)
    );
    assert_eq!(
        db::query!(
            "SELECT count(*) FROM sync_graph_content WHERE connection_id={connection}
        AND source_id=98 AND private_cipher IS NOT NULL AND comment_id IS NULL"
        )
        .scalar::<i64>()
        .await?,
        Some(1)
    );
    let vref = format!("version:{version}");
    assert_eq!(
        db::query!(
            "SELECT count(*) FROM issue_custom_field_values v JOIN sync_graph_fields f
        ON v.custom_field_id=f.field_id JOIN custom_fields c ON c.id=f.field_id
        WHERE v.issue_id={id} AND f.connection_id={connection} AND CASE f.source_id
        WHEN 1 THEN v.value_text='preserve whitespace' AND c.field_type='short_text'
        WHEN 2 THEN v.value_text='paragraph'||chr(10)||'next' AND c.field_type='paragraph'
        WHEN 3 THEN v.value_text='https://example.invalid/item' AND c.field_type='url'
        WHEN 4 THEN v.value_json='9007199254740993'::jsonb AND v.value_text='9007199254740993' AND c.field_type='number'
        WHEN 5 THEN v.value_json='12.3400'::jsonb AND v.value_text='12.3400' AND v.value_number=12.34
        WHEN 6 THEN v.value_date='2024-02-29T00:00:00Z'::timestamptz AND c.field_type='date'
        WHEN 7 THEN v.value_json=jsonb_build_array('beta','alpha') AND c.field_type='multi_select'
        WHEN 8 THEN v.value_json='false'::jsonb AND c.field_type='checkbox'
        WHEN 9 THEN v.value_text='88' AND c.field_type='single_select'
        WHEN 10 THEN v.value_json=to_jsonb({user}::bigint) AND c.field_type='user_picker'
        WHEN 11 THEN v.value_text={vref}
        WHEN 12 THEN v.value_text='redmine-file:90'
        WHEN 13 THEN v.value_number=70 AND c.field_type='number'
        ELSE false END"
        )
        .scalar::<i64>()
        .await?,
        Some(13)
    );
    Ok(())
}
