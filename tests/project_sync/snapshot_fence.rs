use app::{actions::sync::snapshot::fence, models::User};
use laravel::{db, testing::prelude::*};
use tokio::sync::oneshot;

#[derive(Clone, Copy)]
struct Fixture {
    org: i64,
    actor: i64,
    project: i64,
    sibling: i64,
    issue: i64,
    file: i64,
    connection: i64,
    operation: i64,
}

async fn fixture() -> laravel::Result<Fixture> {
    let actor = User::factory().create().await?.id as i64;
    let slug = laravel::str::random(16);
    let org = db::query!(
        "INSERT INTO organizations(name,slug,created_by,created_at,updated_at)
        VALUES('Rehearsal',{slug},{actor},now(),now()) RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    let scheme = db::query!(
        "INSERT INTO permission_schemes(organization_id,name,created_at,updated_at)
        VALUES({org},'Synthetic',now(),now()) RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    let project = db::query!(
        "INSERT INTO projects(organization_id,key,name,permission_scheme_id,created_at,updated_at)
        VALUES({org},'DST','Target',{scheme},now(),now()) RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    let sibling = db::query!(
        "INSERT INTO projects(organization_id,key,name,permission_scheme_id,created_at,updated_at)
        VALUES({org},'OTHER','Non-target',{scheme},now(),now()) RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    let issue = db::query!(
        "WITH
        t AS (INSERT INTO issue_types(organization_id,name,slug,created_at,updated_at)
            VALUES({org},'Task','task',now(),now()) RETURNING id),
        s AS (INSERT INTO statuses(organization_id,name,slug,created_at,updated_at)
            VALUES({org},'Open','open',now(),now()) RETURNING id),
        p AS (INSERT INTO priorities(organization_id,name,slug,created_at,updated_at)
            VALUES({org},'Normal','normal',now(),now()) RETURNING id)
        INSERT INTO issues(organization_id,project_id,issue_type_id,status_id,priority_id,key,issue_number,
            summary,reporter_id,created_at,updated_at)
        SELECT {org},{project},t.id,s.id,p.id,'DST-1',1,'Before',{actor},now(),now() FROM t,s,p RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    let file = db::query!(
        "INSERT INTO attachments(issue_id,uploader_id,filename,storage_disk,storage_path,mime_type,size_bytes)
        VALUES({issue},{actor},'test.txt','sync-blob',{slug},'text/plain',3) RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    db::query!(
        "INSERT INTO sync_graph_blobs(storage_path,attachment_id,sha256,payload_cipher)
        VALUES({slug},{file},repeat('a',64),'opaque-before')"
    )
    .statement()
    .await?;
    let connection = db::query!(
        "INSERT INTO sync_connections(organization_id,provider,instance_fingerprint,can_read,can_write,created_by)
        VALUES({org},'redmine',repeat('b',64),true,false,{actor}) RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    db::query!(
        "INSERT INTO sync_checkpoints(connection_id,scope,position,cursor_token)
        VALUES({connection},'before',5,'p5')"
    )
    .statement()
    .await?;
    let operation = db::query!(
        "INSERT INTO sync_snapshot_runs(organization_id,connection_id,actor_id,snapshot_hash,instance_fingerprint,
        frozen_at,seal,graph_seal,expected_rows,state) VALUES({org},{connection},{actor},repeat('a',64),repeat('b',64),
        now(),repeat('c',64),repeat('d',64),1,'running') RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    db::query!(
        "INSERT INTO sync_snapshot_rows(operation_id,snapshot_hash,source_table,source_key,ordinal,payload_cipher)
        VALUES({operation},repeat('a',64),'issues',1,0,'opaque')"
    )
    .statement()
    .await?;
    Ok(Fixture {
        org,
        actor,
        project,
        sibling,
        issue,
        file,
        connection,
        operation,
    })
}

async fn edit(issue: i64, summary: &str) -> laravel::Result<()> {
    assert_eq!(
        db::query!("UPDATE issues SET summary={summary} WHERE id={issue}")
            .update()
            .await?,
        1
    );
    Ok(())
}

async fn read_summary(issue: i64) -> laravel::Result<String> {
    db::query!("SELECT summary FROM issues WHERE id={issue}")
        .scalar::<String>()
        .await?
        .or_abort(500)
}

async fn pg_pid() -> laravel::Result<i32> {
    db::query!("SELECT pg_backend_pid()")
        .scalar::<i32>()
        .await?
        .or_abort(500)
}

async fn drain(f: Fixture) -> laravel::Result<()> {
    let (written, writer) = oneshot::channel();
    let (attempt, waiting) = oneshot::channel::<i32>();
    let (captured, frozen) = oneshot::channel();
    let (checked, probe) = oneshot::channel();
    let prior = db::transaction(async move |_| {
        edit(f.issue, "Confirmed before freeze").await?;
        written.send(pg_pid().await?).unwrap();
        let freezer = waiting.await.unwrap();
        // Don't infer draining from sleep: observe the actual lock wait.
        while !db::query!("SELECT pg_backend_pid()=ANY(pg_blocking_pids({freezer}))")
            .scalar::<bool>()
            .await?
            .unwrap()
        {
            tokio::task::yield_now().await;
        }
        Ok(())
    });
    let freeze = db::transaction(async move |_| {
        let pid = pg_pid().await?;
        assert_ne!(pid, writer.await.unwrap());
        attempt.send(pid).unwrap();
        fence::acquire(f.org, f.connection, f.operation, &[f.project]).await?;
        captured.send(pid).unwrap();
        probe.await.unwrap();
        Ok(())
    });
    let racing = async move {
        let pid = frozen.await.unwrap();
        assert_ne!(pid, pg_pid().await.unwrap());
        assert!(edit(f.issue, "Raced uncommitted lock").await.is_err());
        checked.send(()).unwrap();
    };
    let (prior, freeze, ()) = tokio::join!(prior, freeze, racing);
    prior?;
    freeze
}

async fn restore(f: Fixture, other: Fixture) -> laravel::Result<()> {
    let (claimed, owner) = oneshot::channel();
    let (checked, probe) = oneshot::channel();
    let worker = db::transaction(async move |_| {
        let guard = fence::enter(f.org, f.connection, f.operation).await?;
        claimed.send(pg_pid().await?).unwrap();
        probe.await.unwrap();
        // Even an admitted worker may not touch unrelated project data.
        assert!(
            db::transaction(async |_| edit(other.issue, "out of scope").await)
                .await
                .is_err()
        );
        let body: laravel::Result<()> = db::transaction(async |_| {
            edit(f.issue, "Only the cutover").await.unwrap();
            assert_eq!(
                db::query!(
                    "UPDATE sync_checkpoints SET position=6,cursor_token='p6'
                WHERE connection_id={f.connection}"
                )
                .update()
                .await
                .unwrap(),
                1
            );
            assert_eq!(
                db::query!(
                    "UPDATE sync_graph_blobs SET payload_cipher='changed'
                WHERE attachment_id={f.file}"
                )
                .update()
                .await
                .unwrap(),
                1
            );
            db::query!(
                "INSERT INTO comments(issue_id,author_id,body_json,body_text,created_at,updated_at)
                VALUES({f.issue},{f.actor},'[]','transient',now(),now())"
            )
            .statement()
            .await
            .unwrap();
            Err(laravel::abort(409))
        })
        .await;
        assert!(body.is_err());
        guard.verify_restored().await?;
        db::query!("UPDATE sync_snapshot_runs SET state='restored' WHERE id={f.operation}")
            .update()
            .await?;
        Ok(())
    });
    let native = async move {
        assert_ne!(owner.await.unwrap(), pg_pid().await.unwrap());
        assert!(edit(f.issue, "While running").await.is_err());
        assert!(
            db::query!(
                "INSERT INTO comments(issue_id,author_id,body_json,body_text,created_at,updated_at)
            VALUES({f.issue},{f.actor},'[]','native',now(),now())"
            )
            .statement()
            .await
            .is_err()
        );
        assert!(
            db::query!("DELETE FROM sync_graph_blobs WHERE attachment_id={f.file}")
                .delete()
                .await
                .is_err()
        );
        assert!(
            db::query!("UPDATE sync_checkpoints SET position=9 WHERE connection_id={f.connection}")
                .update()
                .await
                .is_err()
        );
        assert!(
            db::query!("UPDATE issues SET organization_id={f.org},project_id={f.project},issue_number=2,key='DST-2' WHERE id={other.issue}")
                .update()
                .await
                .is_err()
        );
        edit(other.issue, "Other tenant committed").await.unwrap();
        assert_eq!(
            db::query!("UPDATE projects SET name='Sibling committed' WHERE id={f.sibling}")
                .update()
                .await
                .unwrap(),
            1
        );
        checked.send(()).unwrap();
    };
    let (result, ()) = tokio::join!(worker, native);
    result
}

async fn rehearsal() -> laravel::Result<()> {
    let f = fixture().await?;
    let other = fixture().await?;
    assert!(
        fence::acquire(f.org, f.connection, f.operation, &[other.project])
            .await
            .is_err()
    );
    drain(f).await?;
    assert_eq!(read_summary(f.issue).await?, "Confirmed before freeze");
    assert!(edit(f.issue, "Between transactions").await.is_err());
    // Wrong binding cannot reopen this run. A failed verification rolls back
    // the claim but not the previously committed freeze or backup.
    assert!(
        db::transaction(async |_| fence::enter(f.org, f.connection, other.operation).await)
            .await
            .is_err()
    );
    let mismatch = db::transaction(async |_| {
        let guard = fence::enter(f.org, f.connection, f.operation).await?;
        db::query!("UPDATE sync_graph_blobs SET payload_cipher='wrong' WHERE attachment_id={f.file}")
            .update()
            .await?;
        guard.verify_restored().await
    })
    .await;
    assert!(mismatch.is_err());
    assert!(edit(f.issue, "Unverified rollback").await.is_err());
    assert_eq!(
        db::query!(
            "SELECT count(*) FROM sync_snapshot_backup
        WHERE operation_id={f.operation} AND relation='sync_graph_blobs' AND image->>'payload_cipher'='opaque-before'"
        )
        .scalar::<i64>()
        .await?,
        Some(1)
    );
    restore(f, other).await?;
    assert_eq!(read_summary(f.issue).await?, "Confirmed before freeze");
    assert_eq!(read_summary(other.issue).await?, "Other tenant committed");
    assert_eq!(
        db::query!("SELECT name FROM projects WHERE id={f.sibling}")
            .scalar::<String>()
            .await?
            .as_deref(),
        Some("Sibling committed")
    );
    assert_eq!(
        db::query!("SELECT count(*) FROM comments WHERE issue_id={f.issue}")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    assert_eq!(
        db::query!("SELECT payload_cipher FROM sync_graph_blobs WHERE attachment_id={f.file}")
            .scalar::<String>()
            .await?
            .as_deref(),
        Some("opaque-before")
    );
    assert_eq!(
        db::query!("SELECT cursor_token FROM sync_checkpoints WHERE connection_id={f.connection} AND position=5")
            .scalar::<String>()
            .await?
            .as_deref(),
        Some("p5")
    );
    assert_eq!(
        db::query!("SELECT count(*) FROM sync_snapshot_backup WHERE operation_id={f.operation}")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    edit(f.issue, "Open after verification").await?;
    for data in [f, other] {
        db::query!("DELETE FROM issues WHERE id={data.issue}").delete().await?;
        db::query!("DELETE FROM projects WHERE organization_id={data.org}")
            .delete()
            .await?;
        db::query!("DELETE FROM organizations WHERE id={data.org}")
            .delete()
            .await?;
        db::query!("DELETE FROM users WHERE id={data.actor}").delete().await?;
    }
    Ok(())
}

/// Use only Laravel's exclusively leased, already-migrated test slot.
pub(super) async fn leased_database() -> laravel::Result<(String, url::Url)> {
    let slot = db::query!("SELECT current_database()::text")
        .scalar::<String>()
        .await?
        .unwrap();
    let connection = db::default_connection()?;
    let laravel::config::database::Source::Url(base) = &connection.configuration().source else {
        panic!("snapshot concurrency requires a PostgreSQL test URL");
    };
    let mut url = url::Url::parse(base).unwrap();
    let prefix = format!("{}_", url.path().trim_start_matches('/'));
    assert!(slot.strip_prefix(&prefix).is_some_and(|n| n.parse::<u32>().is_ok()));
    url.set_path(&format!("/{slot}"));
    // The workers commit rows. Committing the slot's claim too makes the next test rebuild it.
    db::query!("COMMIT").statement().await?;
    Ok((slot, url))
}

#[laravel::test(app = app::testing::create)]
async fn snapshot_two_sessions_drain_restore_and_reopen(_app: Application) -> laravel::Result<()> {
    let (slot, url) = leased_database().await?;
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
            assert_eq!(
                db::query!("SELECT current_database()::text").scalar::<String>().await?,
                Some(slot)
            );
            tokio::time::timeout(std::time::Duration::from_secs(30), rehearsal())
                .await
                .expect("snapshot session deadlock")
        })
        .await
}

#[laravel::test(app = app::testing::create)]
async fn unsupported_storage_rejects_before_freeze(_app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    db::query!("UPDATE attachments SET storage_disk='local' WHERE id={f.file}")
        .update()
        .await?;
    assert!(
        fence::acquire(f.org, f.connection, f.operation, &[f.project])
            .await
            .is_err()
    );
    edit(f.issue, "Still writable").await?;
    assert_eq!(
        db::query!("SELECT count(*) FROM sync_snapshot_slots WHERE operation_id={f.operation}")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn native_asset_upload_checks_fence_before_writing_to_disk(_app: Application) -> laravel::Result<()> {
    use app::{models::Page, services::docs::store_asset_bytes};
    use laravel::{storage, stream::TryStreamExt};
    let _disk = storage::fake("local")?;
    let f = fixture().await?;
    let id = db::query!(
        "INSERT INTO pages(organization_id,owned_by_id,created_by_id,slug,created_at,updated_at)
        VALUES({f.org},{f.actor},{f.actor},'isolated',now(),now()) RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    let page = Page::find_or_fail(id as u64).await?;
    fence::acquire(f.org, f.connection, f.operation, &[f.project]).await?;
    assert!(
        store_asset_bytes(&page, f.actor as u64, "blocked.txt", "text/plain", b"abc")
            .await
            .is_err()
    );
    let files: Vec<String> = storage::disk("local")?.all_files("pages").try_collect().await?;
    assert!(files.is_empty());
    db::transaction(async |_| {
        let guard = fence::enter(f.org, f.connection, f.operation).await?;
        guard.verify_restored().await?;
        db::query!("UPDATE sync_snapshot_runs SET state='restored' WHERE id={f.operation}")
            .update()
            .await?;
        Ok(())
    })
    .await?;
    let file = store_asset_bytes(&page, f.actor as u64, "allowed.txt", "text/plain", b"abc").await?;
    assert!(storage::disk("local")?.exists(&file.storage_path).await?);
    Ok(())
}
