use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{Issue, IssueDevLink, IssueType, OrgRole, OrganizationMember, Project, Status, StatusCategory, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

async fn new_issue(owner: &User, project: &Project, issue_type_id: u64, summary: &str) -> laravel::Result<Issue> {
    create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: owner.clone(),
        issue_type_id,
        status_id: None,
        priority_id: None,
        summary: summary.to_owned(),
        description_json: None,
        assignee_id: None,
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: None,
        original_estimate_minutes: None,
        start_date: None,
        due_date: None,
        labels: vec![],
        component_ids: vec![],
        fix_version_ids: vec![],
        affects_version_ids: vec![],
        automation_depth: 0,
    })
    .await
}

async fn category(issue: &Issue) -> laravel::Result<StatusCategory> {
    let issue = Issue::find_or_fail(issue.id).await?;
    Ok(Status::find_or_fail(issue.status_id).await?.category)
}

#[laravel::test]
async fn merge_requests_link_every_issue_and_merging_completes_only_delivered_ones(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let org = create_organization_with_defaults(&owner, "Merge Org", Some("merge-org")).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "KAN", "name": "Kanban", "template": "kanban" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("KAN"))
        .await?
        .unwrap();
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let branched = new_issue(&owner, &project, task.id, "Named by the branch").await?;
    let closed = new_issue(&owner, &project, task.id, "Closed by the description").await?;
    let mentioned = new_issue(&owner, &project, task.id, "Only mentioned").await?;

    let instance: Value = app
        .post("/admin/gitlab-instances")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "GitLab",
            "base_url": "http://127.0.0.1:9",
            "auth_mode": "pat",
            "token": "test-token",
            "webhook_secret": "test-hook",
            "ssrf_allowlist": ["127.0.0.1/32"],
        }))
        .await
        .json();
    let instance_id = instance["id"].as_u64().unwrap();
    // GitLab is unreachable here; the mapping must still be created.
    app.post(format!("/projects/{}/gitlab/repo-mappings", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "gitlab_instance_id": instance_id,
            "gitlab_project_id": "42",
            "path_with_namespace": "acme/web",
        }))
        .await
        .assert_status(201);

    let hook_url = format!("/webhooks/gitlab/instance/{instance_id}");
    let hook = |action: &str, state: &str, iid: u64, title: &str| {
        json!({
            "object_kind": "merge_request",
            "user": { "name": "Dev", "username": "dev.gl", "email": "[REDACTED]" },
            "project": { "id": 42, "path_with_namespace": "acme/web", "web_url": "http://127.0.0.1:9/acme/web" },
            "object_attributes": {
                "id": iid, "iid": iid, "title": title, "state": state, "action": action, "draft": false,
                "description": format!("Related to {}\nCloses {}", mentioned.key, closed.key),
                "source_branch": format!("feat/{}-login", branched.key.to_lowercase()),
                "target_branch": "main",
                "url": format!("http://127.0.0.1:9/acme/web/-/merge_requests/{iid}"),
            }
        })
    };
    let send = async |body: Value| -> Value {
        app.post(&hook_url)
            .header("x-gitlab-token", "test-hook")
            .header("x-gitlab-event", "Merge Request Hook")
            .json(body)
            .await
            .assert_ok()
            .json()
    };

    send(hook("open", "opened", 7, "Login form")).await;
    for issue in [&branched, &closed, &mentioned] {
        let links = IssueDevLink::query()
            .filter(IssueDevLink::issue_id.eq(issue.id))
            .get()
            .await?;
        assert_eq!(links.len(), 1, "{} keeps its own merge request link", issue.key);
    }

    // Another open merge request for the same issues holds completion back.
    send(hook("open", "opened", 8, "Login form, part two")).await;
    send(hook("merge", "merged", 7, "Login form")).await;
    assert_ne!(category(&branched).await?, StatusCategory::Done);

    let summary = send(hook("merge", "merged", 8, "Login form, part two")).await;
    assert_eq!(summary["warnings"], json!([]), "{summary}");
    assert_eq!(category(&branched).await?, StatusCategory::Done);
    assert_eq!(category(&closed).await?, StatusCategory::Done);
    assert_ne!(category(&mentioned).await?, StatusCategory::Done);

    let preview: Value = app
        .get(format!("/issues/preview/{}", branched.key))
        .acting_as(&owner)
        .await
        .assert_ok()
        .json();
    let requests = &preview["merge_requests"];
    assert_eq!(requests.as_array().map(Vec::len), Some(2), "{preview}");
    assert_eq!(requests[0]["status"], "merged");
    Ok(())
}

#[laravel::test]
async fn gitlab_people_links_accept_members_only(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let org = create_organization_with_defaults(&owner, "People Org", Some("people-org")).await?;
    let member = User::factory().create().await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    let outsider = User::factory().create().await?;
    let instance: Value = app
        .post("/admin/gitlab-instances")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "GitLab",
            "base_url": "http://127.0.0.1:9",
            "token": "test-token",
            "ssrf_allowlist": ["127.0.0.1/32"],
        }))
        .await
        .json();
    let url = format!("/admin/gitlab-instances/{}/user-links", instance["id"]);

    app.put(&url)
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "links": [{ "member_email": outsider.email, "gitlab_username": "someone" }] }))
        .await
        .assert_status(422);
    let saved: Value = app
        .put(&url)
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "links": [{ "member_email": member.email, "gitlab_username": "@dev.gl" }] }))
        .await
        .assert_ok()
        .json();
    assert_eq!(saved["links"][0]["gitlab_username"], "dev.gl");
    app.get(&url).acting_as(&member).await.assert_status(403);
    Ok(())
}
