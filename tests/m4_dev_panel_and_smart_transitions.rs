use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    DevIntegration, DevLinkKind, DevProvider, Issue, IssueDevLink, IssueType, OrgRole, OrganizationMember, Project,
    Status, User,
};
use hmac::{Hmac, KeyInit, Mac};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::json;
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

fn sign_github(secret: &str, payload: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(payload);
    format!("sha256={}", hex::encode(mac.finalize().into_bytes()))
}

#[laravel::test(app = app::testing::create)]
async fn github_and_gitlab_webhooks_dev_links_smart_transitions_and_dev_panel(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let other_owner = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "DevPanel Org", None).await?;
    let _other_org = create_organization_with_defaults(&other_owner, "Other Dev Org", None).await?;

    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "DEV", "name": "Dev Project", "template": "kanban" }))
        .await
        .assert_redirect();

    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("DEV"))
        .await?
        .unwrap();
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();

    let issue = create_issue(CreateIssueParams {
        project,
        reporter: owner.clone(),
        issue_type_id: task_type.id,
        status_id: None,
        priority_id: None,
        summary: "Implement OAuth callback".to_owned(),
        description_json: None,
        assignee_id: Some(owner.id),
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
    .await?;

    // Member cannot manage integrations (403)
    app.post("/admin/integrations")
        .acting_as(&member)
        .json(json!({
            "provider": "github",
            "name": "Blocked",
            "webhook_secret": "s3cr3t"
        }))
        .await
        .assert_forbidden();

    // Org Admin creates GitHub and GitLab integrations
    app.post("/admin/integrations")
        .acting_as(&owner)
        .json(json!({
            "provider": "github",
            "name": "Core GitHub",
            "webhook_secret": "gh-secret-123",
            "repo_filter": "acme/*",
            "smart_transitions_enabled": true,
            "is_active": true
        }))
        .await
        .assert_status(201);

    app.post("/admin/integrations")
        .acting_as(&owner)
        .json(json!({
            "provider": "gitlab",
            "name": "Core GitLab",
            "webhook_secret": "gl-token-456",
            "smart_transitions_enabled": true,
            "is_active": true
        }))
        .await
        .assert_status(201);

    let gh = DevIntegration::first_where(
        DevIntegration::organization_id.eq(org.id) & DevIntegration::provider.eq(DevProvider::Github),
    )
    .await?
    .unwrap();
    let gl = DevIntegration::first_where(
        DevIntegration::organization_id.eq(org.id) & DevIntegration::provider.eq(DevProvider::Gitlab),
    )
    .await?
    .unwrap();

    // Cross-org admin gets 404 deleting/updating org's integration
    app.delete(format!("/admin/integrations/{}", gh.id))
        .acting_as(&other_owner)
        .await
        .assert_not_found();

    // 1. Invalid GitHub HMAC signature rejected with 401
    let bad_body = serde_json::to_vec(&json!({ "ref": "feature/DEV-1-oauth", "ref_type": "branch" })).unwrap();
    app.post(format!("/webhooks/github/{}", gh.id))
        .header("X-GitHub-Event", "create")
        .header("X-Hub-Signature-256", "sha256=deadbeef")
        .header("Content-Type", "application/json")
        .body(bad_body)
        .await
        .assert_unauthorized();

    // 2. Valid GitHub branch create -> creates branch link
    let branch_payload = serde_json::to_vec(&json!({
        "ref": format!("feature/{}-oauth", issue.key),
        "ref_type": "branch",
        "repository": { "full_name": "acme/api", "html_url": "https://github.com/acme/api" },
        "sender": { "login": "alice" }
    }))
    .unwrap();
    app.post(format!("/webhooks/github/{}", gh.id))
        .header("X-GitHub-Event", "create")
        .header("X-Hub-Signature-256", sign_github("gh-secret-123", &branch_payload))
        .header("Content-Type", "application/json")
        .body(branch_payload)
        .await
        .assert_ok();

    // 3. Valid GitHub push commit -> creates commit link
    let push_payload = serde_json::to_vec(&json!({
        "ref": format!("refs/heads/feature/{}-oauth", issue.key),
        "repository": { "full_name": "acme/api", "html_url": "https://github.com/acme/api" },
        "commits": [
            {
                "id": "abcdef1234567890",
                "message": format!("{}: wire callback", issue.key),
                "url": "https://github.com/acme/api/commit/abcdef1234567890",
                "author": { "name": "Alice" }
            }
        ]
    }))
    .unwrap();
    app.post(format!("/webhooks/github/{}", gh.id))
        .header("X-GitHub-Event", "push")
        .header("X-Hub-Signature-256", sign_github("gh-secret-123", &push_payload))
        .header("Content-Type", "application/json")
        .body(push_payload)
        .await
        .assert_ok();

    // 4. Valid GitHub pull_request opened -> PR link + Smart Transition to In Review / In Progress
    let pr_open_payload = serde_json::to_vec(&json!({
        "action": "opened",
        "repository": { "full_name": "acme/api", "html_url": "https://github.com/acme/api" },
        "pull_request": {
            "number": 42,
            "title": format!("{} Fix OAuth redirect", issue.key),
            "body": format!("Resolves {}", issue.key),
            "state": "open",
            "merged": false,
            "html_url": "https://github.com/acme/api/pull/42",
            "head": { "ref": format!("feature/{}-oauth", issue.key) },
            "user": { "login": "alice" }
        }
    }))
    .unwrap();
    app.post(format!("/webhooks/github/{}", gh.id))
        .header("X-GitHub-Event", "pull_request")
        .header("X-Hub-Signature-256", sign_github("gh-secret-123", &pr_open_payload))
        .header("Content-Type", "application/json")
        .body(pr_open_payload)
        .await
        .assert_ok();

    let in_review = Status::first_where(Status::organization_id.eq(org.id) & Status::name.eq("In Review"))
        .await?
        .or(Status::first_where(Status::organization_id.eq(org.id) & Status::name.eq("In Progress")).await?);
    let after_open = Issue::find_or_fail(issue.id).await?;
    if let Some(expected_review) = in_review {
        assert_eq!(
            after_open.status_id, expected_review.id,
            "opening PR must trigger smart transition"
        );
    }

    // 5. GitHub CI check_run completed -> ci_run link
    let ci_payload = serde_json::to_vec(&json!({
        "action": "completed",
        "repository": { "full_name": "acme/api", "html_url": "https://github.com/acme/api" },
        "check_run": {
            "id": 9001,
            "name": "cargo-test",
            "conclusion": "success",
            "html_url": "https://github.com/acme/api/runs/9001",
            "check_suite": { "head_branch": format!("feature/{}-oauth", issue.key) }
        }
    }))
    .unwrap();
    app.post(format!("/webhooks/github/{}", gh.id))
        .header("X-GitHub-Event", "check_run")
        .header("X-Hub-Signature-256", sign_github("gh-secret-123", &ci_payload))
        .header("Content-Type", "application/json")
        .body(ci_payload)
        .await
        .assert_ok();

    // 6. GitHub PR merged -> Smart Transition to Done
    let pr_merged_payload = serde_json::to_vec(&json!({
        "action": "closed",
        "repository": { "full_name": "acme/api", "html_url": "https://github.com/acme/api" },
        "pull_request": {
            "number": 42,
            "title": format!("{} Fix OAuth redirect", issue.key),
            "body": "",
            "state": "closed",
            "merged": true,
            "html_url": "https://github.com/acme/api/pull/42",
            "head": { "ref": format!("feature/{}-oauth", issue.key) },
            "user": { "login": "alice" }
        }
    }))
    .unwrap();
    use app::models::WorkflowTransition;
    let done = Status::first_where(Status::organization_id.eq(org.id) & Status::name.eq("Done"))
        .await?
        .unwrap();
    let project = Project::find_or_fail(issue.project_id).await?;
    let workflow = app::services::workflow_engine::WorkflowEngine::resolve_workflow(&project, issue.issue_type_id)
        .await?
        .unwrap();
    let mut edge = WorkflowTransition::first_where(
        WorkflowTransition::workflow_id.eq(workflow.id) & WorkflowTransition::to_status_id.eq(done.id),
    )
    .await?
    .unwrap();
    update!(edge {
        validators: json!([{"type":"required_comment"}])
    })
    .await?;
    let blocked: serde_json::Value = app
        .post(format!("/webhooks/github/{}", gh.id))
        .header("X-GitHub-Event", "pull_request")
        .header("X-Hub-Signature-256", sign_github("gh-secret-123", &pr_merged_payload))
        .header("Content-Type", "application/json")
        .body(pr_merged_payload.clone())
        .await
        .assert_ok()
        .json();
    assert_eq!(blocked["smart_transitions"], 0);
    assert_eq!(blocked["failed_transitions"], 1);
    assert_eq!(Issue::find_or_fail(issue.id).await?.status_id, after_open.status_id);
    update!(edge { validators: json!([]) }).await?;
    app.post(format!("/webhooks/github/{}", gh.id))
        .header("X-GitHub-Event", "pull_request")
        .header("X-Hub-Signature-256", sign_github("gh-secret-123", &pr_merged_payload))
        .header("Content-Type", "application/json")
        .body(pr_merged_payload)
        .await
        .assert_ok();

    let after_merge = Issue::find_or_fail(issue.id).await?;
    assert_eq!(
        after_merge.status_id, done.id,
        "merging PR must smart-transition to Done"
    );

    // 7. GitLab token verification + Merge Request webhook
    app.post(format!("/webhooks/gitlab/{}", gl.id))
        .header("X-Gitlab-Event", "Merge Request Hook")
        .header("X-Gitlab-Token", "wrong-token")
        .json(json!({ "object_attributes": {} }))
        .await
        .assert_unauthorized();

    app.post(format!("/webhooks/gitlab/{}", gl.id))
        .header("X-Gitlab-Event", "Merge Request Hook")
        .header("X-Gitlab-Token", "gl-token-456")
        .json(json!({
            "project": { "path_with_namespace": "acme/web" },
            "user": { "username": "bob" },
            "object_attributes": {
                "iid": 7,
                "title": format!("{} GitLab MR", issue.key),
                "description": "",
                "state": "opened",
                "source_branch": format!("gl/{}-fix", issue.key),
                "url": "https://gitlab.com/acme/web/-/merge_requests/7"
            }
        }))
        .await
        .assert_ok();

    let links = IssueDevLink::query()
        .filter(IssueDevLink::issue_id.eq(issue.id))
        .get()
        .await?;
    assert!(links.iter().any(|l| l.kind == DevLinkKind::Branch));
    assert!(links.iter().any(|l| l.kind == DevLinkKind::Commit));
    assert!(
        links
            .iter()
            .any(|l| l.kind == DevLinkKind::PullRequest && l.status == "merged")
    );
    assert!(
        links
            .iter()
            .any(|l| l.kind == DevLinkKind::CiRun && l.status == "success")
    );

    // 8. Issue Detail route delivers `devLinks` to DevPanel
    app.get(format!("/browse/{}", issue.key))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Issues/Show")
        .has("devLinks");

    Ok(())
}
