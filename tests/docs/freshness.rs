use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{IssueType, Page, Project, User};
use laravel::db;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

async fn signals(app: &Application, user: &User, page_id: u64) -> Vec<Value> {
    let body: Value = app
        .get(format!("/docs/{page_id}/freshness"))
        .acting_as(user)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    body["signals"].as_array().unwrap().clone()
}

#[laravel::test]
async fn a_page_is_flagged_when_work_it_mentions_finishes_until_someone_confirms_it(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let outsider = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Fresh Org", Some("fresh-org")).await?;
    create_organization_with_defaults(&outsider, "Other Fresh Org", Some("other-fresh-org")).await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "FRS", "name": "Fresh Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("FRS"))
        .await?
        .expect("project");
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .expect("task type");
    let issue = create_issue(CreateIssueParams {
        project,
        reporter: owner.clone(),
        issue_type_id: task.id,
        status_id: None,
        priority_id: None,
        summary: "Add export".to_owned(),
        description_json: None,
        assignee_id: None,
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: None,
        original_estimate_minutes: None,
        start_date: None,
        due_date: None,
        labels: Vec::new(),
        component_ids: Vec::new(),
        fix_version_ids: Vec::new(),
        affects_version_ids: Vec::new(),
        automation_depth: 0,
    })
    .await?;

    let page: Value = app
        .post("/docs")
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "title": "Export plan",
            "content_json": { "type": "doc", "content": [{ "type": "paragraph", "content": [
                { "type": "text", "text": format!("Export is planned in {}.", issue.key) }
            ] }] }
        }))
        .await
        .assert_status(201)
        .json();
    let page_id = page["id"].as_u64().unwrap();
    assert!(signals(&app, &owner, page_id).await.is_empty());

    let issue_id = issue.id as i64;
    let resolved: Timestamp = laravel::now().into();
    db::query!("UPDATE issues SET resolved_at = {resolved} WHERE id = {issue_id}")
        .update()
        .await?;

    let changes = signals(&app, &owner, page_id).await;
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(changes[0]["kind"], "done");
    assert_eq!(changes[0]["issue_key"], issue.key.as_str());

    let project_id = issue.project_id as i64;
    let released: Timestamp = laravel::now().into();
    db::query!(
        "INSERT INTO versions (project_id, name, released_at, created_at, updated_at)
         VALUES ({project_id}, '1.0', {released}, {released}, {released})"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO issue_fix_versions (issue_id, version_id)
         SELECT {issue_id}, id FROM versions WHERE project_id = {project_id} AND name = '1.0'"
    )
    .statement()
    .await?;
    let changes = signals(&app, &owner, page_id).await;
    assert_eq!(changes[0]["kind"], "released", "{changes:?}");
    assert_eq!(changes[0]["detail"], "1.0");

    // A drafted update that nobody has accepted leaves the warning in place.
    app.post(format!("/docs/{page_id}/suggestions/propose"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "expected_version": 1,
            "proposed_content_json": { "type": "doc", "content": [{ "type": "paragraph", "content": [
                { "type": "text", "text": format!("Export is planned in {}.", issue.key) },
                { "type": "text", "text": " Done.", "marks": [{ "type": "suggestionInsert", "attrs": {
                    "suggestion_id": "sug_fresh", "author_id": owner.id, "author_name": "AI",
                    "created_at": "2026-12-22T00:00:00Z"
                } }] }
            ] }] }
        }))
        .await
        .assert_ok();
    assert!(!signals(&app, &owner, page_id).await.is_empty());
    // Search and Ask AI read the text as last approved.
    let stored = Page::find_or_fail(page_id).await?.content_stripped.unwrap_or_default();
    assert!(
        stored.contains("Export is planned") && !stored.contains("Done."),
        "{stored}"
    );

    app.get(format!("/docs/{page_id}/freshness"))
        .acting_as(&outsider)
        .header("accept", "application/json")
        .await
        .assert_status(404);

    app.post(format!("/docs/{page_id}/freshness"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok();
    assert!(signals(&app, &owner, page_id).await.is_empty());
    Ok(())
}
