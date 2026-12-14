//! Exercise the real file importer and its private evidence, without network I/O.
use std::collections::BTreeSet;

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::sync::{
    jira::relink::{Relink, candidates},
    wizard::Actor,
};
use app::models::{ImportJob, ImportJobStatus, IssueSecurityLevel, IssueSecurityScheme, Project, User};
use laravel::{db, model::create, testing::prelude::*};

const SITE: &str = "https://jira.example.test/context/";

struct Fixture {
    owner: User,
    actor: Actor,
    connection: i64,
    project: i64,
}

impl Fixture {
    async fn new(app: &Application) -> laravel::Result<Self> {
        let owner = User::factory().create().await?;
        let org = create_organization_with_defaults(&owner, "Jira receipt tests", None).await?;
        let actor = Actor {
            user: owner.id as i64,
            org: org.id as i64,
        };

        app.post("/projects")
            .acting_as(&owner)
            .json(json!({"key":"IMP","name":"File destination","template":"scrum"}))
            .await
            .assert_redirect();
        let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("IMP"))
            .await?
            .or_abort(404)?
            .id as i64;
        let installation = super::sync_apps::grant(actor, "jira", Some(project)).await?;
        let org = actor.org;
        let user = actor.user;
        let site = SITE;
        let connection = db::query!(
            "INSERT INTO sync_connections(organization_id,provider,instance_fingerprint,can_read,can_write,created_by)
            VALUES({org},'jira',encode(sha256(convert_to({site},'UTF8')),'hex'),true,false,{user}) RETURNING id"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        db::query!(
            "INSERT INTO sync_app_links(connection_id,installation,generation,scope,targets)
            SELECT {connection},installation,generation,scope,jsonb_build_object(scope::text,revision)
            FROM sync_app_effective({org},'sync-jira',{project}) WHERE installation={installation}"
        )
        .statement()
        .await?;
        Ok(Self {
            owner,
            actor,
            connection,
            project,
        })
    }

    async fn import(&self, app: &Application, source: &str, payload: &str) -> laravel::Result<ImportJob> {
        app.post("/admin/importer")
            .acting_as(&self.owner)
            .json(json!({"source_type":source,"payload":payload,
                "mapping_config":{"site":SITE,"source_project":7,"source_id":91,"issue_id":1}}))
            .await
            .assert_created();
        let job = ImportJob::query()
            .filter(ImportJob::organization_id.eq(self.actor.org as u64))
            .order_by(ImportJob::id.desc())
            .first()
            .await?
            .or_abort(404)?;
        assert_eq!(job.status, ImportJobStatus::Completed);
        let public = job.summary.to_string();
        assert!(!public.contains(SITE) && !public.contains("fingerprint") && !public.contains("source_id"));
        Ok(job)
    }

    async fn scan(&self, ids: &[&str]) -> laravel::Result<Vec<Relink>> {
        let requested = ids.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>();
        db::transaction(async |_| candidates(self.actor, self.connection, SITE, 7, self.project, &requested).await)
            .await
    }
}

fn json_issue() -> String {
    json!({"issues":[{"key":"OLD-3","id":"91","self":format!("{SITE}rest/api/2/issue/91"),
        "fields":{"project":{"id":7,"key":"IMP","self":format!("{SITE}rest/api/2/project/7")},
        "summary":"Imported task"}}]})
    .to_string()
}

fn blocked(result: laravel::Result<Vec<Relink>>, status: u16) {
    assert_eq!(result.unwrap_err().status().as_u16(), status);
}

#[laravel::test(app = app::testing::create)]
async fn jira_live_relink_real_import_receipts_use_ids_not_display_keys(app: Application) -> laravel::Result<()> {
    let f = Fixture::new(&app).await?;
    let json_job = f.import(&app, "jira_json", &json_issue()).await?;
    let csv = format!(
        "Issue key,Project key,Summary,Issue id,Project id,Self\nOLD-2,IMP,Second,81,7,{SITE}rest/api/2/issue/81\n"
    );
    let csv_job = f.import(&app, "jira_csv", &csv).await?;
    assert_eq!(json_job.summary["key_map"]["OLD-3"], "IMP-1");
    assert_eq!(csv_job.summary["key_map"]["OLD-2"], "IMP-2");
    let rows = f.scan(&["91", "81", "77"]).await?;
    assert_eq!(rows.len(), 2);
    let project = f.project;
    for (row, job, source, native) in [
        (&rows[0], csv_job.id, "81", "IMP-2"),
        (&rows[1], json_job.id, "91", "IMP-1"),
    ] {
        assert_eq!(row.job_id, job as i64);
        assert_eq!(row.source_id, source);
        assert_eq!(
            db::query!("SELECT id FROM issues WHERE project_id={project} AND key={native}")
                .scalar::<i64>()
                .await?,
            Some(row.issue_id)
        );
    }
    assert_eq!(f.scan(&["81", "91"]).await?, rows);
    assert!(f.scan(&["3"]).await?.is_empty());
    app.assert_database_empty("external_entity_mappings").await;
    app.assert_database_empty("sync_catalog_entries").await;
    let ids = BTreeSet::from(["91".to_owned()]);
    blocked(
        candidates(f.actor, f.connection, "https://jira.example.test/", 7, project, &ids).await,
        404,
    );
    blocked(candidates(f.actor, f.connection, SITE, 8, project, &ids).await, 409);
    let other = User::factory().create().await?;
    let outsider = Actor {
        org: f.actor.org,
        user: other.id as i64,
    };
    blocked(candidates(outsider, f.connection, SITE, 7, project, &ids).await, 403);
    let target = rows[1].issue_id;
    let connection = f.connection;
    db::query!(
        "INSERT INTO sync_catalog_entries
        (connection_id,source_kind,source_id,project_id,issue_id,payload_cipher)
        VALUES ({connection},'issue','92',{project},{target},'fixture')"
    )
    .statement()
    .await?;
    blocked(f.scan(&["91"]).await, 409);
    assert!(f.scan(&[]).await?.is_empty());
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn jira_live_relink_incomplete_source_does_not_break_import_or_permit_creation(
    app: Application,
) -> laravel::Result<()> {
    let f = Fixture::new(&app).await?;
    let csv = format!(
        "Issue key,Project key,Summary,Issue id,Issue id,Project id,Self\nOLD-3,IMP,Duplicate,91,92,7,{SITE}rest/api/2/issue/91\n"
    );
    f.import(&app, "jira_csv", &csv).await?;
    f.import(&app, "jira_json", &json_issue().replace("issue/91", "issue/92"))
        .await?;
    f.import(
        &app,
        "jira_json",
        r#"{"issues":[{"key":"IMP-77","summary":"Key only"}]}"#,
    )
    .await?;
    let duplicate = json_issue().replace(r#""id":"91""#, r#""id":"77","id":"91""#);
    f.import(&app, "jira_json", &duplicate).await?;
    app.assert_database_count("issues", 4).await;
    assert_eq!(
        db::query!("SELECT count(*) FROM jira_import_evidence WHERE source_id IS NULL")
            .scalar::<i64>()
            .await?,
        Some(4)
    );
    blocked(f.scan(&["91"]).await, 409);
    blocked(f.scan(&["999"]).await, 409);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn jira_live_relink_duplicates_and_changed_job_status_block_creation(app: Application) -> laravel::Result<()> {
    let f = Fixture::new(&app).await?;
    let job = f.import(&app, "jira_json", &json_issue()).await?.id as i64;
    db::query!("UPDATE import_jobs SET status='failed' WHERE id={job}")
        .update()
        .await?;
    blocked(f.scan(&["91"]).await, 409);
    db::query!("UPDATE import_jobs SET status='completed' WHERE id={job}")
        .update()
        .await?;
    assert_eq!(f.scan(&["91"]).await?.len(), 1);
    f.import(&app, "jira_json", &json_issue().replace("OLD-3", "RENAMED-4"))
        .await?;
    blocked(f.scan(&["91"]).await, 409);
    app.assert_database_count("issues", 2).await;
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn jira_live_relink_rechecks_acl_key_drift_and_pre_receipt_jobs(app: Application) -> laravel::Result<()> {
    let f = Fixture::new(&app).await?;
    let job = f.import(&app, "jira_json", &json_issue()).await?.id as i64;
    let target = f.scan(&["91"]).await?[0].issue_id;
    let scheme = create!(IssueSecurityScheme {
        organization_id: f.actor.org as u64,
        name: "Restricted"
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "No viewers",
        is_default: false
    })
    .await?
    .id as i64;
    db::query!("UPDATE issues SET security_level_id={level} WHERE id={target}")
        .update()
        .await?;
    blocked(f.scan(&["91"]).await, 404);
    db::query!("UPDATE issues SET security_level_id=NULL,key='IMP-999' WHERE id={target}")
        .update()
        .await?;
    blocked(f.scan(&["91"]).await, 409);
    db::query!("UPDATE issues SET key='IMP-1' WHERE id={target}")
        .update()
        .await?;
    // Simulate an otherwise intact pre-migration job. The key_map alone must
    // neither select a target nor let the wizard create another issue.
    db::query!("DELETE FROM jira_import_evidence WHERE job_id={job}")
        .statement()
        .await?;
    blocked(f.scan(&["91"]).await, 409);
    Ok(())
}
