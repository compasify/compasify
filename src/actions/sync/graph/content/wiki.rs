use std::collections::{HashMap, VecDeque};

use super::record::Record;
use super::*;
use crate::models::{PageAccess, PagePolicy, Project};
use crate::services::{docs, tiptap};

#[path = "markup.rs"]
mod markup;

#[derive(Deserialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Format {
    Textile,
    Markdown,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Wiki<'a> {
    project_id: i64,
    parent_id: Option<i64>,
    title: &'a str,
    format: Format,
    text: &'a str,
    private: bool,
}

fn key(title: &str) -> String {
    title.trim().replace(' ', "_").to_lowercase()
}

pub(super) async fn write(
    ctx: &Context,
    actor: &User,
    rows: &[Row<'_>],
    authors: &BTreeMap<i64, Author>,
) -> laravel::Result<BTreeMap<i64, i64>> {
    let mut entries = BTreeMap::new();
    let mut children: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    let mut queue = VecDeque::new();
    let mut titles = BTreeMap::new();
    for row in rows {
        let Entry::Wiki(page) = &row.entry else { continue };
        abort_unless(
            page.text.len() <= 512 * 1024 && page.text.lines().count() <= 20_000,
            413,
        )?;
        abort_unless(
            !page.title.trim().is_empty()
                && page.title == docs::normalize_title(page.title)
                && !page.title.chars().any(char::is_control),
            422,
        )?;
        abort_unless(titles.insert((page.project_id, key(page.title)), row.id).is_none(), 409)?;
        entries.insert(row.id, (row, page));
        if let Some(parent) = page.parent_id {
            children.entry(parent).or_default().push(row.id);
        } else {
            queue.push_back(row.id);
        }
    }
    let mut pages = BTreeMap::new();
    let mut created = BTreeMap::new();
    let org = ctx.org;
    let connection = ctx.connection;
    // Resolve parents before children; the blank skeleton and its one initial
    // snapshot have no visibility outside the transaction.
    while let Some(source) = queue.pop_front() {
        let (row, page) = entries[&source];
        let who = authors[&row.author];
        let project_source = page.project_id;
        let project_id = *ctx.projects.get(&project_source).or_abort(422)?;
        db::query!(
            "SELECT p.id FROM projects p JOIN sync_graph_projects g ON g.project_id=p.id
             WHERE p.id={project_id} AND p.organization_id={org} AND p.archived_at IS NULL
             AND g.connection_id={connection} AND g.source_id={project_source} FOR SHARE"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        let project = Project::find_or_fail(project_id as u64).await?;
        actor.authorize(PagePolicy::create_in_project, &project).await?;
        // Never make the importer the owner of an unmatched private document.
        abort_unless(!page.private || who.mapped, 403)?;
        let parent = if let Some(parent) = page.parent_id {
            let (parent_row, p) = entries[&parent];
            abort_unless(
                p.project_id == project_source && (!p.private || (page.private && parent_row.author == row.author)),
                422,
            )?;
            Some(pages[&parent])
        } else {
            None
        };
        let rec = Record::claim(ctx, row, who, None).await?;
        let target = if rec.existing {
            rec.page.or_abort(409)?
        } else {
            let owner = User::find_or_fail(who.user as u64).await?;
            let create_fut: std::pin::Pin<
                Box<dyn std::future::Future<Output = laravel::Result<crate::models::Page>> + Send + '_>,
            > = Box::pin(docs::create_page(
                &owner,
                docs::NewPage {
                    organization_id: org as u64,
                    project: Some(&project),
                    parent_id: parent.map(|v| v as u64),
                    title: page.title.to_owned(),
                    icon_emoji: None,
                    cover_color: None,
                    access: if page.private {
                        PageAccess::Private
                    } else {
                        PageAccess::Public
                    },
                    content_json: None,
                    external: Some(("redmine", format!("{connection}:{source}"))),
                },
            ));
            let target = create_fut.await?.id as i64;
            let id = rec.id;
            db::query!("UPDATE sync_graph_content SET page_id={target} WHERE id={id}")
                .update()
                .await?;
            created.insert(source, rec);
            target
        };
        pages.insert(source, target);
        if let Some(ids) = children.remove(&source) {
            queue.extend(ids);
        }
    }
    // A cycle or a parent outside the approved project never becomes a root.
    abort_unless(entries.len() == pages.len(), 422)?;
    for (source, rec) in created {
        let (row, page) = entries[&source];
        let target = pages[&source];
        let author = authors[&row.author].user;
        let created = row.created;
        let link = |reference: &str| -> Option<String> {
            let reference = reference.trim();
            if let Some(issue) = reference
                .strip_prefix('#')
                .or_else(|| reference.strip_prefix("/issues/"))
            {
                let id = issue.parse::<i64>().ok()?;
                return ctx
                    .issues
                    .contains_key(&id)
                    .then(|| format!("/legacy/redmine/{connection}/issues/{id}"));
            }
            let destination = if let Some(id) = reference.strip_prefix("wiki:").and_then(|s| s.parse::<i64>().ok()) {
                id
            } else {
                let title = reference
                    .strip_prefix("wiki/")
                    .or_else(|| reference.strip_prefix("/wiki/"))
                    .unwrap_or(reference);
                *titles.get(&(page.project_id, key(title)))?
            };
            let (other, d) = *entries.get(&destination)?;
            if d.project_id != page.project_id || d.private && (!page.private || row.author != other.author) {
                return None;
            }
            Some(format!("/docs/{}", pages[&destination]))
        };
        let doc = markup::convert(page, link)?;
        let html = tiptap::to_clean_html("", &doc, true, &HashMap::new());
        let stripped = tiptap::extract_text(&doc);
        let content = doc.to_string();
        db::query!(
            "UPDATE pages SET content_json={content}::text::jsonb,content_html={html},content_stripped={stripped},
               created_at={created},updated_at={created} WHERE id={target}"
        )
        .update()
        .await?;
        db::query!(
            "UPDATE page_versions SET content_json={content}::text::jsonb,content_html={html},content_stripped={stripped},
               created_at={created} WHERE page_id={target} AND version_number=1"
        ).update().await?;
        db::query!("UPDATE project_pages SET created_at={created},updated_at={created} WHERE page_id={target}")
            .update()
            .await?;
        // Only resolved local links. Do not resolve arbitrary text against
        // other projects or populate the document with cached issue labels.
        for linked in tiptap::extract_page_links(&doc) {
            let linked = linked as i64;
            if linked == target {
                continue;
            }
            db::query!(
                "INSERT INTO page_logs (organization_id,page_id,entity_type,entity_identifier,entity_id,
                 target_page_id,created_by_id,created_at)
                 VALUES ({org},{target},'page',{linked}::bigint::text,{linked},{linked},{author},{created})"
            )
            .statement()
            .await?;
        }
        rec.finish().await?;
    }
    Ok(pages)
}
