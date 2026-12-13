use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    AlertIncident, DevDeployment, DevIntegration, DevLinkKind, DevPipeline, DevProvider, Issue, IssueDevLink,
    IssueSecurityLevel, IssueSecurityLevelMember, IssueSecurityScheme, IssueType, OrgRole, OrganizationMember, Project,
    ProjectRole, ProjectRoleAssignment, SecurityMemberType, Status, SubjectType, User,
};
use hmac::{Hmac, KeyInit, Mac};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::json;
use sha2::Sha256;

#[allow(dead_code)]
#[path = "../database/migrations/2026_12_13_000013_create_dev_commit_associations.rs"]
mod dev_commit_migration;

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

    let mut issue = create_issue(CreateIssueParams {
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
            "head_sha": "abcdef1234567890",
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

    let receiver = app
        .post("/admin/ci-alert-receivers")
        .acting_as(&owner)
        .json(json!({
            "name": "Jenkins", "kind": "ci", "provider": "jenkins",
            "project_id": issue.project_id, "secret": "jenkins-secret"
        }))
        .await
        .assert_created()
        .json();
    let token = receiver["endpoint_token"].as_str().unwrap();
    let ci_hook = format!("/webhooks/ci/jenkins/{token}");

    let other_issue = app
        .post(format!("/projects/{}/issues", issue.project_id))
        .acting_as(&owner)
        .json(json!({"issue_type_id": task_type.id, "summary": "Second issue"}))
        .await
        .assert_created()
        .json();
    let ambiguous_message = format!("{} {}", issue.key, other_issue["key"].as_str().unwrap());
    let legacy_deployment = create!(DevDeployment {
        organization_id: org.id,
        project_id: issue.project_id,
        issue_id: Some(issue.id),
        provider: "jenkins",
        external_id: "jenkins:acme/api:106",
        repo_name: "acme/api",
        git_ref: "private/legacy",
        commit_sha: Some("abcdef1234567890"),
        environment_name: "private-legacy",
        status: "success",
        web_url: Some("https://ci.example.test/private"),
        actor_name: Some("legacy actor"),
        occurred_at: laravel::now(),
    })
    .await?;

    for (repo, number, environment, message, linked) in [
        ("acme/api", 101, None, "", true),
        ("acme/api", 102, Some("production"), "", true),
        ("acme/api", 102, Some("production"), "", true),
        ("acme/other", 103, Some("staging"), "", false),
        ("acme/api", 104, Some("quarantine"), "", true),
        ("acme/api", 104, Some("quarantine"), ambiguous_message.as_str(), false),
        ("acme/api", 104, Some("quarantine"), "", false),
        ("acme/api", 105, None, ambiguous_message.as_str(), false),
        ("acme/api", 105, None, "", false),
        ("acme/api", 106, Some("replayed"), "", false),
    ] {
        let body = serde_json::to_vec(&json!({
            "name": repo, "environment": environment,
            "commit_message": message,
            "build": {
                "number": number, "status": "SUCCESS",
                "full_url": format!("https://ci.example.test/build/{number}"),
                "scm": {"branch": "main", "commit": "abcdef1234567890"}
            }
        }))
        .unwrap();
        let response = app
            .post(&ci_hook)
            .header("content-type", "application/json")
            .header("x-hub-signature-256", sign_github("jenkins-secret", &body))
            .body(body)
            .await
            .assert_ok()
            .json();
        let expected = if linked { json!(issue.id) } else { json!(null) };
        assert_eq!(response["issue_id"], expected);
    }
    let legacy_deployment = DevDeployment::find_or_fail(legacy_deployment.id).await?;
    assert_eq!(legacy_deployment.issue_association_state, "quarantined");
    assert_eq!(legacy_deployment.issue_id, None);
    assert_eq!(legacy_deployment.git_ref, "main");
    assert_eq!(
        legacy_deployment.web_url.as_deref(),
        Some("https://ci.example.test/build/106")
    );
    assert_eq!(legacy_deployment.actor_name, None);

    let development = format!("/projects/{}/development", issue.project_id);
    let deployments = format!("/projects/{}/deployments", issue.project_id);
    let scoped_development = format!("{development}?issue={}", issue.key);
    let scoped_deployments = format!("{deployments}?issue={}", issue.key);

    create!(IssueDevLink {
        issue_id: issue.id,
        dev_integration_id: gh.id,
        kind: DevLinkKind::Commit,
        external_id: "deadbeef9999",
        title: "Legacy commit title",
        url: "https://github.com/acme/api/commit/deadbeef9999",
        repo_name: "acme/api",
        status: "committed",
        occurred_at: laravel::now(),
    })
    .await?;
    laravel::db::transaction(async |tx| dev_commit_migration::backfill_commit_associations(tx).await).await?;

    create!(DevPipeline {
        organization_id: org.id,
        project_id: issue.project_id,
        issue_id: Some(issue.id),
        provider: "jenkins",
        external_id: "legacy-unverified",
        repo_name: "acme/api",
        git_ref: "main",
        status: "success",
        web_url: "https://ci.example.test/build/legacy",
        occurred_at: laravel::now(),
    })
    .await?;

    let development_page = app.get(&scoped_development).acting_as(&owner).await.assert_inertia();
    let props = &development_page.page().props;
    assert_eq!(props["issueKey"], issue.key);
    for kind in ["branch", "commit", "pull_request", "ci_run"] {
        assert!(
            props["devLinks"]
                .as_array()
                .unwrap()
                .iter()
                .any(|link| link["kind"] == kind)
        );
    }

    create!(AlertIncident {
        organization_id: org.id,
        project_id: issue.project_id,
        receiver_id: receiver["id"].as_u64().unwrap(),
        issue_id: Some(issue.id),
        provider: "sentry",
        fingerprint: "deployment-alert",
        severity: "error",
        status: "firing",
        title: "Production regression",
        first_seen_at: laravel::now(),
        last_seen_at: laravel::now(),
    })
    .await?;

    let deployments_page = app.get(&scoped_deployments).acting_as(&owner).await.assert_inertia();
    let props = &deployments_page.page().props;
    assert_eq!(props["issueKey"], issue.key);
    assert_eq!(props["issueKeys"][issue.id.to_string().as_str()], issue.key);
    assert_eq!(props["pipelines"].as_array().unwrap().len(), 1);
    assert_eq!(props["pipelines"][0]["git_ref"], "main");
    assert_eq!(props["deployments"].as_array().unwrap().len(), 1);
    assert_eq!(props["deployments"][0]["commit_sha"], "abcdef1234567890");
    assert_eq!(props["environments"][0]["name"], "production");
    assert_eq!(props["alertIncidents"][0]["issue_key"], issue.key);

    let filtered = app
        .get(format!("{scoped_development}&kind=commit&q=wire"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(filtered["issueKey"], issue.key);
    assert_eq!(filtered["devLinks"].as_array().unwrap().len(), 1);
    assert_eq!(filtered["devLinks"][0]["kind"], "commit");
    let commits = app
        .get(format!("{scoped_development}&kind=commit"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(
        commits["devLinks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|link| link["external_id"] != "deadbeef9999")
    );
    let other_scope = format!("{deployments}?issue={}", other_issue["key"].as_str().unwrap());
    let other_page = app.get(&other_scope).acting_as(&owner).await.assert_inertia();
    assert_eq!(other_page.page().props["pipelines"], json!([]));
    assert_eq!(other_page.page().props["deployments"], json!([]));

    let gitlab_hook = format!("/webhooks/gitlab/{}", gl.id);
    let gitlab_repo = json!({"path_with_namespace": "acme/web", "web_url": "https://gitlab.example.test/acme/web"});
    let sha = "gitlab-ci-sha";
    let other_key = other_issue["key"].as_str().unwrap();
    let gitlab_pipeline = |id, reference: &str, commit_sha| {
        app.post(&gitlab_hook)
            .header("X-Gitlab-Event", "Pipeline Hook")
            .header("X-Gitlab-Token", "gl-token-456")
            .json(json!({"project": gitlab_repo, "object_attributes": {"id": id, "ref": reference, "sha": commit_sha}}))
    };
    gitlab_pipeline(80, "main", Some(sha)).await.assert_ok();
    let page = app.get(&scoped_development).acting_as(&owner).await.assert_inertia();
    assert!(
        page.page().props["devLinks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|link| link["external_id"] != "pipeline:80")
    );
    app.post(&gitlab_hook)
        .header("X-Gitlab-Event", "Push Hook")
        .header("X-Gitlab-Token", "gl-token-456")
        .json(json!({"project": gitlab_repo, "ref": "refs/heads/main", "commits": [
            {"id": sha, "message": format!("{} verified GitLab commit", issue.key)}
        ]}))
        .await
        .assert_ok();
    let issue_url = format!("/browse/{}", issue.key);
    let other_issue_url = format!("/browse/{other_key}");
    let other_development = format!("{development}?issue={other_key}");
    for (id, reference, commit_sha, visible) in [
        (80, issue.key.as_str(), Some(sha), true),
        (80, "main", Some(sha), true),
        (81, issue.key.as_str(), None, false),
        (80, ambiguous_message.as_str(), Some(sha), false),
        (80, issue.key.as_str(), Some(sha), false),
        (82, issue.key.as_str(), Some(sha), true),
        (82, other_key, Some(sha), false),
        (83, issue.key.as_str(), Some(sha), true),
        (83, issue.key.as_str(), Some("conflicting-sha"), false),
        (83, issue.key.as_str(), Some(sha), false),
    ] {
        gitlab_pipeline(id, reference, commit_sha).await.assert_ok();
        for (url, expected_visible) in [
            (&issue_url, visible),
            (&scoped_development, visible),
            (&other_issue_url, false),
            (&other_development, false),
        ] {
            let page = app.get(url).acting_as(&owner).await.assert_inertia();
            let link = page.page().props["devLinks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|link| link["external_id"] == format!("pipeline:{id}"));
            assert_eq!(link.is_some(), expected_visible);
            if let Some(link) = link {
                assert_eq!(link["metadata"]["sha"], sha);
                assert_eq!(link["branch_name"], issue.key);
            }
        }
    }
    let github_run = |id| {
        json!({
            "repository": {"full_name": "acme/api"},
            "check_run": {"id": id, "head_sha": "abcdef1234567890", "check_suite": {"head_branch": &issue.key}}
        })
    };
    let body = serde_json::to_vec(&github_run(9002)).unwrap();
    app.post(format!("/webhooks/github/{}", gh.id))
        .header("X-GitHub-Event", "check_run")
        .header("X-Hub-Signature-256", sign_github("gh-secret-123", &body))
        .header("Content-Type", "application/json")
        .body(body)
        .await
        .assert_ok();

    for url in [&issue_url, &scoped_development] {
        let page = app.get(url).acting_as(&owner).await.assert_inertia();
        let links = page.page().props["devLinks"].as_array().unwrap();
        assert!(links.iter().any(|link| link["kind"] == "ci_run"
            && link["repo_name"] == "acme/api"
            && link["metadata"]["sha"] == "abcdef1234567890"));
    }

    let original_issue_key = issue.key.clone();
    let issue_key = original_issue_key.as_str();
    for (run_id, attempt, message, title, raw_status, conclusion, expected) in [
        (
            9010,
            None,
            issue_key,
            issue_key,
            "completed",
            Some("success"),
            Some("success"),
        ),
        (9010, Some(1), "", "", "in_progress", None, Some("success")),
        (9010, Some(1), issue_key, "", "in_progress", None, Some("running")),
        (9010, None, issue_key, "", "completed", Some("failure"), Some("running")),
        (9010, Some(1), "", "", "completed", Some("success"), Some("success")),
        (9010, Some(2), "", "", "completed", Some("failure"), None),
        (9010, Some(1), issue_key, "", "completed", Some("success"), None),
        (9010, Some(2), issue_key, "", "in_progress", None, Some("failed")),
        (9010, Some(2), "", "", "completed", Some("success"), Some("conflicting")),
        (9010, Some(2), issue_key, other_key, "completed", Some("failure"), None),
        (9010, Some(2), issue_key, "", "completed", Some("failure"), None),
        (9011, None, issue_key, "", "completed", Some("success"), Some("success")),
        (9011, None, "", "", "completed", Some("failure"), Some("success")),
        (9011, None, issue_key, "", "in_progress", None, Some("success")),
        (
            9011,
            None,
            issue_key,
            "",
            "completed",
            Some("failure"),
            Some("conflicting"),
        ),
        (
            9011,
            None,
            issue_key,
            "",
            "completed",
            Some("success"),
            Some("conflicting"),
        ),
        (9012, None, issue_key, "", "completed", Some("failure"), Some("failed")),
        (
            9012,
            None,
            issue_key,
            "",
            "completed",
            Some("success"),
            Some("conflicting"),
        ),
    ] {
        let body = serde_json::to_vec(&json!({"repository": {"full_name": "acme/api"},
            "workflow_run": {"id": run_id, "run_attempt": attempt, "head_sha": "abcdef1234567890", "display_title": title,
                "head_commit": {"message": message}, "status": raw_status, "conclusion": conclusion,
                "html_url": if message.is_empty() { "https://ci.example.test/unverified" } else { "https://ci.example.test/verified" }}})).unwrap();
        app.post(format!("/webhooks/github/{}", gh.id))
            .header("X-GitHub-Event", "workflow_run")
            .header("X-Hub-Signature-256", sign_github("gh-secret-123", &body))
            .header("Content-Type", "application/json")
            .body(body)
            .await
            .assert_ok();
        for url in [&issue_url, &scoped_development] {
            let page = app.get(url).acting_as(&owner).await.assert_inertia();
            let link = page.page().props["devLinks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|link| link["external_id"] == format!("workflow:{run_id}"));
            assert_eq!(link.and_then(|link| link["status"].as_str()), expected);
            if let Some(link) = link {
                assert_eq!(link["url"], "https://ci.example.test/verified");
            }
        }
    }

    let body = serde_json::to_vec(
        &json!({"repository": {"full_name": "acme/api"}, "ref": "refs/heads/main",
        "commits": [{"id": "abcdef1234567890", "message": format!("{other_key} conflicting commit")}] }),
    )
    .unwrap();
    app.post(format!("/webhooks/github/{}", gh.id))
        .header("X-GitHub-Event", "push")
        .header("X-Hub-Signature-256", sign_github("gh-secret-123", &body))
        .header("Content-Type", "application/json")
        .body(body)
        .await
        .assert_ok();
    for url in [&issue_url, &scoped_development] {
        let page = app.get(url).acting_as(&owner).await.assert_inertia();
        assert!(
            page.page().props["devLinks"]
                .as_array()
                .unwrap()
                .iter()
                .all(|link| { link["kind"] != "ci_run" || link["repo_name"] != "acme/api" })
        );
    }

    let another_receiver = app.post("/admin/ci-alert-receivers")
        .acting_as(&owner)
        .json(json!({"name": "Other Jenkins", "kind": "ci", "provider": "jenkins", "project_id": issue.project_id, "secret": "other-jenkins-secret"}))
        .await.assert_created().json();
    let other_ci_hook = format!(
        "/webhooks/ci/jenkins/{}",
        another_receiver["endpoint_token"].as_str().unwrap()
    );
    let deliver_jenkins =
        |hook: &str, secret: &str, number, environment, message: &str, status: &str, verified_metadata| {
            let (git_ref, url, actor, timestamp) = if verified_metadata {
                (
                    "verified-ref",
                    "https://ci.example.test/verified",
                    "verified-actor",
                    "2026-12-12T00:00:00Z",
                )
            } else {
                (
                    "unverified-ref",
                    "https://ci.example.test/unverified",
                    "unverified-actor",
                    "2026-12-11T00:00:00Z",
                )
            };
            let body = serde_json::to_vec(&json!({
                "name": "acme/api", "environment": environment, "commit_message": message,
                "timestamp": timestamp, "actor": actor,
                "build": {"number": number, "status": status, "full_url": url,
                    "scm": {"branch": git_ref, "commit": "new-sha-no-push"}}
            }))
            .unwrap();
            app.post(hook.to_owned())
                .header("content-type", "application/json")
                .header("x-hub-signature-256", sign_github(secret, &body))
                .body(body)
        };
    for (number, environment) in [(108, None), (109, Some("race-production"))] {
        let first = deliver_jenkins(
            &ci_hook,
            "jenkins-secret",
            number,
            environment,
            &issue.key,
            "RUNNING",
            true,
        )
        .await
        .assert_ok()
        .json();
        assert_eq!(first["issue_id"], issue.id);
        for (hook, secret, status) in [
            (&other_ci_hook, "other-jenkins-secret", "FAILURE"),
            (&ci_hook, "jenkins-secret", "SUCCESS"),
            (&ci_hook, "jenkins-secret", "RUNNING"),
            (&ci_hook, "jenkins-secret", "FAILURE"),
        ] {
            let update = deliver_jenkins(hook, secret, number, environment, "", status, false)
                .await
                .assert_ok()
                .json();
            assert_eq!(update["issue_id"], json!(null));
        }
    }
    let race_page = app.get(&scoped_deployments).acting_as(&owner).await.assert_inertia();
    for key in ["pipelines", "deployments"] {
        let rows = race_page.page().props[key].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["status"], "conflicting");
        assert_eq!(rows[0]["git_ref"], "verified-ref");
        assert_eq!(rows[0]["web_url"], "https://ci.example.test/verified");
    }
    assert_eq!(race_page.page().props["deployments"][0]["actor_name"], "verified-actor");
    for (number, environment) in [(110, None), (111, Some("race-production"))] {
        deliver_jenkins(
            &ci_hook,
            "jenkins-secret",
            number,
            environment,
            &issue.key,
            "RUNNING",
            true,
        )
        .await
        .assert_ok();
        let advance = deliver_jenkins(&ci_hook, "jenkins-secret", number, environment, "", "SUCCESS", false);
        let conflict = deliver_jenkins(
            &ci_hook,
            "jenkins-secret",
            number,
            environment,
            &ambiguous_message,
            "SUCCESS",
            false,
        );
        let (advance, conflict) = tokio::join!(advance, conflict);
        advance.assert_ok();
        conflict.assert_ok();
    }
    let race_page = app.get(&scoped_deployments).acting_as(&owner).await.assert_inertia();
    assert_eq!(race_page.page().props["pipelines"].as_array().unwrap().len(), 1);
    assert_eq!(race_page.page().props["deployments"].as_array().unwrap().len(), 1);

    let scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Deployment access"
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Release owners",
        is_default: false,
    })
    .await?;
    create!(IssueSecurityLevelMember {
        issue_security_level_id: level.id,
        member_type: SecurityMemberType::User,
        member_id: Some(owner.id),
    })
    .await?;
    let mut project = Project::find_or_fail(issue.project_id).await?;
    update!(project {
        issue_security_scheme_id: Some(scheme.id)
    })
    .await?;
    update!(issue {
        security_level_id: Some(level.id)
    })
    .await?;
    let viewers = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Viewers"))
        .await?
        .expect("default Viewers role");
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: viewers.id,
        subject_type: SubjectType::User,
        subject_id: member.id,
    })
    .await?;

    for url in [&scoped_development, &scoped_deployments] {
        app.get(url).acting_as(&member).await.assert_not_found();
    }
    let deployments_page = app.get(&deployments).acting_as(&member).await.assert_inertia();
    let props = &deployments_page.page().props;
    assert_eq!(props["pipelines"], json!([]));
    assert_eq!(props["alertIncidents"], json!([]));
    assert_eq!(props["issueKeys"], json!({}));
    assert_eq!(props["deployments"], json!([]));
    assert_eq!(props["environments"], json!([]));
    app.get(&deployments).acting_as(&other_owner).await.assert_not_found();

    app.delete(format!("/issues/{}", issue.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.delete(format!(
        "/projects/{}/trash/purge?kind=issue&id={}",
        project.id, issue.id
    ))
    .acting_as(&owner)
    .header("accept", "application/json")
    .await
    .assert_ok();
    assert!(Issue::find(issue.id).await?.is_none());
    assert!(
        DevPipeline::first_where(DevPipeline::external_id.eq("jenkins:acme/api:101"))
            .await?
            .unwrap()
            .issue_id
            .is_none()
    );
    assert!(
        DevDeployment::first_where(DevDeployment::external_id.eq("jenkins:acme/api:102"))
            .await?
            .unwrap()
            .issue_id
            .is_none()
    );
    let deployments_page = app.get(&deployments).acting_as(&member).await.assert_inertia();
    for key in ["pipelines", "deployments", "environments", "alertIncidents"] {
        assert_eq!(deployments_page.page().props[key], json!([]));
    }
    app.get(&scoped_deployments).acting_as(&owner).await.assert_not_found();

    let body = serde_json::to_vec(&json!({
        "name": "acme/api", "environment": "production", "commit_message": other_issue["key"],
        "build": {"number": 107, "status": "SUCCESS", "scm": {"branch": "main", "commit": "deadbeef9999"}}
    }))
    .unwrap();
    let response = app
        .post(&ci_hook)
        .header("content-type", "application/json")
        .header("x-hub-signature-256", sign_github("jenkins-secret", &body))
        .body(body)
        .await
        .assert_ok()
        .json();
    assert_eq!(response["issue_id"], json!(null));
    let page = app.get(&other_scope).acting_as(&member).await.assert_inertia();
    assert_eq!(page.page().props["deployments"], json!([]));

    let github_receiver = app
        .post("/admin/ci-alert-receivers")
        .acting_as(&owner)
        .json(
            json!({"name": "GitHub Actions", "kind": "ci", "provider": "github_actions",
            "project_id": project.id, "secret": "actions-secret"}),
        )
        .await
        .assert_created()
        .json();
    let actions_hook = format!(
        "/webhooks/ci/github_actions/{}",
        github_receiver["endpoint_token"].as_str().unwrap()
    );
    for (run_id, environment) in [(201, None), (202, Some("rerun-production"))] {
        for (attempt, message, title, raw_status, conclusion, expected) in [
            (None, "", "", "completed", Some("failure"), None),
            (
                None,
                other_key,
                other_key,
                "completed",
                Some("success"),
                Some("success"),
            ),
            (None, "", "", "completed", Some("failure"), Some("success")),
            (None, other_key, "", "in_progress", None, Some("success")),
            (None, other_key, "", "completed", Some("failure"), Some("conflicting")),
            (None, other_key, "", "completed", Some("success"), Some("conflicting")),
            (Some(1), "", "", "completed", Some("failure"), Some("conflicting")),
            (Some(1), other_key, "", "in_progress", None, Some("running")),
            (Some(2), "", "", "completed", None, None),
            (Some(1), other_key, "", "completed", Some("failure"), None),
            (Some(2), other_key, "", "unknown", None, Some("completed")),
            (None, other_key, "", "completed", Some("failure"), Some("completed")),
            (Some(2), "", "", "completed", Some("success"), Some("success")),
            (Some(2), "", "", "completed", Some("failure"), Some("conflicting")),
            (Some(2), other_key, "", "in_progress", None, Some("conflicting")),
            (Some(3), other_key, "", "in_progress", None, Some("running")),
            (Some(3), other_key, issue_key, "completed", Some("failure"), None),
            (Some(4), other_key, "", "completed", Some("success"), None),
        ] {
            let body = serde_json::to_vec(&json!({"repository": {"full_name": "acme/api"}, "environment": environment,
                "workflow_run": {"id": run_id, "run_attempt": attempt, "head_sha": "actions-rerun-sha",
                    "head_branch": "main", "head_commit": {"message": message}, "display_title": title,
                    "status": raw_status, "conclusion": conclusion,
                    "html_url": if message.is_empty() { "https://ci.example.test/unverified" } else { "https://ci.example.test/verified" },
                    "updated_at": if attempt == Some(1) { "2026-12-12T00:00:00Z" } else { "2026-12-11T00:00:00Z" }}})).unwrap();
            app.post(&actions_hook)
                .header("content-type", "application/json")
                .header("X-GitHub-Event", "workflow_run")
                .header("x-hub-signature-256", sign_github("actions-secret", &body))
                .body(body)
                .await
                .assert_ok();
            let page = app.get(&other_scope).acting_as(&owner).await.assert_inertia();
            let prop = if environment.is_some() {
                "deployments"
            } else {
                "pipelines"
            };
            let row = page.page().props[prop]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["external_id"] == format!("gh-workflow:{run_id}"));
            assert_eq!(row.and_then(|row| row["status"].as_str()), expected);
            if let Some(row) = row {
                assert_eq!(row["web_url"], "https://ci.example.test/verified");
            }
        }
    }

    Ok(())
}
