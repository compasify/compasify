//! Wiki pages, time entries and attachments. Downloads never happen inside a database
//! transaction, and every record is stored before the next one is requested.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use compasify_core::services::file_storage::{StoredFile, UploadPolicy, delete_stored, store_validated_bytes};
use compasify_work_core::actions::issues::worklog::import_work;
use laravel::model::create;
use laravel::time::Timestamp;
use laravel::{abort_unless, db, prelude::*};
use serde::{Deserialize, Serialize};
use sync_redmine::staged::StagedAttachment;
use sync_redmine::{Client, DateWalk, Failure, TimeEntryRow, WikiIndex, WikiPageRow};

use super::apply::{Claim, Content, author_key, claim, instant, remember};
use super::import::{
    authorize_mapping, ensure_historical_author, existing_origins, load_staged_ids, reformat_imported_issues,
    truncate_chars,
};
use super::runs::{Next, Run, starter};
use super::{live_client, lock, markup};
use crate::models::{Attachment, PageAccess, PagePolicy, Project};
use crate::services::docs;

const PAGES_PER_STEP: usize = 10;
const ENTRIES_PER_TRANSACTION: usize = 200;
const MAX_WORKLOG_TEXT: usize = 2000;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(super) struct PendingPage {
    pub title: String,
    pub parent: Option<String>,
    /// How often the page was moved behind its parent.
    pub moved: u8,
}

/// A client bound to the current state of the connection. A scan that starts meanwhile
/// invalidates older clients, so callers ask for a new one for every record or page set.
async fn client(run: &Run) -> laravel::Result<Client> {
    db::transaction(async |_| live_client(run.actor, run.connection).await).await
}

fn pause(error: Failure) -> Option<Next> {
    match error {
        Failure::RetryAfter(seconds) if seconds > 0 => Some(Next::Wait(seconds)),
        _ => None,
    }
}

fn external_id(run: &Run, target: i64, title: &str) -> String {
    format!("{}:{target}:{title}", run.connection)
}

async fn imported_page(run: &Run, target: i64, title: &str) -> laravel::Result<Option<i64>> {
    let org = run.actor.org;
    let external = external_id(run, target, title);
    db::query!(
        "SELECT id FROM pages WHERE organization_id={org} AND external_source='redmine' AND external_id={external}
         LIMIT 1"
    )
    .scalar::<i64>()
    .await
}

/// Parents first, so that children can be placed under them.
fn order_pages(index: WikiIndex) -> VecDeque<PendingPage> {
    let known: HashSet<String> = index.pages.iter().map(|page| page.title.clone()).collect();
    let mut placed: HashSet<String> = HashSet::new();
    let mut ordered = VecDeque::new();
    let mut waiting = index.pages;
    loop {
        let before = waiting.len();
        let mut later = Vec::new();
        for page in waiting {
            let ready = page
                .parent_title
                .as_ref()
                .is_none_or(|parent| placed.contains(parent) || !known.contains(parent));
            if ready {
                placed.insert(page.title.clone());
                ordered.push_back(PendingPage {
                    title: page.title,
                    parent: page.parent_title,
                    moved: 0,
                });
            } else {
                later.push(page);
            }
        }
        if later.is_empty() || later.len() == before {
            // Pages that name each other as parent are kept without one.
            ordered.extend(later.into_iter().map(|page| PendingPage {
                title: page.title,
                parent: None,
                moved: 0,
            }));
            return ordered;
        }
        waiting = later;
    }
}

pub(super) async fn wiki(run: &mut Run) -> laravel::Result<Next> {
    let projects = run.source_projects();
    let Some(&(source, target)) = projects.get(run.position) else {
        run.enter("time_entries");
        run.save().await?;
        return Ok(Next::More);
    };
    let Some(mut pages) = run.memo.pages.take() else {
        let starter = starter(run.actor).await?;
        let project = Project::find_or_fail(target as u64).await?;
        abort_unless(project.organization_id == run.actor.org as u64, 404)?;
        if !starter.can(PagePolicy::create_in_project, &project).await? {
            run.report.warn(source, "wiki_not_allowed", "", "");
            run.position += 1;
        } else {
            match client(run).await?.wiki_index(source).await {
                Ok(index) => {
                    run.report.add(source, "wiki_pages_unsupported", index.unsupported);
                    run.memo.pages = Some(order_pages(index));
                }
                Err(error) => {
                    if let Some(wait) = pause(error) {
                        return Ok(wait);
                    }
                    if error == Failure::Missing {
                        run.report.add(source, "projects_without_wiki", 1);
                    } else {
                        run.report.warn(source, "wiki_unavailable", "", error.code());
                    }
                    run.position += 1;
                }
            }
        }
        run.save().await?;
        return Ok(Next::More);
    };

    for _ in 0..PAGES_PER_STEP {
        let Some(mut pending) = pages.pop_front() else {
            break;
        };
        if imported_page(run, target, &pending.title).await?.is_some() {
            continue;
        }
        let page = match client(run).await?.wiki_page(source, &pending.title).await {
            Ok(page) => page,
            Err(error) => {
                if let Some(wait) = pause(error) {
                    pages.push_front(pending);
                    run.memo.pages = Some(pages);
                    run.save().await?;
                    return Ok(wait);
                }
                run.report
                    .warn(source, "wiki_pages_failed", pending.title, error.code());
                continue;
            }
        };
        // Some versions only name the parent on the page itself.
        let parent = page.parent_title.clone().or_else(|| pending.parent.clone());
        if let Some(parent) = &parent
            && pending.moved < 8
            && pages.iter().any(|other| other.title == *parent)
        {
            pending.parent = Some(parent.clone());
            pending.moved += 1;
            pages.push_back(pending);
            continue;
        }
        match add_page(run, target, &page, parent.as_deref()).await {
            Ok(()) => run.report.add(source, "wiki_pages_imported", 1),
            Err(error) => {
                tracing::warn!(run_id = run.id, %error, "Redmine wiki page was not imported");
                run.report.warn(source, "wiki_pages_failed", pending.title, "not_saved");
            }
        }
        // Pages are found again by their source, so a crash here cannot duplicate them.
        run.renew().await?;
    }
    if pages.is_empty() {
        run.position += 1;
    } else {
        run.memo.pages = Some(pages);
    }
    run.save().await?;
    Ok(Next::More)
}

async fn add_page(run: &Run, target: i64, page: &WikiPageRow, parent: Option<&str>) -> laravel::Result<()> {
    let starter = starter(run.actor).await?;
    db::transaction(async |_| {
        lock(run.actor, run.connection).await?;
        let targets = authorize_mapping(run.actor, run.connection, &run.mapping, false).await?;
        let project = targets.get(&target).or_abort(422)?;
        starter.authorize(PagePolicy::create_in_project, project).await?;
        let parent_id = match parent {
            Some(title) => imported_page(run, target, title).await?.map(|id| id as u64),
            None => None,
        };
        let created = Box::pin(docs::create_page(
            &starter,
            docs::NewPage {
                organization_id: run.actor.org as u64,
                project: Some(project),
                parent_id,
                title: docs::normalize_title(&page.title),
                icon_emoji: None,
                cover_color: None,
                access: PageAccess::Public,
                content_json: Some(markup::to_page_doc(&page.text, run.mapping.text_formatting)),
                external: Some(("redmine", external_id(run, target, &page.title))),
            },
        ))
        .await?;
        if let Some(updated) = page.updated_on {
            let id = created.id as i64;
            db::query!("UPDATE pages SET updated_at={updated} WHERE id={id}")
                .update()
                .await?;
        }
        Ok(())
    })
    .await
}

pub(super) async fn time_entries(run: &mut Run) -> laravel::Result<Next> {
    let projects = run.source_projects();
    let Some(&(source, _)) = projects.get(run.position) else {
        run.enter("attachments");
        run.save().await?;
        return Ok(Next::More);
    };
    let fetched = client(run).await?.time_entries(source, run.memo.walk.as_ref()).await;
    let entries = match fetched {
        Ok(entries) => entries,
        Err(Failure::Limit) if run.memo.walk.is_none() => {
            run.memo.walk = Some(DateWalk::all_time());
            run.save().await?;
            return Ok(Next::More);
        }
        Err(error) => {
            if let Some(wait) = pause(error) {
                return Ok(wait);
            }
            if error == Failure::Limit
                && let Some(walk) = &mut run.memo.walk
                && walk.shrink()
            {
                run.save().await?;
                return Ok(Next::More);
            }
            run.report.warn(source, "time_entries_unavailable", "", error.code());
            run.memo.walk = None;
            run.position += 1;
            run.save().await?;
            return Ok(Next::More);
        }
    };
    let mut counts = EntryCounts::default();
    for chunk in entries.rows.chunks(ENTRIES_PER_TRANSACTION) {
        let added = db::transaction(async |_| {
            run.renew().await?;
            Box::pin(add_time_entries(run, chunk)).await
        })
        .await?;
        counts.imported += added.imported;
        counts.without_issue += added.without_issue;
    }
    run.report.add(source, "time_entries_imported", counts.imported);
    run.report
        .add(source, "time_entries_without_issue", counts.without_issue);
    run.report.add(source, "time_entries_invalid", entries.invalid);
    if !run.memo.walk.as_mut().is_some_and(DateWalk::advance) {
        run.memo.walk = None;
        run.position += 1;
    }
    run.save().await?;
    Ok(Next::More)
}

#[derive(Default)]
struct EntryCounts {
    imported: usize,
    without_issue: usize,
}

async fn add_time_entries(run: &Run, entries: &[TimeEntryRow]) -> laravel::Result<EntryCounts> {
    let (org, connection) = (run.actor.org, run.connection);
    lock(run.actor, connection).await?;
    authorize_mapping(run.actor, connection, &run.mapping, false).await?;
    let issues = existing_origins(connection).await?;
    let now = laravel::now().timestamp();
    let mut authors = HashMap::new();
    let mut counts = EntryCounts::default();
    for entry in entries {
        let Some(&issue) = entry.issue_id.and_then(|id| issues.get(&id)) else {
            counts.without_issue += 1;
            continue;
        };
        let issue = issue as i64;
        if matches!(claim(connection, "time_entry", entry.id, issue).await?, Claim::Known) {
            continue;
        }
        let alive = db::query!("SELECT id FROM issues WHERE id={issue} AND deleted_at IS NULL FOR UPDATE")
            .scalar::<i64>()
            .await?;
        if alive.is_none() {
            counts.without_issue += 1;
            continue;
        }
        let started = spent_at(entry.spent_on.as_deref()).unwrap_or(now);
        let mapped = entry.user_id.and_then(|id| run.mapping.users.get(&id).copied());
        let source_author = entry.user_id.map_or_else(|| "0".to_owned(), |id| id.to_string());
        let name = entry.user_name.as_deref().unwrap_or("Redmine");
        let author = ensure_historical_author(org, connection, &source_author, name, mapped, &mut authors).await?;
        let mut parts = Vec::new();
        if let Some(activity) = &entry.activity_name {
            parts.push(format!("[{activity}]"));
        }
        parts.extend(entry.comments.clone());
        let description = truncate_chars(&parts.join(" "), MAX_WORKLOG_TEXT);

        // Earlier imports only left this marker in the text.
        let marker = format!("%[redmine:te:{}]%", entry.id);
        let earlier = db::query!(
            "UPDATE worklogs SET started_at={started} WHERE id=(
                SELECT min(id) FROM worklogs WHERE issue_id={issue} AND description LIKE {marker}) RETURNING id"
        )
        .scalar::<i64>()
        .await?;
        let worklog = if let Some(id) = earlier {
            id
        } else {
            let minutes = ((entry.hours * 60.0).round() as i32).max(1);
            let user = mapped.unwrap_or(run.actor.user);
            counts.imported += 1;
            import_work(issue, user, minutes, started, started, &description).await?
        };
        let content = remember(&Content {
            connection,
            kind: "time_entry",
            source: entry.id,
            author,
            created_at: started,
            issue,
            checked: &description,
        })
        .await?;
        db::query!("UPDATE sync_graph_content SET worklog_id={worklog} WHERE id={content}")
            .update()
            .await?;
    }
    Ok(counts)
}

/// Redmine stores a day without a time. Noon UTC is the same day in most time zones.
fn spent_at(day: Option<&str>) -> Option<Timestamp> {
    format!("{}T12:00:00Z", day?).parse().ok()
}

pub(super) async fn attachments(run: &mut Run, end: usize) -> laravel::Result<Next> {
    if run.position >= run.ids.len() {
        run.enter("links");
        run.save().await?;
        return Ok(Next::More);
    }
    let batch = run.ids[run.position..end].to_vec();
    let (staged, issues) = db::transaction(async |_| {
        let conn = lock(run.actor, run.connection).await?;
        Ok((
            load_staged_ids(&conn, &batch).await?,
            existing_origins(run.connection).await?,
        ))
    })
    .await?;
    let by_id: HashMap<i64, _> = staged.into_iter().map(|item| (item.id, item)).collect();
    for source_id in batch {
        let item = by_id
            .get(&source_id)
            .filter(|item| run.mapping.projects.contains_key(&item.project_id) && !item.attachments.is_empty());
        if let Some(item) = item
            && let Some(&issue) = issues.get(&source_id)
        {
            for file in &item.attachments {
                if let Some(wait) = attachment(run, item.project_id, issue as i64, file).await? {
                    return Ok(wait);
                }
            }
            run.position += 1;
            run.save().await?;
            // One issue per step keeps large downloads inside the job's time budget.
            return Ok(Next::More);
        }
        run.position += 1;
    }
    run.save().await?;
    Ok(Next::More)
}

async fn attachment(run: &mut Run, project: i64, issue: i64, file: &StagedAttachment) -> laravel::Result<Option<Next>> {
    run.renew().await?;
    let known = db::transaction(async |_| {
        lock(run.actor, run.connection).await?;
        authorize_mapping(run.actor, run.connection, &run.mapping, false).await?;
        if matches!(claim(run.connection, "attachment", file.id, issue).await?, Claim::Known) {
            return Ok(true);
        }
        let filename = &file.filename;
        let size = file.filesize.and_then(|size| i64::try_from(size).ok());
        let earlier = db::query!(
            "SELECT a.id FROM attachments a WHERE a.issue_id={issue} AND a.filename={filename}
               AND ({size}::bigint IS NULL OR a.size_bytes={size}::bigint) AND a.deleted_at IS NULL
               AND NOT EXISTS (SELECT 1 FROM sync_graph_content s WHERE s.attachment_id=a.id)
             ORDER BY a.id LIMIT 1"
        )
        .scalar::<i64>()
        .await?;
        let Some(id) = earlier else {
            return Ok(false);
        };
        link_attachment(run, issue, file, id).await?;
        Ok(true)
    })
    .await?;
    if known {
        return Ok(None);
    }

    let Some(url) = file.content_url.as_deref() else {
        run.report
            .warn(project, "attachments_failed", file.filename.clone(), "missing");
        return Ok(None);
    };
    let bytes = match client(run).await?.attachment(file.id as u64, url).await {
        Ok(bytes) if !bytes.is_empty() => bytes,
        Ok(_) => {
            run.report
                .warn(project, "attachments_failed", file.filename.clone(), "empty");
            return Ok(None);
        }
        Err(error) => {
            if let Some(wait) = pause(error) {
                return Ok(Some(wait));
            }
            run.report
                .warn(project, "attachments_failed", file.filename.clone(), error.code());
            return Ok(None);
        }
    };
    let org = run.actor.org as u64;
    let dir = format!("attachments/org-{org}/issue-{issue}");
    let stored = match store_validated_bytes(org, &dir, None, &file.filename, &bytes, UploadPolicy::Attachment).await {
        Ok(Ok(stored)) => stored,
        Ok(Err(_)) => {
            run.report
                .warn(project, "attachments_failed", file.filename.clone(), "rejected");
            return Ok(None);
        }
        Err(error) => {
            tracing::warn!(run_id = run.id, %error, "Redmine attachment was not stored");
            run.report
                .warn(project, "attachments_failed", file.filename.clone(), "not_saved");
            return Ok(None);
        }
    };
    if let Err(error) = save_attachment(run, issue, file, &stored).await {
        if let Err(error) = delete_stored(&stored.storage_disk, &stored.storage_path).await {
            tracing::warn!(run_id = run.id, %error, "Unused Redmine attachment file was not deleted");
        }
        tracing::warn!(run_id = run.id, %error, "Redmine attachment was not recorded");
        run.report
            .warn(project, "attachments_failed", file.filename.clone(), "not_saved");
        return Ok(None);
    }
    run.report.add(project, "attachments_imported", 1);
    Ok(None)
}

async fn save_attachment(run: &Run, issue: i64, file: &StagedAttachment, stored: &StoredFile) -> laravel::Result<()> {
    let uploader = file
        .author
        .as_ref()
        .and_then(|person| run.mapping.users.get(&person.id).copied())
        .unwrap_or(run.actor.user);
    db::transaction(async |_| {
        run.renew().await?;
        lock(run.actor, run.connection).await?;
        let created = create!(Attachment {
            issue_id: issue as u64,
            uploader_id: uploader as u64,
            filename: file.filename.as_str(),
            storage_disk: stored.storage_disk.as_str(),
            storage_path: stored.storage_path.as_str(),
            mime_type: stored.mime_type.as_str(),
            size_bytes: stored.size_bytes,
        })
        .await?;
        let id = created.id as i64;
        if let Some(created_at) = instant(file.created_on.as_deref()) {
            db::query!("UPDATE attachments SET created_at={created_at} WHERE id={id}")
                .update()
                .await?;
        }
        link_attachment(run, issue, file, id).await
    })
    .await
}

async fn link_attachment(run: &Run, issue: i64, file: &StagedAttachment, attachment: i64) -> laravel::Result<()> {
    let (source_author, name) = author_key(file.author.as_ref());
    let mapped = file
        .author
        .as_ref()
        .and_then(|person| run.mapping.users.get(&person.id).copied());
    let author = ensure_historical_author(
        run.actor.org,
        run.connection,
        &source_author,
        &name,
        mapped,
        &mut HashMap::new(),
    )
    .await?;
    let content = remember(&Content {
        connection: run.connection,
        kind: "attachment",
        source: file.id,
        author,
        created_at: instant(file.created_on.as_deref()).unwrap_or_else(|| laravel::now().timestamp()),
        issue,
        checked: &file.filename,
    })
    .await?;
    db::query!("UPDATE sync_graph_content SET attachment_id={attachment} WHERE id={content}")
        .update()
        .await?;
    Ok(())
}

/// Points inline images in descriptions and comments to the downloaded files.
pub(super) async fn links(run: &mut Run, end: usize) -> laravel::Result<Next> {
    if run.position >= run.ids.len() {
        return Ok(Next::Done);
    }
    db::transaction(async |_| {
        let conn = lock(run.actor, run.connection).await?;
        let targets = authorize_mapping(run.actor, run.connection, &run.mapping, false).await?;
        let staged = load_staged_ids(&conn, &run.ids[run.position..end]).await?;
        let issues = existing_origins(run.connection).await?;
        let allowed: BTreeSet<i64> = targets.keys().copied().collect();
        for (project, _) in run.source_projects() {
            let items: Vec<_> = staged
                .iter()
                .filter(|item| item.project_id == project)
                .cloned()
                .collect();
            if items.is_empty() {
                continue;
            }
            let stats = reformat_imported_issues(
                run.connection,
                &items,
                &issues,
                &allowed,
                run.mapping.text_formatting,
                &run.mapping.users,
            )
            .await?;
            run.report
                .add(project, "descriptions_updated", stats.descriptions_updated);
            run.report.add(
                project,
                "descriptions_skipped_edited",
                stats.descriptions_skipped_edited,
            );
            run.report.add(project, "comments_updated", stats.comments_updated);
        }
        run.position = end;
        run.save().await
    })
    .await?;
    Ok(Next::More)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sync_redmine::WikiEntry;

    fn page(title: &str, parent: Option<&str>) -> WikiEntry {
        WikiEntry {
            title: title.into(),
            parent_title: parent.map(str::to_owned),
        }
    }

    #[test]
    fn wiki_pages_are_read_after_their_parents_and_cycles_are_kept() {
        let ordered = order_pages(WikiIndex {
            pages: vec![
                page("Leaf", Some("Middle")),
                page("Middle", Some("Root")),
                page("Root", None),
                page("Orphan", Some("Gone")),
                page("A", Some("B")),
                page("B", Some("A")),
            ],
            unsupported: 0,
        });
        let titles: Vec<&str> = ordered.iter().map(|page| page.title.as_str()).collect();
        assert_eq!(titles.len(), 6);
        let at = |title: &str| titles.iter().position(|t| *t == title).unwrap();
        assert!(at("Root") < at("Middle") && at("Middle") < at("Leaf"));
        assert_eq!(ordered[at("A")].parent, None);
    }

    #[test]
    fn work_is_logged_on_the_day_it_was_spent() {
        assert_eq!(
            spent_at(Some("2025-03-04")).unwrap().to_string(),
            "2025-03-04T12:00:00Z"
        );
        assert!(spent_at(None).is_none());
    }
}
