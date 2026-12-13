//! The native projection, not just the incoming checksum, must still agree on
//! replay. Never repair a missing or locally modified target by overwriting it.
use super::*;
use crate::config::services::app_secret_cipher;

#[derive(db::FromRow)]
struct Existing {
    id: i64,
    page_id: Option<i64>,
    source_checksum: String,
    projection_checksum: Option<String>,
    private_cipher: Option<String>,
}

pub(super) struct Record {
    pub id: i64,
    pub existing: bool,
    pub page: Option<i64>,
}

impl Record {
    pub async fn claim(ctx: &Context, row: &Row<'_>, who: Author, issue: Option<i64>) -> laravel::Result<Self> {
        let connection = ctx.connection;
        let kind = row.kind;
        let source = row.id;
        let author = who.historical;
        let created = row.created;
        let (position, private) = match &row.entry {
            Entry::Journal(j) => (Some(j.position), j.private_notes),
            _ => (None, false),
        };
        let checksum = source_digest(private, row.raw)?;
        let aad = format!("redmine:private:{connection}:{source}:{author}");
        if let Some(old) = db::query!(
            "SELECT id,page_id,source_checksum,projection_checksum,private_cipher FROM sync_graph_content
             WHERE connection_id={connection} AND kind={kind} AND source_id={source} FOR UPDATE"
        )
        .select_one_as::<Existing>()
        .await?
        {
            abort_unless(
                old.source_checksum == checksum
                    && old.projection_checksum.as_deref() == Some(version(old.id).await?.as_str()),
                409,
            )?;
            if private {
                let original: Value = app_secret_cipher()
                    .map_err(|_| laravel::abort(503))?
                    .decrypt_json(&old.private_cipher.or_abort(409)?, aad.as_bytes())
                    .map_err(|_| laravel::abort(409))?;
                abort_unless(&original == row.raw, 409)?;
            }
            return Ok(Self {
                id: old.id,
                existing: true,
                page: old.page_id,
            });
        }
        let cipher = if private {
            Some(
                app_secret_cipher()
                    .map_err(|_| laravel::abort(503))?
                    .encrypt_json(row.raw, aad.as_bytes())
                    .map_err(|_| laravel::abort(503))?,
            )
        } else {
            None
        };
        let id = db::query!(
            "INSERT INTO sync_graph_content
             (connection_id,kind,source_id,author_id,created_on,source_checksum,issue_id,position,private_cipher)
             VALUES ({connection},{kind},{source},{author},{created},{checksum},{issue},{position},{cipher})
             ON CONFLICT DO NOTHING RETURNING id"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        Ok(Self {
            id,
            existing: false,
            page: None,
        })
    }

    pub async fn finish(&self) -> laravel::Result<()> {
        let id = self.id;
        let hash = version(id).await?;
        let n = db::query!(
            "UPDATE sync_graph_content SET projection_checksum={hash} WHERE id={id} AND projection_checksum IS NULL"
        )
        .update()
        .await?;
        abort_unless(n == 1, 409)
    }
}

// Hash the original and all related native state, including tombstones, sorted
// details and the encrypted file. Don't return potentially sensitive SQL data.
async fn version(id: i64) -> laravel::Result<String> {
    db::query!(
        "SELECT encode(sha256(convert_to(jsonb_build_array(
             to_jsonb(c)-'projection_checksum',to_jsonb(n),to_jsonb(w),to_jsonb(a),to_jsonb(b),
             (SELECT jsonb_agg(to_jsonb(d) ORDER BY d.id) FROM issue_activities d WHERE d.sync_content_id=c.id),
             (SELECT encode(sha256(convert_to(f.payload_cipher,'UTF8')),'hex')||f.sha256||f.storage_path
                FROM sync_graph_blobs f WHERE f.attachment_id=c.attachment_id OR f.asset_id=c.asset_id),
             CASE WHEN c.kind='wiki' THEN (SELECT jsonb_build_array(to_jsonb(p),
                (SELECT jsonb_agg(to_jsonb(pp) ORDER BY pp.id) FROM project_pages pp WHERE pp.page_id=p.id),
                (SELECT to_jsonb(v) FROM page_versions v WHERE v.page_id=p.id AND v.version_number=1),
                (SELECT jsonb_agg(to_jsonb(l) ORDER BY l.id) FROM page_logs l WHERE l.page_id=p.id AND l.entity_type IN ('page','issue')))
                FROM pages p WHERE p.id=c.page_id) END
        )::text,'UTF8')),'hex') FROM sync_graph_content c
         LEFT JOIN comments n ON n.id=c.comment_id LEFT JOIN worklogs w ON w.id=c.worklog_id
         LEFT JOIN attachments a ON a.id=c.attachment_id LEFT JOIN page_assets b ON b.id=c.asset_id
         WHERE c.id={id}"
    ).scalar::<String>().await?.or_abort(409)
}

struct Hash(Sha256);
impl std::io::Write for Hash {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.0.update(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn source_digest(private: bool, raw: &Value) -> laravel::Result<String> {
    // A secret note cannot be dictionary-tested against a plaintext checksum.
    if private {
        return Ok("sealed".to_owned());
    }
    let mut hash = Hash(Sha256::new());
    serde_json::to_writer(&mut hash, raw).map_err(|_| laravel::abort(422))?;
    Ok(hex::encode(hash.0.finalize()))
}

/// An export can restore a journal that preceded an already mirrored one.
/// Verify the original exact projection and payload first, clear the unique
/// slots together, then move them. All changes roll back on any mismatch.
pub(super) async fn reindex(ctx: &Context, rows: &[Row<'_>], authors: &BTreeMap<i64, Author>) -> laravel::Result<()> {
    let connection = ctx.connection;
    let mut changed = vec![];
    for row in rows {
        let Entry::Journal(j) = &row.entry else { continue };
        let source = row.id;
        let Some(old) = db::query!(
            "SELECT position FROM sync_graph_content WHERE connection_id={connection}
            AND kind='journal' AND source_id={source} FOR UPDATE"
        )
        .scalar::<i32>()
        .await?
        else {
            continue;
        };
        if old == j.position {
            continue;
        }
        let mut original = row.raw.clone();
        original["position"] = serde_json::json!(old);
        let prior = Row::read(&original)?;
        let who = authors[&row.author];
        let issue = *ctx.issues.get(&j.issue_id).or_abort(409)?;
        let rec = Record::claim(ctx, &prior, who, Some(issue)).await?;
        abort_unless(rec.existing, 409)?;
        let id = rec.id;
        let n = db::query!(
            "UPDATE sync_graph_content SET position=NULL,projection_checksum=NULL
            WHERE id={id} AND position={old} AND issue_id={issue}"
        )
        .update()
        .await?;
        abort_unless(n == 1, 409)?;
        changed.push((rec, row, j, who.historical));
    }
    for (rec, row, j, author) in changed {
        let id = rec.id;
        let source = row.id;
        let slot = j.position;
        let checksum = source_digest(j.private_notes, row.raw)?;
        let sealed = if j.private_notes {
            let aad = format!("redmine:private:{connection}:{source}:{author}");
            Some(
                app_secret_cipher()
                    .map_err(|_| laravel::abort(503))?
                    .encrypt_json(row.raw, aad.as_bytes())
                    .map_err(|_| laravel::abort(503))?,
            )
        } else {
            None
        };
        let n = db::query!(
            "UPDATE sync_graph_content SET position={slot},source_checksum={checksum},private_cipher={sealed}
            WHERE id={id} AND position IS NULL"
        )
        .update()
        .await?;
        abort_unless(n == 1, 409)?;
        rec.finish().await?;
    }
    Ok(())
}
