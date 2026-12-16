pub mod guards {
    pub use compasify_core::http::{
        TokenScopeContext, check_token_epic_project, has_issue_hierarchy_scope, scope_issue_hierarchy_projects,
        token_allowed_project_ids,
    };
    use laravel::db;
    use laravel::prelude::*;

    use crate::models::Issue;

    pub async fn check_token_inherited_epic(organization_id: u64, epic_id: Option<u64>) -> laravel::Result<()> {
        let Some(epic_id) = epic_id else {
            return Ok(());
        };
        if !has_issue_hierarchy_scope() {
            return Ok(());
        }
        let eid = epic_id as i64;
        let oid = organization_id as i64;
        // The parent is already locked; keep the inherited Epic's project stable until the write commits.
        let project = db::query!(
            "SELECT project_id FROM issues WHERE id = {eid} AND organization_id = {oid} AND deleted_at IS NULL FOR SHARE SKIP LOCKED"
        )
        .scalar::<i64>()
        .await?;
        if let Some(project_id) = project {
            return check_token_epic_project(project_id as u64);
        }

        let epic = Issue::first_where(
            Issue::id.eq(epic_id) & Issue::organization_id.eq(organization_id) & Issue::deleted_at.is_null(),
        )
        .await?
        .or_abort(404)?;
        check_token_epic_project(epic.project_id)?;
        Err(laravel::abort_with(
            409,
            "Epic changed or is being edited. Refresh and retry.",
        ))
    }
}
