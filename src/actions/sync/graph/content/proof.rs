//! Verify destination identity, publication audience and ordered detail values
//! independently of creation success and aggregate counts. Errors roll back the
//! entire snapshot and leave release conditional on the recovery image.
use super::*;
use crate::config::services::app_secret_cipher;
use crate::services::file_storage::imported::{self, Owner};

pub(super) async fn verify(
    ctx: &Context,
    row: &Row<'_>,
    who: Author,
    pages: &BTreeMap<i64, i64>,
) -> laravel::Result<()> {
    let connection = ctx.connection;
    let kind = row.kind;
    let source = row.id;
    let author = who.historical;
    let user = who.user;
    let created = row.created;
    let raw = row.raw;
    let integer = |key: &str| raw[key].as_i64().or_abort(409);
    let text = |key: &str| raw[key].as_str().or_abort(409);
    let id = db::query!(
        "SELECT id FROM sync_graph_content WHERE connection_id={connection} AND kind={kind}
        AND source_id={source} AND author_id={author} AND created_on={created}
        AND projection_checksum IS NOT NULL FOR SHARE"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)?;
    match &row.entry {
        Entry::Journal(j) => {
            let issue = ctx.issues[&j.issue_id];
            let position = j.position;
            if j.private_notes {
                let sealed = db::query!(
                    "SELECT private_cipher FROM sync_graph_content WHERE id={id}
                    AND issue_id={issue} AND position={position} AND comment_id IS NULL AND private_cipher IS NOT NULL
                    AND NOT EXISTS(SELECT 1 FROM issue_activities WHERE sync_content_id={id})"
                )
                .scalar::<String>()
                .await?
                .or_abort(409)?;
                let aad = format!("redmine:private:{connection}:{source}:{author}");
                let actual: Value = app_secret_cipher()
                    .map_err(|_| laravel::abort(503))?
                    .decrypt_json(&sealed, aad.as_bytes())
                    .map_err(|_| laravel::abort(409))?;
                return abort_unless(&actual == raw, 409);
            }
            let notes = text("notes")?;
            let edits = &raw["details"];
            db::query!("SELECT c.id FROM sync_graph_content c LEFT JOIN comments n ON n.id=c.comment_id
                WHERE c.id={id} AND c.issue_id={issue} AND c.position={position} AND c.private_cipher IS NULL
                AND (({notes}::text='' AND c.comment_id IS NULL) OR (n.issue_id={issue} AND n.author_id={user}
                    AND n.created_at={created} AND n.body_text={notes}))
                AND COALESCE((SELECT jsonb_agg(jsonb_build_object('property',split_part(d.field_name,':',1),
                    'name',substr(d.field_name,strpos(d.field_name,':')+1),'old_value',d.old_value,'new_value',d.new_value)
                    ORDER BY d.id) FROM issue_activities d WHERE d.sync_content_id=c.id
                    AND d.actor_id={user} AND d.issue_id={issue} AND d.created_at={created}),'[]'::jsonb)={edits}::jsonb
                AND (SELECT count(*) FROM issue_activities d WHERE d.sync_content_id=c.id)=jsonb_array_length({edits}::jsonb)")
                .scalar::<i64>().await?.or_abort(409)?;
        }
        Entry::TimeEntry(_) => {
            let issue = ctx.issues[&integer("issue_id")?];
            let activity = ctx.activities[&integer("activity_id")?];
            let minutes = integer("minutes")?;
            let started = text("started_at")?;
            let comments = text("comments")?;
            db::query!(
                "SELECT c.id FROM sync_graph_content c JOIN worklogs w ON w.id=c.worklog_id
                WHERE c.id={id} AND c.issue_id={issue} AND c.activity_id={activity} AND w.issue_id={issue}
                AND w.author_id={user} AND w.created_at={created} AND w.started_at={started}::text::timestamptz
                AND w.time_spent_minutes={minutes}::bigint AND COALESCE(w.description,'')={comments}"
            )
            .scalar::<i64>()
            .await?
            .or_abort(409)?;
        }
        Entry::Attachment(_) => {
            let path = format!("redmine/{connection}/{source}/{}", text("sha256")?);
            let key = integer("owner_id")?;
            let size = integer("size")?;
            let filename = text("filename")?;
            let owner = if text("owner_kind")? == "issue" {
                let parent = ctx.issues[&key];
                let target=db::query!("SELECT a.id FROM attachments a JOIN sync_graph_content c ON c.attachment_id=a.id
                    WHERE c.id={id} AND a.issue_id={parent} AND a.uploader_id={user} AND a.created_at={created}
                    AND a.storage_path={path} AND a.size_bytes={size} AND a.filename={filename} AND a.deleted_at IS NULL")
                    .scalar::<i64>().await?.or_abort(409)?;
                Owner::Issue(parent, target)
            } else {
                let parent = pages[&key];
                let target = db::query!(
                    "SELECT a.id FROM page_assets a JOIN sync_graph_content c ON c.asset_id=a.id
                    WHERE c.id={id} AND a.page_id={parent} AND a.uploader_id={user} AND a.created_at={created}
                    AND a.storage_path={path} AND a.size_bytes={size} AND a.filename={filename}"
                )
                .scalar::<i64>()
                .await?
                .or_abort(409)?;
                Owner::Page(parent, target)
            };
            let bytes = imported::read(owner, &path, size).await?;
            abort_unless(hex::encode(Sha256::digest(bytes)) == text("sha256")?, 409)?;
        }
        Entry::Wiki(_) => {
            let page = pages[&source];
            db::query!(
                "SELECT p.id FROM pages p JOIN sync_graph_content c ON c.page_id=p.id
                WHERE c.id={id} AND p.id={page} AND p.created_at={created}"
            )
            .scalar::<i64>()
            .await?
            .or_abort(409)?;
        }
    }
    Ok(())
}
