use super::record::Record;
use super::*;
use crate::actions::issues::worklog;
use crate::services::tiptap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Journal<'a> {
    pub issue_id: i64,
    pub position: i32,
    pub private_notes: bool,
    notes: &'a str,
    #[serde(borrow)]
    details: Vec<Detail<'a>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Detail<'a> {
    property: &'a str,
    name: &'a str,
    old_value: Value,
    new_value: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TimeEntry<'a> {
    issue_id: i64,
    activity_id: i64,
    minutes: i32,
    started_at: Timestamp,
    comments: &'a str,
}

pub(super) async fn journal(
    ctx: &Context,
    actor: &User,
    row: &Row<'_>,
    who: Author,
    j: &Journal<'_>,
) -> laravel::Result<()> {
    abort_unless(j.notes.len() <= 1_048_576 && j.details.len() <= 4096, 413)?;
    let target = issue(ctx, actor, j.issue_id).await?;
    actor.authorize(IssuePolicy::comment, &target).await?;
    if !j.details.is_empty() {
        actor.authorize(IssuePolicy::update, &target).await?;
    }
    let issue = target.id as i64;
    let rec = Record::claim(ctx, row, who, Some(issue)).await?;
    if rec.existing {
        return Ok(());
    }
    // No native audience matches Redmine's private_notes permission. Seal the
    // entire journal, not just the note. Do not emit even a skeleton activity.
    if !j.private_notes {
        let id = rec.id;
        let author = who.user;
        let created = row.created;
        let notes = j.notes;
        if !notes.is_empty() {
            let body = tiptap::plain_text_to_doc(notes).to_string();
            let comment = db::query!(
                "INSERT INTO comments (issue_id,author_id,body_json,body_text,created_at,updated_at)
                 VALUES ({issue},{author},{body}::text::jsonb,{notes},{created},{created}) RETURNING id"
            )
            .scalar::<i64>()
            .await?
            .or_abort(409)?;
            db::query!("UPDATE sync_graph_content SET comment_id={comment} WHERE id={id}")
                .update()
                .await?;
        }
        for detail in &j.details {
            let property = detail.property;
            let name = detail.name;
            abort_unless(
                !property.trim().is_empty()
                    && !property.contains(':')
                    && !name.trim().is_empty()
                    && property.len() + name.len() < 255,
                422,
            )?;
            let field = format!("{property}:{name}");
            let old = detail.old_value.to_string();
            let new = detail.new_value.to_string();
            let before = detail.old_value.as_str().unwrap_or(&old);
            let after = detail.new_value.as_str().unwrap_or(&new);
            db::query!(
                "INSERT INTO issue_activities (issue_id,actor_id,action,field_name,old_value,new_value,
                 old_display,new_display,created_at,sync_content_id) VALUES
                 ({issue},{author},'updated',{field},{old}::text::jsonb,{new}::text::jsonb,
                 {before},{after},{created},{id})"
            )
            .statement()
            .await?;
        }
    }
    rec.finish().await
}

pub(super) async fn time_entry(
    ctx: &Context,
    actor: &User,
    row: &Row<'_>,
    who: Author,
    w: &TimeEntry<'_>,
) -> laravel::Result<i64> {
    let target = issue(ctx, actor, w.issue_id).await?;
    actor.authorize(IssuePolicy::work, &target).await?;
    let issue = target.id as i64;
    let connection = ctx.connection;
    let source = w.activity_id;
    let activity = *ctx.activities.get(&source).or_abort(422)?;
    db::query!(
        "SELECT id FROM sync_graph_activities WHERE connection_id={connection} AND id={activity} AND source_id={source} FOR SHARE"
    ).scalar::<i64>().await?.or_abort(409)?;
    let rec = Record::claim(ctx, row, who, Some(issue)).await?;
    if !rec.existing {
        let id = rec.id;
        let worklog = worklog::import_work(issue, who.user, w.minutes, w.started_at, row.created, w.comments).await?;
        db::query!("UPDATE sync_graph_content SET activity_id={activity},worklog_id={worklog} WHERE id={id}")
            .update()
            .await?;
        rec.finish().await?;
    }
    Ok(issue)
}
