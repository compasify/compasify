use super::*;

pub(super) async fn serialize() -> laravel::Result<()> {
    // One limit across all nodes. Order: requester, admission, app, signer.
    db::query!("SELECT pg_advisory_xact_lock(131315,0)").statement().await?;
    Ok(())
}

pub(super) async fn lock(app: &str) -> laravel::Result<()> {
    abort_unless(canonical_id(app).as_deref() == Ok(app), 422)?;
    db::query!("SELECT pg_advisory_xact_lock(131313,hashtext({app}))")
        .statement()
        .await?;
    Ok(())
}

pub(super) fn hash(input: &str) -> laravel::Result<&str> {
    input
        .strip_prefix("sha256:")
        .filter(|s| valid_digest(s))
        .ok_or_else(|| laravel::abort(422))
}

pub(super) async fn publisher(key: &str) -> laravel::Result<String> {
    db::query!("SELECT publisher FROM app_signers WHERE public_key={key} AND NOT revoked FOR SHARE")
        .scalar::<String>()
        .await?
        .or_abort(409)
}

pub(super) struct Audit {
    actor: i64,
    source: &'static str,
    pub action: String,
    pub app: Option<String>,
    pub version: Option<String>,
    pub digest: Option<String>,
    pub publisher: Option<String>,
    pub public_key: Option<String>,
    pub reason: String,
}

impl Audit {
    pub fn new(actor: i64, source: Source, input: &Value) -> Self {
        let id = |field: &str| {
            input[field]
                .as_str()
                .filter(|v| canonical_id(v).as_deref() == Ok(*v))
                .map(str::to_owned)
        };
        let action = input["action"]
            .as_str()
            .filter(|s| s.len() <= 32 && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'))
            .unwrap_or("invalid")
            .into();
        let source = match source {
            Source::Session => "ui",
            Source::Cli => "cli",
            Source::Worker => "worker",
            _ => "unsupported",
        };
        Self {
            actor,
            source,
            action,
            app: id("app"),
            publisher: id("publisher"),
            public_key: input["public_key"]
                .as_str()
                .filter(|s| valid_digest(s))
                .map(str::to_owned),
            digest: input["digest"].as_str().and_then(|s| hash(s).ok()).map(str::to_owned),
            version: input["version"]
                .as_str()
                .filter(|s| s.len() <= 32 && s.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
                .map(str::to_owned),
            reason: String::new(),
        }
    }

    pub async fn record(&self, outcome: &str) -> laravel::Result<()> {
        let host = std::env::var("HOSTNAME")
            .or_else(|_| std::env::var("COMPUTERNAME"))
            .or_else(|_| std::fs::read_to_string("/etc/hostname"))
            .unwrap_or_else(|_| "local".into());
        let host = host.trim().chars().take(255).collect::<String>();
        let Self {
            actor,
            action,
            app,
            version,
            digest,
            publisher,
            public_key,
            reason,
            ..
        } = self;
        let actor = *actor;
        let source = self.source;
        let channel = CHANNEL;
        let scanner = if self.app.as_deref() == Some(super::super::egress::APP) {
            super::super::egress::SCANNER
        } else {
            SCANNER
        };
        let policy = POLICY;
        db::query!(
            "INSERT INTO app_package_audit(actor,source,host,action,outcome,app,version,digest,publisher,
                public_key,channel,scanner,policy,reason)
            VALUES({actor},{source},{host},{action},{outcome},{app},{version},{digest},{publisher},{public_key},
                {channel},{scanner},{policy},{reason})"
        )
        .statement()
        .await?;
        Ok(())
    }
}

#[derive(Deserialize, Serialize)]
pub(super) struct Entry {
    pub app: String,
    pub version: String,
    pub digest: String,
    pub publisher: String,
    pub public_key: String,
    pub state: String,
    pub scanner: String,
    pub policy: String,
    pub channel: String,
    pub reason: String,
    pub uploader: i64,
    pub reviewer: Option<i64>,
    pub manifest: AppManifest,
    #[serde(skip_serializing)]
    pub requested_by: Option<i64>,
    #[serde(skip_serializing)]
    pub disk: String,
    #[serde(skip_serializing)]
    pub storage_key: String,
}

pub(super) async fn find(app: &str, version: &str) -> laravel::Result<Option<Entry>> {
    let raw = db::query!("SELECT row_to_json(p)::text FROM app_packages p WHERE app={app} AND version={version}")
        .scalar::<String>()
        .await?;
    raw.map(|s| serde_json::from_str(&s).map_err(|_| laravel::abort(409)))
        .transpose()
}

pub(super) async fn show(app: &str, version: &str) -> laravel::Result<Value> {
    let entry = find(app, version).await?.or_abort(404)?;
    let prior = db::query!(
        "SELECT manifest::text FROM (
        SELECT r.manifest,1 AS priority,r.id FROM app_releases r WHERE app={app}
        UNION ALL SELECT manifest,2,id FROM app_packages WHERE app={app}
        AND version<>{version} AND state='approved') x ORDER BY priority,id DESC LIMIT 1"
    )
    .scalar::<String>()
    .await?;
    let mut view = json!(entry);
    view["http_supported"] = json!(super::super::egress::available(&entry.manifest));
    view["prior"] = prior
        .map(|s| serde_json::from_str::<Value>(&s))
        .transpose()
        .map_err(|_| laravel::abort(409))?
        .unwrap_or(Value::Null);
    Ok(view)
}

pub(super) async fn list() -> laravel::Result<Value> {
    #[derive(db::FromRow)]
    struct Name {
        app: String,
        version: String,
    }
    let raw = db::query!(
        "SELECT COALESCE(json_agg(x),'[]')::text FROM (
        SELECT publisher,public_key,revoked FROM app_signers ORDER BY publisher,public_key) x"
    )
    .scalar::<String>()
    .await?
    .or_abort(409)?;
    let keys: Value = serde_json::from_str(&raw).map_err(|_| laravel::abort(409))?;
    let mut entries = Vec::new();
    for row in db::query!(
        "SELECT app,version FROM app_packages
        ORDER BY (state IN ('pending','scanned')) DESC,id DESC LIMIT 64"
    )
    .select_as::<Name>()
    .await?
    {
        entries.push(show(&row.app, &row.version).await?);
    }
    Ok(json!({"keys":keys,"entries":entries}))
}
