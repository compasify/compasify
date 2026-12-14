//! A preview exercises a bounded sample, never live issue data. Even a valid
//! development archive receives no service, database or HTTP callback.
use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    app: String,
    organization_id: i64,
    revision: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    app: String,
    organization_id: i64,
    revision: i64,
    install: bool,
}
#[derive(db::FromRow)]
struct Row {
    archive: String,
    digest: String,
    installed: bool,
}

async fn select(user: &User, app: &str, org: i64, revision: i64) -> laravel::Result<Row> {
    let epoch = epoch().await?;
    let actor = user.id as i64;
    abort_unless(org > 0 && revision > 0, 422)?;
    db::query!(
        "SELECT m.id FROM organization_members m JOIN users u ON u.id=m.user_id
        WHERE m.organization_id={org} AND m.user_id={actor} AND m.role IN ('owner','admin')
        AND u.active_organization_id={org} AND u.suspended_at IS NULL AND u.auth_source<>'agent'
        FOR SHARE OF m,u"
    )
    .scalar::<i64>()
    .await?
    .or_abort(403)?;
    db::query!(
        "SELECT d.archive,d.digest,d.installed FROM app_dev_packages d
        JOIN users u ON u.id=d.actor AND u.is_super_admin AND u.suspended_at IS NULL AND u.auth_source<>'agent'
        WHERE d.org={org} AND d.app={app} AND d.revision={revision} AND d.epoch={epoch}
        FOR UPDATE OF d FOR SHARE OF u"
    )
    .select_as::<Row>()
    .await?
    .into_iter()
    .next()
    .or_abort(409)
}

fn validate_row(app: &str, row: &Row) -> laravel::Result<cpk::Development> {
    let package = parse(&row.archive)?;
    abort_unless(package.manifest.id == app && package.digest == row.digest, 409)?;
    Ok(package)
}

pub async fn install(user: &User, input: Value) -> laravel::Result<()> {
    let Change {
        app,
        organization_id: org,
        revision,
        install,
    } = serde_json::from_value(input).map_err(|_| laravel::abort(422))?;
    db::transaction(async |_| {
        let row = select(user, &app, org, revision).await?;
        if install {
            let package = validate_row(&app, &row)?;
            validate(&package.component).await?;
        }
        db::query!(
            "UPDATE app_dev_packages SET installed={install},revision=nextval('app_revision')
            WHERE app={app} AND org={org} AND revision={revision} RETURNING revision"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        db::query!("DELETE FROM app_dev_frames WHERE org={org} AND app={app}")
            .statement()
            .await?;
        audit(
            user.id as i64,
            Some(org),
            Some(&app),
            Some(&row.digest),
            if install { "installed" } else { "removed" },
        )
        .await
    })
    .await
}

#[cfg(feature = "wasm-apps")]
async fn run(bytes: &[u8]) -> laravel::Result<usize> {
    use app_runtime_wasm::{Command, Input};
    let input = Input {
        issue_id: 1,
        actor_id: 1,
        operation_key: "starter-list".into(),
        command: Command::List { cursor: None },
    };
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    drop(rx);
    let result = app_runtime_wasm::invoke(bytes, &cpk::digest(bytes), input, tx)
        .await
        .map_err(|_| laravel::abort(422))?;
    // Never extrapolate synthetic ids to the active organization.
    Ok(result.cases.len())
}
#[cfg(not(feature = "wasm-apps"))]
async fn run(_: &[u8]) -> laravel::Result<usize> {
    Err(laravel::abort(403))
}

pub async fn preview(user: &User, input: Value, origin: Option<String>) -> laravel::Result<Value> {
    let Selection {
        app,
        organization_id: org,
        revision,
    } = serde_json::from_value(input).map_err(|_| laravel::abort(422))?;
    db::transaction(async |_| {
        let row = select(user, &app, org, revision).await?;
        abort_unless(row.installed, 403)?;
        let package = validate_row(&app, &row)?;
        let count = run(&package.component).await?;
        let actor = user.id as i64;
        let panel = if package.panel.is_some() {
            let base = origin.or_abort(503)?;
            let token = hex::encode(rand::random::<[u8; 32]>());
            let hash = cpk::digest(token.as_bytes());
            db::query!("DELETE FROM app_dev_frames WHERE expires_at<clock_timestamp()")
                .statement()
                .await?;
            db::query!(
                "INSERT INTO app_dev_frames(token_hash,app,org,actor,revision,expires_at)
                VALUES({hash},{app},{org},{actor},{revision},clock_timestamp()+interval '60 seconds')"
            )
            .statement()
            .await?;
            Some(format!("{base}/apps/development/frame/{token}"))
        } else {
            None
        };
        audit(actor, Some(org), Some(&app), Some(&row.digest), "preview").await?;
        Ok(json!({"message":format!("DEV · List: {count}"),"panel":panel}))
    })
    .await
}

/// The no-cookie frame request consumes a short-lived capability exactly once.
/// It is tied to both admin roles, the current build and the active tenant.
pub async fn asset(token: &str) -> laravel::Result<Vec<u8>> {
    abort_unless(valid_digest(token), 404)?;
    let hash = cpk::digest(token.as_bytes());
    db::transaction(async |_|{
        let epoch=epoch().await?;
        let archive=db::query!("DELETE FROM app_dev_frames f USING app_dev_packages d, users viewer, users uploader, organization_members m
            WHERE f.token_hash={hash} AND f.expires_at>clock_timestamp() AND d.app=f.app AND d.org=f.org
            AND d.installed AND d.revision=f.revision AND d.epoch={epoch} AND d.has_panel
            AND viewer.id=f.actor AND viewer.active_organization_id=f.org AND viewer.suspended_at IS NULL AND viewer.auth_source<>'agent'
            AND m.organization_id=f.org AND m.user_id=f.actor AND m.role IN ('owner','admin')
            AND uploader.id=d.actor AND uploader.is_super_admin AND uploader.suspended_at IS NULL AND uploader.auth_source<>'agent'
            RETURNING d.archive").scalar::<String>().await?.or_abort(404)?;
        parse(&archive)?.panel.or_abort(404)
    }).await
}
