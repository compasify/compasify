use super::record::Record;
use super::*;
use crate::models::{Page, PageAssetKind, PagePolicy};
use crate::services::file_storage::{
    self, UploadPolicy,
    imported::{self, Owner},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Attachment<'a> {
    owner_kind: &'a str,
    owner_id: i64,
    filename: &'a str,
    size: i64,
    sha256: &'a str,
    pub data_base64: &'a str,
}

pub(super) async fn write(
    ctx: &Context,
    actor: &User,
    row: &Row<'_>,
    who: Author,
    a: &Attachment<'_>,
    pages: &BTreeMap<i64, i64>,
) -> laravel::Result<()> {
    let filename = a.filename;
    abort_unless(
        !filename.trim().is_empty()
            && filename.len() <= 255
            && filename == filename.trim()
            && !filename.contains(['/', '\\'])
            && !filename.chars().any(char::is_control)
            && !matches!(filename, "." | ".."),
        422,
    )?;
    let (issue, page, policy) = match a.owner_kind {
        "issue" => {
            let target = issue(ctx, actor, a.owner_id).await?;
            actor.authorize(IssuePolicy::update, &target).await?;
            (Some(target.id as i64), None, UploadPolicy::Attachment)
        }
        "wiki" => {
            let id = *pages.get(&a.owner_id).or_abort(422)?;
            let page = Page::find_or_fail(id as u64).await?;
            actor.authorize(PagePolicy::update, &page).await?;
            (None, Some(id), UploadPolicy::PageAsset)
        }
        _ => return Err(laravel::abort(422)),
    };
    let bytes = imported::stage(a.data_base64, a.size, a.sha256)?;
    let validated = file_storage::inspect_magic_bytes(&bytes, filename, policy).map_err(|_| laravel::abort(422))?;
    drop(bytes);
    let rec = Record::claim(ctx, row, who, issue).await?;
    if rec.existing {
        return Ok(());
    }
    let org = ctx.org;
    db::query!("SELECT id FROM organizations WHERE id={org} FOR UPDATE")
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
    let settings = file_storage::resolve_settings().await?;
    file_storage::enforce_limits(org as u64, a.size as u64, policy, &settings)
        .await?
        .map_err(|_| laravel::abort(413))?;
    let path = format!("redmine/{}/{}/{}", ctx.connection, row.id, a.sha256);
    let user = who.user;
    let disk = imported::DISK;
    let mime = validated.mime_type;
    let size = a.size;
    let created = row.created;
    let id = rec.id;
    let owner = if let Some(parent) = issue {
        let attachment=db::query!(
            "INSERT INTO attachments (issue_id,uploader_id,filename,storage_disk,storage_path,mime_type,size_bytes,created_at)
             VALUES ({parent},{user},{filename},{disk},{path},{mime},{size},{created}) RETURNING id"
        ).scalar::<i64>().await?.or_abort(409)?;
        db::query!("UPDATE sync_graph_content SET attachment_id={attachment} WHERE id={id}")
            .update()
            .await?;
        Owner::Issue(parent, attachment)
    } else {
        let parent = page.or_abort(422)?;
        let kind = match PageAssetKind::from_mime(&mime) {
            PageAssetKind::File => "file",
            PageAssetKind::Video => "video",
            PageAssetKind::Image => "image",
        };
        let asset=db::query!(
            "INSERT INTO page_assets (organization_id,page_id,uploader_id,filename,storage_disk,storage_path,mime_type,size_bytes,kind,created_at)
             VALUES ({org},{parent},{user},{filename},{disk},{path},{mime},{size},{kind},{created}) RETURNING id"
        ).scalar::<i64>().await?.or_abort(409)?;
        db::query!("UPDATE sync_graph_content SET asset_id={asset},page_id={parent} WHERE id={id}")
            .update()
            .await?;
        Owner::Page(parent, asset)
    };
    imported::persist(owner, &path, a.sha256, a.data_base64).await?;
    rec.finish().await
}
