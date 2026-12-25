use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{Issue, IssueLink, IssueSecurityLevel, IssueSecurityScheme, IssueType, Project, User};
use laravel::model::{create, update};
use laravel::testing::prelude::*;

async fn project(app: &Application, owner: &User, org_id: u64, key: &str) -> laravel::Result<Project> {
    app.post("/projects")
        .acting_as(owner)
        .json(json!({"key": key, "name": format!("{key} Project"), "template": "scrum", "access_level": "open"}))
        .await
        .assert_redirect();
    Ok(
        Project::first_where(Project::organization_id.eq(org_id) & Project::key.eq(key))
            .await?
            .unwrap(),
    )
}

async fn issue(app: &Application, owner: &User, project: &Project, summary: &str) -> laravel::Result<Issue> {
    let task =
        IssueType::first_where(IssueType::organization_id.eq(project.organization_id) & IssueType::slug.eq("task"))
            .await?
            .unwrap();
    let body = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(owner)
        .json(json!({"issue_type_id": task.id, "summary": summary}))
        .await
        .assert_created()
        .json();
    Issue::find_or_fail(body["id"].as_u64().unwrap()).await
}

#[laravel::test]
async fn timeline_creation_types_follow_the_project_scope(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Timeline issue types", None).await?;
    let mut project = project(&app, &owner, org.id, "TIMELINE").await?;
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let subtask = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::is_subtask.eq(true))
        .await?
        .unwrap();
    update!(project {
        issue_type_ids: Some(json!([task.id, subtask.id]))
    })
    .await?;

    app.get(format!("/projects/{}/timeline", project.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .component("Projects/Timeline")
        .has_count("creationTypes", 1)
        .equals("creationTypes.0.id", task.id)
        .equals("menu.permissions.canEdit", true)
        .has_count("menu.options.issueTypes", 2)
        .has_count("menu.options.users", 1);
    Ok(())
}

#[laravel::test]
async fn project_views_keep_historical_types_for_display_but_exclude_them_from_creation(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Historical issue types", None).await?;
    let mut project = project(&app, &owner, org.id, "HIST").await?;
    let historical = issue(&app, &owner, &project, "Existing task").await?;
    let story = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("story"))
        .await?
        .unwrap();
    update!(project {
        issue_type_ids: Some(json!([story.id]))
    })
    .await?;

    for view in ["board", "backlog"] {
        let page = app
            .get(format!("/projects/{}/{view}", project.id))
            .acting_as(&owner)
            .await
            .assert_inertia();
        let props = &page.page().props;
        let display = props["metadata"]["issueTypes"].as_array().unwrap();
        assert!(display.iter().any(|item| item["id"] == historical.issue_type_id));
        let creation = props["creationTypes"].as_array().unwrap();
        assert_eq!(creation.len(), 1);
        assert_eq!(creation[0]["id"], story.id);
    }

    let timeline = app
        .get(format!("/projects/{}/timeline", project.id))
        .acting_as(&owner)
        .await
        .assert_inertia();
    let tasks = timeline.page().props["schedule"]["tasks"].as_array().unwrap();
    let task = tasks.iter().find(|task| task["id"] == historical.id).unwrap();
    assert_eq!(task["rank"], historical.rank);
    Ok(())
}

#[laravel::test]
async fn blocks_guard_crosses_hidden_projects_without_exposing_the_path(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Dependency guards", None).await?;
    let first = project(&app, &owner, org.id, "FIRST").await?;
    let mut other = project(&app, &owner, org.id, "OTHER").await?;
    let a = issue(&app, &owner, &first, "First").await?;
    let mut b = issue(&app, &owner, &other, "Confidential").await?;
    let c = issue(&app, &owner, &first, "Last").await?;
    for (source, target) in [(a.id, b.id), (b.id, c.id)] {
        app.post(format!("/issues/{source}/links"))
            .acting_as(&owner)
            .json(json!({"target_issue_id": target, "link_type": "blocks"}))
            .await
            .assert_created();
    }
    app.post(format!("/issues/{}/links", a.id))
        .acting_as(&owner)
        .json(json!({"target_key": b.key, "link_type": "blocks"}))
        .await
        .assert_unprocessable();

    let scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Restricted",
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "No viewers",
        is_default: false,
    })
    .await?;
    update!(other {
        issue_security_scheme_id: Some(scheme.id)
    })
    .await?;
    update!(b {
        security_level_id: Some(level.id)
    })
    .await?;

    let url = format!("/issues/{}/links", c.id);
    let missing = app
        .post(&url)
        .acting_as(&owner)
        .json(json!({"target_key": "OTHER-99999", "link_type": "blocks"}))
        .await
        .assert_unprocessable()
        .json();
    let hidden = app
        .post(&url)
        .acting_as(&owner)
        .json(json!({"target_issue_id": b.id, "link_type": "blocks"}))
        .await
        .assert_unprocessable()
        .json();
    assert_eq!(hidden, missing);
    let cycle = app
        .post(&url)
        .acting_as(&owner)
        .json(json!({"target_key": a.key, "link_type": "blocks"}))
        .await
        .assert_unprocessable()
        .json();
    assert!(cycle["errors"]["target_key"][0].as_str().unwrap().contains("cycle"));
    assert!(!cycle.to_string().contains(&b.key));
    assert!(
        !IssueLink::query()
            .filter(IssueLink::source_issue_id.eq(c.id))
            .exists()
            .await?
    );
    app.post(&url)
        .acting_as(&owner)
        .json(json!({"target_key": a.key, "link_type": "relates_to"}))
        .await
        .assert_created();
    Ok(())
}

#[laravel::test]
async fn date_guards_compare_nullable_bounds_and_reject_stale_or_inverted_edits(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Date guards", None).await?;
    let project = project(&app, &owner, org.id, "DATES").await?;
    let task = issue(&app, &owner, &project, "Schedule").await?;
    app.post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": task.issue_type_id, "summary": "Invalid",
            "start_date": "2026-06-12", "due_date": "2026-06-11"
        }))
        .await
        .assert_unprocessable();

    let url = format!("/issues/{}", task.id);
    app.patch(&url)
        .acting_as(&owner)
        .json(json!({"start_date": "2026-06-10", "due_date": "2026-06-12", "expected_due_date": null}))
        .await
        .assert_ok();
    for edit in [json!({"start_date": "2026-06-13"}), json!({"due_date": "2026-06-09"})] {
        app.patch(&url)
            .acting_as(&owner)
            .json(edit)
            .await
            .assert_unprocessable();
    }
    for edit in [
        json!({"due_date": null, "expected_due_date": null}),
        json!({"start_date": "2026-06-11", "expected_start_date": "2026-06-09"}),
    ] {
        let conflict = app
            .patch(&url)
            .acting_as(&owner)
            .json(edit)
            .await
            .assert_status(409)
            .json();
        assert_eq!(conflict["conflict"], true);
        assert_eq!(conflict["current_start_date"], "2026-06-10");
        assert_eq!(conflict["current_due_date"], "2026-06-12");
    }
    app.patch(&url)
        .acting_as(&owner)
        .json(json!({"due_date": "2026-06-10", "expected_due_date": "2026-06-12"}))
        .await
        .assert_ok();
    app.patch(&url)
        .acting_as(&owner)
        .json(json!({"start_date": null}))
        .await
        .assert_ok();
    let saved = Issue::find_or_fail(task.id).await?;
    assert!(saved.start_date.is_none());
    assert_eq!(saved.due_date.unwrap().to_string(), "2026-06-10");
    Ok(())
}
