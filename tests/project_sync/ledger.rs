use app::actions::sync::{self, Domain, Inspection, Lease, Record, Request, Step, Target};
use app::jobs::sync_stream::{Delivery, Progress, Source, advance};
use app::models::{OrgRole, Organization, OrganizationMember, SyncCheckpoint, User};
use async_trait::async_trait;
use integration_sync::{Capabilities, Decision, Field, Key, Mode, Node, Visibility};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

async fn fixture(mode: Mode) -> laravel::Result<Request> {
    let owner = User::factory().create().await?;
    let slug = laravel::str::random(16);
    let org = create!(Organization {
        name: "Sync fixture",
        slug: &slug,
        created_by: owner.id
    })
    .await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: owner.id,
        role: OrgRole::Owner,
        joined_at: laravel::now(),
    })
    .await?;
    let actor_id = owner.id as i64;
    let organization_id = org.id as i64;
    let connection_id = sync::connect(
        actor_id,
        organization_id,
        "sample",
        "ledger-unit",
        Capabilities {
            read: true,
            write: mode == Mode::Bidirectional,
        },
    )
    .await?;
    let revision_id = sync::revise(actor_id, organization_id, connection_id, &json!({})).await?;
    Ok(Request {
        actor_id,
        organization_id,
        connection_id,
        revision_id,
        scope: "project:7".into(),
        mode,
    })
}

fn node(kind: &str) -> Node {
    Node {
        key: Key::global(kind, 7),
        version: "v1".into(),
        updated_at: Some("2026-12-13T00:00:00Z".parse().unwrap()),
        fields: [("name".to_owned(), Field::Text("fixture".into()))].into(),
        visibility: Visibility::Public,
    }
}

fn step(node: &Node, position: i64) -> Step<'_> {
    Step {
        position,
        node,
        cursor: if position % 2 == 0 { "next" } else { "initial" },
    }
}

/// Real, tenant-scoped domain rows without involving project provisioning or notifications.
/// This adapter exists only in the integration-test binary, not in any production route.
enum FixtureDomain {
    Normal,
    FailAfterInsert,
    ForeignOrganization(i64),
}

#[derive(db::FromRow)]
struct Category {
    organization_id: i64,
    version: String,
}

#[async_trait]
impl Domain for FixtureDomain {
    async fn inspect(&self, request: &Request, node: &Node, mapped: Option<&Target>) -> laravel::Result<Inspection> {
        let org = request.organization_id;
        let record = if let Some(target) = mapped {
            let id = target.id;
            db::query!(
                "SELECT c.organization_id, md5(to_jsonb(c)::text) AS version
                 FROM project_categories c WHERE c.organization_id = {org} AND c.id = {id} FOR UPDATE"
            )
            .select_one_as::<Category>()
            .await?
            .map(|category| Record {
                organization_id: match self {
                    Self::ForeignOrganization(other) => *other,
                    _ => category.organization_id,
                },
                target: target.clone(),
                version: category.version,
            })
        } else {
            None
        };
        Ok(Inspection {
            permitted: node.visibility == Visibility::Public && request.scope.starts_with("project:"),
            record,
        })
    }

    async fn write(&self, request: &Request, node: &Node, mapped: Option<&Target>) -> laravel::Result<Target> {
        let org = request.organization_id;
        let description = node.checksum();
        let id = if let Some(target) = mapped {
            let id = target.id;
            db::query!(
                "UPDATE project_categories SET description = {description}, updated_at = clock_timestamp()
                 WHERE id = {id} AND organization_id = {org} RETURNING id"
            )
            .scalar::<i64>()
            .await?
            .unwrap()
        } else {
            // Different names on every attempt: the target's uniqueness constraint must
            // not be what prevents duplicate writes.
            let name = laravel::str::random(24);
            db::query!(
                "INSERT INTO project_categories (organization_id, name, description, created_at, updated_at)
                 VALUES ({org}, {name}, {description}, clock_timestamp(), clock_timestamp()) RETURNING id"
            )
            .scalar::<i64>()
            .await?
            .unwrap()
        };
        if matches!(self, Self::FailAfterInsert) {
            return Err(laravel::abort(500));
        }
        Ok(Target {
            kind: "project_category".into(),
            id,
        })
    }
}

async fn targets(request: &Request) -> laravel::Result<i64> {
    let org = request.organization_id;
    Ok(
        db::query!("SELECT count(*) FROM project_categories WHERE organization_id = {org}")
            .scalar::<i64>()
            .await?
            .unwrap(),
    )
}

async fn apply(lease: &Lease, item: &Node, position: i64) -> laravel::Result<Decision> {
    sync::apply(&FixtureDomain::Normal, lease, &step(item, position)).await
}

struct Demo;

#[async_trait]
impl Source for Demo {
    async fn next(&self, _: &Request, point: &SyncCheckpoint) -> laravel::Result<Delivery> {
        let items = ["project", "issue", "comment"];
        Ok(match items.get(point.position as usize) {
            Some(kind) => Delivery::Item {
                node: node(kind),
                cursor: format!("after:{kind}"),
            },
            None => Delivery::VerifiedEnd,
        })
    }
}

#[laravel::test(app = app::testing::create)]
async fn worker_keeps_same_id_different_kinds_and_one_shot_cutover(_app: Application) -> laravel::Result<()> {
    let req = fixture(Mode::Cutover).await?;
    let domain = FixtureDomain::Normal;
    for kind in ["project", "issue", "comment"] {
        assert_eq!(sync::preview(&domain, &req, &node(kind)).await?, Decision::Create);
    }
    assert_eq!(targets(&req).await?, 0);
    let lease = sync::start(&req).await?;
    assert!(sync::start(&req).await.is_err());
    for kind in ["project", "issue", "comment"] {
        assert_eq!(advance(&lease, &Demo, &domain).await?, Progress::Item(Decision::Create));
        assert_eq!(sync::preview(&domain, &req, &node(kind)).await?, Decision::Unchanged);
    }
    assert_eq!(targets(&req).await?, 3);
    assert_eq!(
        sync::checkpoint(&lease).await?.cursor_token,
        Some("after:comment".into())
    );
    assert_eq!(advance(&lease, &Demo, &domain).await?, Progress::Completed);
    assert!(sync::start(&req).await.is_err());
    assert!(sync::checkpoint(&lease).await.is_err());
    let actor = req.actor_id;
    let run = lease.run_id;
    assert_eq!(
        db::query!(
            "SELECT count(*) FROM audit_logs WHERE category = 'sync' AND actor_id = {actor} AND target_id = {run}"
        )
        .scalar::<i64>()
        .await?,
        Some(1)
    );
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn rollback_gap_retry_ack_and_permission_recheck(_app: Application) -> laravel::Result<()> {
    let req = fixture(Mode::Mirror).await?;
    let lease = sync::start(&req).await?;
    let issue = node("issue");
    assert!(apply(&lease, &issue, 2).await.is_err());
    assert!(
        sync::apply(&FixtureDomain::FailAfterInsert, &lease, &step(&issue, 1))
            .await
            .is_err()
    );
    assert_eq!(targets(&req).await?, 0);
    assert_eq!(sync::checkpoint(&lease).await?.position, 0);
    let run = lease.run_id;
    assert_eq!(
        db::query!("SELECT count(*) FROM external_entity_mappings WHERE last_run_id = {run}")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    assert!(apply(&lease, &node("project"), 1).await.is_err());
    assert!(sync::stop(&lease, 0, true).await.is_err());
    let mut private = issue.clone();
    private.visibility = Visibility::Restricted([Key::global("user", 1)].into());
    assert_eq!(apply(&lease, &private, 1).await?, Decision::Error);
    assert_eq!(sync::checkpoint(&lease).await?.position, 0);
    assert_eq!(apply(&lease, &issue, 1).await?, Decision::Create);
    assert_eq!(apply(&lease, &issue, 1).await?, Decision::Unchanged);
    assert!(apply(&lease, &node("comment"), 1).await.is_err());
    let repeated = Step {
        position: 2,
        node: &issue,
        cursor: "initial",
    };
    assert!(sync::apply(&FixtureDomain::Normal, &lease, &repeated).await.is_err());
    assert_eq!(
        db::query!("SELECT count(*) FROM sync_item_results WHERE run_id = {run}")
            .scalar::<i64>()
            .await?,
        Some(3)
    );
    let actor = req.actor_id;
    let org = req.organization_id;
    db::query!("UPDATE organization_members SET role = 'member' WHERE user_id = {actor} AND organization_id = {org}")
        .update()
        .await?;
    assert!(apply(&lease, &node("comment"), 2).await.is_err());
    assert!(sync::checkpoint(&lease).await.is_err());
    assert_eq!(targets(&req).await?, 1);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn expired_worker_resumes_at_committed_prefix_and_stale_revision_is_rejected(
    _app: Application,
) -> laravel::Result<()> {
    let req = fixture(Mode::Mirror).await?;
    let mut writable = req.clone();
    writable.mode = Mode::Bidirectional;
    assert!(sync::start(&writable).await.is_err());
    let old = sync::start(&req).await?;
    let issue = node("issue");
    assert_eq!(apply(&old, &issue, 1).await?, Decision::Create);
    let connection = req.connection_id;
    db::query!("UPDATE sync_checkpoints SET lease_until = clock_timestamp() - interval '1 second' WHERE connection_id = {connection}").update().await?;
    let lease = sync::start(&req).await?;
    assert!(lease.generation > old.generation);
    assert!(apply(&old, &issue, 2).await.is_err());
    assert_eq!(sync::checkpoint(&lease).await?.position, 1);
    assert_eq!(apply(&lease, &issue, 2).await?, Decision::Unchanged);
    sync::revise(req.actor_id, req.organization_id, connection, &json!({"roles":[]})).await?;
    assert!(apply(&lease, &node("comment"), 3).await.is_err());
    assert_eq!(targets(&req).await?, 1);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn chronological_replay_target_drift_and_deletion_do_not_overwrite(_app: Application) -> laravel::Result<()> {
    let req = fixture(Mode::Mirror).await?;
    let lease = sync::start(&req).await?;
    let mut issue = node("issue");
    assert_eq!(apply(&lease, &issue, 1).await?, Decision::Create);
    let mut latest = issue.clone();
    latest.updated_at = Some("2026-12-13T02:00:00Z".parse().unwrap());
    latest.version = "v3".into();
    assert_eq!(apply(&lease, &latest, 2).await?, Decision::Unchanged);
    assert_eq!(apply(&lease, &issue, 3).await?, Decision::Unchanged);
    issue.fields.insert("new".into(), Field::Bool(true));
    issue.updated_at = Some("2026-12-13T01:00:00Z".parse().unwrap());
    issue.version = "v2".into();
    assert_eq!(apply(&lease, &issue, 4).await?, Decision::Conflict);
    issue.updated_at = Some("2026-12-13T03:00:00Z".parse().unwrap());
    issue.version = "v4".into();
    assert_eq!(apply(&lease, &issue, 4).await?, Decision::Update);
    let org = req.organization_id;
    db::query!("UPDATE project_categories SET description = 'locally changed' WHERE organization_id = {org}")
        .update()
        .await?;
    assert_eq!(apply(&lease, &issue, 5).await?, Decision::Conflict);
    db::query!("DELETE FROM project_categories WHERE organization_id = {org}")
        .delete()
        .await?;
    assert_eq!(apply(&lease, &issue, 5).await?, Decision::Conflict);
    assert_eq!(sync::checkpoint(&lease).await?.position, 4);
    assert_eq!(targets(&req).await?, 0);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn two_tenants_and_ambiguous_reverse_author_identity(_app: Application) -> laravel::Result<()> {
    let a = fixture(Mode::Bidirectional).await?;
    let b = fixture(Mode::Mirror).await?;
    let first = sync::start(&a).await?;
    let second = sync::start(&b).await?;
    let author = node("author");
    assert_eq!(apply(&first, &author, 1).await?, Decision::Create);
    assert_eq!(apply(&second, &author, 1).await?, Decision::Create);
    let mut forged = b.clone();
    forged.connection_id = a.connection_id;
    assert!(sync::preview(&FixtureDomain::Normal, &forged, &author).await.is_err());
    assert!(
        sync::apply(
            &FixtureDomain::ForeignOrganization(b.organization_id),
            &first,
            &step(&node("issue"), 2)
        )
        .await
        .is_err()
    );
    assert_eq!(targets(&a).await?, 1);
    assert_eq!(targets(&b).await?, 1);
    let org = a.organization_id;
    let id = db::query!("SELECT id FROM project_categories WHERE organization_id = {org}")
        .scalar::<i64>()
        .await?
        .unwrap();
    let target = Target {
        kind: "project_category".into(),
        id,
    };
    assert_eq!(sync::reverse_target(&first, &target).await?.source_id, "7");
    assert!(sync::reverse_target(&second, &target).await.is_err());
    let connection = a.connection_id;
    db::query!(
        "INSERT INTO external_entity_mappings
         (connection_id, organization_id, source_entity_type, source_id, compasify_entity_type, compasify_entity_id,
          source_version, checksum, target_version, last_run_id)
         SELECT connection_id, organization_id, source_entity_type, '8', compasify_entity_type, compasify_entity_id,
                source_version, checksum, target_version, last_run_id
         FROM external_entity_mappings WHERE connection_id = {connection} AND source_entity_type = 'author'"
    )
    .statement()
    .await?;
    assert!(sync::reverse_target(&first, &target).await.is_err());
    Ok(())
}

async fn database_name() -> laravel::Result<String> {
    db::query!("SELECT current_database()::text")
        .scalar::<String>()
        .await?
        .or_abort(500)
}

async fn concurrent_delivery(
    lease: &Lease,
    item: &Node,
    ready: &tokio::sync::Barrier,
) -> laravel::Result<(i32, Decision)> {
    db::transaction(async |_| {
        let pid = db::query!("SELECT pg_backend_pid()").scalar::<i32>().await?.unwrap();
        ready.wait().await;
        Ok((pid, apply(lease, item, 1).await?))
    })
    .await
}

/// refresh_database() normally pins a single uncommitted connection. Open a separate
/// application against its already-migrated, exclusively leased slot (never the base
/// database). Both workers then have their own real PostgreSQL transaction and commit.
#[laravel::test(app = app::testing::create)]
async fn concurrent_workers_use_distinct_postgres_sessions(_app: Application) -> laravel::Result<()> {
    let slot = database_name().await?;
    let connection = db::default_connection()?;
    let laravel::config::database::Source::Url(base) = &connection.configuration().source else {
        panic!("ledger concurrency test requires a PostgreSQL DATABASE_URL");
    };
    let mut url = url::Url::parse(base).expect("PostgreSQL test URL");
    let prefix = format!("{}_", url.path().trim_start_matches('/'));
    assert!(
        slot.strip_prefix(&prefix)
            .is_some_and(|suffix| suffix.parse::<u32>().is_ok()),
        "expected an isolated Laravel test slot"
    );
    url.set_path(&format!("/{slot}"));
    // The workers commit rows. Committing the slot's claim too makes the next test rebuild it.
    db::query!("COMMIT").statement().await?;
    let workers = Application::configure()
        .replace_env(laravel::config::Env::default())
        .with_envs([
            ("APP_ENV", "testing"),
            ("DATABASE_URL", url.as_str()),
            ("DB_MAX_CONNECTIONS", "4"),
            ("BCRYPT_ROUNDS", "4"),
        ])
        .create();
    workers.boot().await?;
    workers
        .scope(async || {
            assert_eq!(database_name().await?, slot);
            let req = fixture(Mode::Mirror).await?;
            let lease = sync::start(&req).await?;
            let item = node("project");
            let ready = tokio::sync::Barrier::new(2);
            let (left, right) = tokio::time::timeout(std::time::Duration::from_secs(15), async {
                tokio::join!(
                    concurrent_delivery(&lease, &item, &ready),
                    concurrent_delivery(&lease, &item, &ready)
                )
            })
            .await
            .expect("workers deadlocked");
            let (pid_a, a) = left?;
            let (pid_b, b) = right?;
            assert_ne!(pid_a, pid_b);
            assert!(matches!(
                (a, b),
                (Decision::Create, Decision::Unchanged) | (Decision::Unchanged, Decision::Create)
            ));
            assert_eq!(apply(&lease, &item, 1).await?, Decision::Unchanged);
            assert_eq!(targets(&req).await?, 1);
            let run = lease.run_id;
            assert_eq!(
                db::query!("SELECT count(*) FROM sync_item_results WHERE run_id = {run}")
                    .scalar::<i64>()
                    .await?,
                Some(1)
            );
            assert_eq!(
                db::query!("SELECT count(*) FROM external_entity_mappings WHERE last_run_id = {run}")
                    .scalar::<i64>()
                    .await?,
                Some(1)
            );
            let org = req.organization_id;
            let actor = req.actor_id;
            db::query!("DELETE FROM organizations WHERE id = {org}")
                .delete()
                .await?;
            db::query!("DELETE FROM users WHERE id = {actor}").delete().await?;
            Ok(())
        })
        .await
}
