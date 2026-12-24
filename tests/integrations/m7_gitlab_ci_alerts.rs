use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::issues::update::{UpdateIssueParams, update_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::config::services::gitlab_env_defaults;
use app::models::{
    AlertIncident, CiAlertReceiver, Comment, DevDeployment, DevPipeline, GitLabInstance, GitLabIssueSyncLink, Issue,
    IssueDevLink, IssueType, OrgRole, OrganizationMember, Project, ProjectRole, ProjectRoleAssignment, SubjectType,
    User, Worklog,
};
use app::services::enterprise_integrations::GitLabService;
use hmac::{Hmac, KeyInit, Mac};
use integration_gitlab::GitLabClient;
use integration_sdk::{PluginContext, SecretMap, SelfHostedTlsConfig, SsrfPolicy};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::validation::Sometimes;
use serde_json::{Value, json};
use sha2::Sha256;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

type HmacSha256 = Hmac<Sha256>;

#[derive(Default)]
struct MockGitLabState {
    token_calls: usize,
    refresh_calls: usize,
    hooks_created: Vec<Value>,
    branches_created: Vec<Value>,
    mrs_created: Vec<Value>,
    issues_created: Vec<Value>,
    issues_updated: Vec<Value>,
    notes_created: Vec<Value>,
}

async fn read_http_request(stream: &mut tokio::net::TcpStream) -> (String, String, String, String) {
    let mut buf = Vec::with_capacity(8192);
    let mut chunk = [0_u8; 4096];
    let mut expected_total = None;
    let mut header_end = None;

    loop {
        let n = stream.read(&mut chunk).await.unwrap_or(0);
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if header_end.is_none()
            && let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n")
        {
            let h_end = pos + 4;
            header_end = Some(h_end);
            let head_str = String::from_utf8_lossy(&buf[..pos]);
            let content_len = head_str
                .lines()
                .find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    if k.trim().eq_ignore_ascii_case("content-length") {
                        v.trim().parse::<usize>().ok()
                    } else {
                        None
                    }
                })
                .unwrap_or(0);
            expected_total = Some(h_end + content_len);
        }
        if let Some(total) = expected_total
            && buf.len() >= total
        {
            break;
        }
    }

    let raw = String::from_utf8_lossy(&buf).to_string();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let first_line = head.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_owned();
    let target = parts.next().unwrap_or("/").to_owned();
    (method, target, head.to_owned(), body.to_owned())
}

async fn spawn_mock_gitlab() -> (SocketAddr, Arc<Mutex<MockGitLabState>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind mock gitlab");
    let addr = listener.local_addr().unwrap();
    let state = Arc::new(Mutex::new(MockGitLabState::default()));
    let state_clone = Arc::clone(&state);

    tokio::spawn(async move {
        let base_url = format!("http://127.0.0.1:{}", addr.port());
        while let Ok((mut stream, _)) = listener.accept().await {
            let state_inner = Arc::clone(&state_clone);
            let base_inner = base_url.clone();
            tokio::spawn(async move {
                let (method, target, _head, body) = read_http_request(&mut stream).await;
                let path = target.split('?').next().unwrap_or("/");
                let (status, resp_json): (&str, Value) = {
                    let mut guard = state_inner.lock().unwrap();

                    match (method.as_str(), path) {
                        ("GET", "/api/v4/user") => ("200 OK", json!({ "id": 7, "username": "gitlab-bot" })),
                        ("GET", "/api/v4/version") => ("200 OK", json!({ "version": "17.4.0-ee" })),
                        ("GET", "/api/v4/groups") => (
                            "200 OK",
                            json!([
                                { "id": 10, "name": "Platform", "full_path": "platform", "web_url": format!("{base_inner}/platform") }
                            ]),
                        ),
                        ("GET", "/api/v4/projects") => (
                            "200 OK",
                            json!([
                                {
                                    "id": 42,
                                    "name": "core-api",
                                    "path_with_namespace": "platform/core-api",
                                    "default_branch": "main",
                                    "web_url": format!("{base_inner}/platform/core-api")
                                }
                            ]),
                        ),
                        ("POST", "/oauth/token") => {
                            guard.token_calls += 1;
                            if body.contains("refresh_token") {
                                guard.refresh_calls += 1;
                                (
                                    "200 OK",
                                    json!({
                                        "access_token": "gl-refreshed-access-tok",
                                        "refresh_token": "gl-refreshed-refresh-tok",
                                        "token_type": "Bearer",
                                        "expires_in": 7200
                                    }),
                                )
                            } else {
                                (
                                    "200 OK",
                                    json!({
                                        "access_token": "gl-initial-access-tok",
                                        "refresh_token": "gl-initial-refresh-tok",
                                        "token_type": "Bearer",
                                        "expires_in": 3600
                                    }),
                                )
                            }
                        }
                        ("POST", "/api/v4/projects/42/hooks") => {
                            let v: Value = serde_json::from_str(&body).unwrap_or_else(|_| json!({}));
                            guard.hooks_created.push(v.clone());
                            ("201 Created", json!({ "id": 888, "url": v["url"] }))
                        }
                        ("DELETE", p) if p.starts_with("/api/v4/projects/42/hooks/") => ("204 No Content", json!({})),
                        ("POST", "/api/v4/projects/42/repository/branches") => {
                            let v: Value = serde_json::from_str(&body).unwrap_or_else(|_| json!({}));
                            guard.branches_created.push(v.clone());
                            let bname = v["branch"].as_str().unwrap_or("feat/branch");
                            (
                                "201 Created",
                                json!({
                                    "name": bname,
                                    "commit": { "id": "deadbeef1234" },
                                    "web_url": format!("{base_inner}/platform/core-api/-/tree/{bname}")
                                }),
                            )
                        }
                        ("POST", "/api/v4/projects/42/merge_requests") => {
                            let v: Value = serde_json::from_str(&body).unwrap_or_else(|_| json!({}));
                            guard.mrs_created.push(v.clone());
                            (
                                "201 Created",
                                json!({
                                    "id": 500,
                                    "iid": 19,
                                    "title": v["title"].as_str().unwrap_or("MR"),
                                    "state": "opened",
                                    "web_url": format!("{base_inner}/platform/core-api/-/merge_requests/19")
                                }),
                            )
                        }
                        ("POST", "/api/v4/projects/42/issues") => {
                            let v: Value = serde_json::from_str(&body).unwrap_or_else(|_| json!({}));
                            guard.issues_created.push(v.clone());
                            (
                                "201 Created",
                                json!({
                                    "id": 700,
                                    "iid": 77,
                                    "title": v["title"].as_str().unwrap_or("Synced"),
                                    "description": v["description"],
                                    "state": "opened",
                                    "labels": v["labels"],
                                    "web_url": format!("{base_inner}/platform/core-api/-/issues/77")
                                }),
                            )
                        }
                        ("PUT", "/api/v4/projects/42/issues/77") => {
                            let v: Value = serde_json::from_str(&body).unwrap_or_else(|_| json!({}));
                            guard.issues_updated.push(v.clone());
                            (
                                "200 OK",
                                json!({
                                    "id": 700,
                                    "iid": 77,
                                    "title": v["title"].as_str().unwrap_or("Updated"),
                                    "description": v["description"],
                                    "state": "opened",
                                    "labels": v["labels"],
                                    "web_url": format!("{base_inner}/platform/core-api/-/issues/77")
                                }),
                            )
                        }
                        ("POST", "/api/v4/projects/42/issues/77/notes") => {
                            let v: Value = serde_json::from_str(&body).unwrap_or_else(|_| json!({}));
                            guard.notes_created.push(v);
                            ("201 Created", json!({ "id": 1, "body": "note" }))
                        }
                        _ => ("404 Not Found", json!({ "error": path })),
                    }
                };

                let bytes = if status.starts_with("204") {
                    Vec::new()
                } else {
                    resp_json.to_string().into_bytes()
                };
                let header = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                let _ = stream.write_all(header.as_bytes()).await;
                let _ = stream.write_all(&bytes).await;
            });
        }
    });

    (addr, state)
}

fn sign_hmac_sha256_hex(secret: &str, body: &[u8]) -> String {
    let mut mac = <HmacSha256 as KeyInit>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(body);
    hex::encode(mac.finalize().into_bytes())
}

#[laravel::test]
async fn gitlab_instance_oauth_refresh_branch_mr_smart_commits_and_bidirectional_sync(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let mut dev = User::factory().create().await?;
    update!(dev { email: "dev@acme.test" }).await?;
    let org = create_organization_with_defaults(&owner, "GitLab Org", Some("gl-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: dev.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "API", "name": "Core API", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("API"))
        .await?
        .unwrap();
    if let Some(dev_role) = ProjectRole::query()
        .filter(ProjectRole::organization_id.eq(org.id))
        .order_by(ProjectRole::id.asc())
        .first()
        .await?
    {
        create!(ProjectRoleAssignment {
            project_id: project.id,
            project_role_id: dev_role.id,
            subject_type: SubjectType::User,
            subject_id: dev.id,
        })
        .await?;
    }
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let issue = create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: owner.clone(),
        issue_type_id: task_type.id,
        status_id: None,
        priority_id: None,
        summary: "Implement GitLab Smart Commits".to_owned(),
        description_json: None,
        assignee_id: Some(dev.id),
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

    let (addr, mock_state) = spawn_mock_gitlab().await;
    let base_url = format!("http://127.0.0.1:{}", addr.port());

    // 1. Create GitLab instance + verify secrets encrypted & masked
    let inst_dto: Value = app
        .post("/admin/gitlab-instances")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "ACME GitLab",
            "base_url": base_url,
            "auth_mode": "pat",
            "token": "glpat-secret-123",
            "webhook_secret": "gl-hook-secret",
            "oauth_client_id": "gl-client-id",
            "oauth_client_secret": "gl-client-secret",
            "ssrf_allowlist": ["127.0.0.1/32"],
        }))
        .await
        .assert_status(201)
        .json();
    let inst_id = inst_dto["id"].as_u64().unwrap();
    assert_eq!(inst_dto["has_token"], true);
    assert_eq!(inst_dto["has_webhook_secret"], true);

    let db_inst = GitLabInstance::find_or_fail(inst_id).await?;
    assert!(
        !db_inst
            .token_ciphertext
            .as_deref()
            .unwrap()
            .contains("glpat-secret-123")
    );
    assert!(
        !db_inst
            .webhook_secret_ciphertext
            .as_deref()
            .unwrap()
            .contains("gl-hook-secret")
    );

    // 2. Test connection, groups, projects
    let test_rep: Value = app
        .post(format!("/admin/gitlab-instances/{inst_id}/test-connection"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({}))
        .await
        .assert_status(200)
        .json();
    assert_eq!(test_rep["reachable"], true);
    assert_eq!(test_rep["authenticated"], true);
    assert_eq!(test_rep["username"], "gitlab-bot");

    let groups_resp: Value = app
        .get(format!("/admin/gitlab-instances/{inst_id}/groups"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_status(200)
        .json();
    assert_eq!(groups_resp["groups"][0]["full_path"], "platform");

    let projs_resp: Value = app
        .get(format!("/admin/gitlab-instances/{inst_id}/projects"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_status(200)
        .json();
    assert_eq!(projs_resp["projects"][0]["path_with_namespace"], "platform/core-api");

    // 3. GitLab OAuth 3LO authorize + state check + callback + expired token refresh
    let auth_resp = app
        .get(format!("/admin/gitlab-instances/{inst_id}/oauth/authorize"))
        .acting_as(&owner)
        .await;
    auth_resp.assert_redirect();
    let location = auth_resp.header("location").unwrap();
    let parsed_loc = url::Url::parse(location).unwrap();
    let state_param = parsed_loc
        .query_pairs()
        .find(|(k, _)| k == "state")
        .map(|(_, v)| v.to_string())
        .unwrap();

    // Invalid state fails with 403
    app.get(format!(
        "/admin/gitlab-instances/{inst_id}/oauth/callback?code=bad&state=wrong-state"
    ))
    .with_cookies_from(&auth_resp)
    .acting_as(&owner)
    .await
    .assert_status(403);

    // Re-initiate authorize to store fresh state, then complete callback
    let auth_resp2 = app
        .get(format!("/admin/gitlab-instances/{inst_id}/oauth/authorize"))
        .acting_as(&owner)
        .await;
    let loc2 = url::Url::parse(auth_resp2.header("location").unwrap()).unwrap();
    let state2 = loc2
        .query_pairs()
        .find(|(k, _)| k == "state")
        .map(|(_, v)| v.to_string())
        .unwrap();
    let cb_resp: Value = app
        .get(format!(
            "/admin/gitlab-instances/{inst_id}/oauth/callback?code=auth-code-xyz&state={state2}"
        ))
        .with_cookies_from(&auth_resp2)
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_status(200)
        .json();
    assert_eq!(cb_resp["connected"], true);
    assert_eq!(cb_resp["instance"]["oauth_connected"], true);
    assert_ne!(state_param, state2);

    // Force OAuth expiry and verify automatic token refresh
    let mut mut_inst = GitLabInstance::find_or_fail(inst_id).await?;
    let past = laravel::time::Timestamp::from_second(1_000_000).unwrap();
    update!(mut_inst {
        oauth_expires_at: Some(past),
    })
    .await?;
    GitLabService::ensure_fresh_oauth_token(&mut mut_inst).await?;
    assert_eq!(mock_state.lock().unwrap().refresh_calls, 1);

    // Restore PAT mode for deterministic repo tests
    update!(mut_inst { auth_mode: "pat" }).await?;

    // 4. Map repository + register webhook + create branch & MR
    let map_dto: Value = app
        .post(format!("/projects/{}/gitlab/repo-mappings", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "gitlab_instance_id": inst_id,
            "gitlab_project_id": "42",
            "path_with_namespace": "platform/core-api",
            "smart_commits_enabled": true,
            "bidirectional_issue_sync": true,
            "register_webhook": true,
        }))
        .await
        .assert_status(201)
        .json();
    let mapping_id = map_dto["id"].as_u64().unwrap();
    assert_eq!(map_dto["remote_webhook_id"], 888);

    app.post(format!("/issues/{}/gitlab/branches", issue.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "mapping_id": mapping_id,
            "branch_name": "feat/API-1-smart-commits",
        }))
        .await
        .assert_status(201);

    app.post(format!("/issues/{}/gitlab/merge-requests", issue.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "mapping_id": mapping_id,
            "title": "API-1 Implement Smart Commits",
            "source_branch": "feat/API-1-smart-commits",
        }))
        .await
        .assert_status(201);

    assert!(
        IssueDevLink::query()
            .filter(IssueDevLink::issue_id.eq(issue.id))
            .count()
            .await?
            >= 2
    );

    // 5. Fail-closed GitLab instance webhook + Strict Smart Commit author attribution
    let hook_url = format!("/webhooks/gitlab/instance/{inst_id}");
    app.post(&hook_url)
        .header("x-gitlab-event", "Push Hook")
        .json(json!({ "object_kind": "push" }))
        .await
        .assert_status(401);

    app.post(&hook_url)
        .header("x-gitlab-token", "wrong-secret")
        .header("x-gitlab-event", "Push Hook")
        .json(json!({ "object_kind": "push" }))
        .await
        .assert_status(401);

    // Stranger commit email must NEVER fall back to org admin for #time/#comment
    let stranger_push = json!({
        "object_kind": "push",
        "ref": "refs/heads/feat/API-1-smart-commits",
        "project": { "path_with_namespace": "platform/core-api", "web_url": format!("{base_url}/platform/core-api") },
        "commits": [
            {
                "id": "aaa111222333",
                "message": "API-1 #time 2h #comment Spoofed worklog attempt",
                "url": format!("{base_url}/platform/core-api/-/commit/aaa111222333"),
                "author": { "name": "Stranger", "email": "stranger@untrusted.example" }
            }
        ]
    });
    let stranger_resp: Value = app
        .post(&hook_url)
        .header("x-gitlab-token", "gl-hook-secret")
        .header("x-gitlab-event", "Push Hook")
        .json(stranger_push)
        .await
        .assert_status(200)
        .json();
    assert_eq!(stranger_resp["smart_worklogs"], 0);
    assert_eq!(stranger_resp["smart_comments"], 0);
    assert_eq!(
        Worklog::query().filter(Worklog::issue_id.eq(issue.id)).count().await?,
        0
    );

    let early_pipeline = json!({
        "object_kind": "pipeline",
        "project": {"path_with_namespace": "platform/core-api"},
        "object_attributes": {
            "id": 501, "ref": "private/pending", "sha": "bbb444555666", "status": "running",
            "url": "https://ci.example.test/private", "duration": 99
        }
    });
    app.post(&hook_url)
        .header("x-gitlab-token", "gl-hook-secret")
        .header("x-gitlab-event", "Pipeline Hook")
        .json(early_pipeline)
        .await
        .assert_ok();
    let pending_pipeline = DevPipeline::first_where(
        DevPipeline::project_id.eq(project.id) & DevPipeline::external_id.eq("gl-pipeline:501"),
    )
    .await?
    .unwrap();
    assert_eq!(pending_pipeline.issue_association_state, "pending");
    assert_eq!(pending_pipeline.issue_id, None);
    let page = app
        .get(format!("/projects/{}/deployments", project.id))
        .acting_as(&owner)
        .await
        .assert_inertia();
    assert_eq!(page.page().props["pipelines"], json!([]));

    // Verified org member commit email attributes worklog + comment to `dev`
    let member_push = json!({
        "object_kind": "push",
        "ref": "refs/heads/feat/API-1-smart-commits",
        "project": { "path_with_namespace": "platform/core-api", "web_url": format!("{base_url}/platform/core-api") },
        "commits": [
            {
                "id": "bbb444555666",
                "message": "API-1 #time 1h 15m #comment Fixed concurrency issue",
                "url": format!("{base_url}/platform/core-api/-/commit/bbb444555666"),
                "author": { "name": "Dev User", "email": "dev@acme.test" }
            }
        ]
    });
    let member_resp: Value = app
        .post(&hook_url)
        .header("x-gitlab-token", "gl-hook-secret")
        .header("x-gitlab-event", "Push Hook")
        .json(member_push)
        .await
        .assert_status(200)
        .json();
    assert_eq!(member_resp["smart_worklogs"], 1);
    assert_eq!(member_resp["smart_comments"], 1);
    let wl = Worklog::first_where(Worklog::issue_id.eq(issue.id)).await?.unwrap();
    assert_eq!(wl.author_id, dev.id);
    assert_eq!(wl.time_spent_minutes, 75);
    let cmt = Comment::first_where(Comment::issue_id.eq(issue.id)).await?.unwrap();
    assert_eq!(cmt.author_id, dev.id);

    let other_issue = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .json(json!({"issue_type_id": task_type.id, "summary": "Second GitLab issue"}))
        .await
        .assert_created()
        .json();
    let other_key = other_issue["key"].as_str().unwrap();
    let repo = json!({"path_with_namespace": "platform/core-api", "web_url": format!("{base_url}/platform/core-api")});
    app.post(&hook_url)
        .header("x-gitlab-token", "gl-hook-secret")
        .header("x-gitlab-event", "Push Hook")
        .json(json!({
            "object_kind": "push", "ref": "refs/heads/main", "project": repo,
            "commits": [{"id": "badcab123", "message": format!("{} {other_key}: restricted metadata", issue.key)}]
        }))
        .await
        .assert_ok();
    for (index, key) in [issue.key.as_str(), other_key, issue.key.as_str()]
        .into_iter()
        .enumerate()
    {
        app.post(&hook_url)
            .header("x-gitlab-token", "gl-hook-secret")
            .header("x-gitlab-event", "Push Hook")
            .json(json!({
                "object_kind": "push",
                "ref": "refs/heads/main",
                "project": repo,
                "commits": [{"id": "012345abcdef", "message": format!("{key}: update")}]
            }))
            .await
            .assert_ok();
        if index == 0 {
            app.post(&hook_url)
                .header("x-gitlab-token", "gl-hook-secret")
                .header("x-gitlab-event", "Pipeline Hook")
                .json(json!({
                    "object_kind": "pipeline", "project": repo,
                    "object_attributes": {"id": 500, "ref": "main", "sha": "012345abcdef", "status": "success"}
                }))
                .await
                .assert_ok();
            let page = app
                .get(format!("/projects/{}/deployments?issue={}", project.id, issue.key))
                .acting_as(&owner)
                .await
                .assert_inertia();
            assert_eq!(page.page().props["pipelines"][0]["external_id"], "gl-pipeline:500");
        }
    }
    for (id, sha) in [(501, "bbb444555666"), (502, "012345abcdef")] {
        app.post(&hook_url)
            .header("x-gitlab-token", "gl-hook-secret")
            .header("x-gitlab-event", "Pipeline Hook")
            .json(json!({
                "object_kind": "pipeline",
                "project": repo,
                "object_attributes": {"id": id, "ref": "main", "sha": sha, "status": "success"}
            }))
            .await
            .assert_ok();
        let pipeline = DevPipeline::first_where(
            DevPipeline::project_id.eq(project.id) & DevPipeline::external_id.eq(format!("gl-pipeline:{id}")),
        )
        .await?
        .unwrap();
        assert_eq!(pipeline.issue_id, (id == 501).then_some(issue.id));
        assert_eq!(
            pipeline.issue_association_state,
            if id == 501 { "verified" } else { "quarantined" }
        );
        if id == 501 {
            assert_eq!(pipeline.id, pending_pipeline.id);
            assert_eq!(pipeline.status, "success");
            assert_eq!(pipeline.git_ref, "main");
            assert_ne!(pipeline.web_url, pending_pipeline.web_url);
            assert_eq!(pipeline.duration_secs, None);
        }
    }
    let page = app
        .get(format!("/projects/{}/deployments", project.id))
        .acting_as(&owner)
        .await
        .assert_inertia();
    let pipelines = page.page().props["pipelines"].as_array().unwrap();
    assert_eq!(pipelines.len(), 1);
    assert_eq!(pipelines[0]["external_id"], "gl-pipeline:501");
    let issue_page = app
        .get(format!("/browse/{}", issue.key))
        .acting_as(&owner)
        .await
        .assert_inertia();
    let pipelines = issue_page.page().props["devPipelines"].as_array().unwrap();
    assert_eq!(pipelines.len(), 1);
    assert_eq!(pipelines[0]["external_id"], "gl-pipeline:501");
    for key in [issue.key.as_str(), other_key] {
        for (url, prop) in [
            (format!("/projects/{}/development?issue={key}", project.id), "devLinks"),
            (format!("/browse/{key}"), "devLinks"),
        ] {
            let page = app.get(&url).acting_as(&owner).await.assert_inertia();
            let links = page.page().props[prop].as_array().unwrap();
            for sha in ["012345abcdef", "badcab123"] {
                let shown = links.iter().filter(|link| link["external_id"] == sha).count();
                assert_eq!(shown, 1, "{url} shows {sha} once although no build may be tied to it");
            }
        }
    }

    let deployments_url = format!("/projects/{}/deployments?issue={}", project.id, issue.key);
    for (status, expected) in [
        ("manual", "pending"),
        ("manual", "pending"),
        ("waiting_for_resource", "pending"),
        ("running", "running"),
        ("waiting_for_resource", "running"),
        ("success", "success"),
        ("manual", "success"),
    ] {
        app.post(&hook_url)
            .header("x-gitlab-token", "gl-hook-secret")
            .header("x-gitlab-event", "Pipeline Hook")
            .json(json!({
                "object_kind": "pipeline", "project": repo,
                "object_attributes": {"id": 503, "ref": "main", "sha": "bbb444555666", "status": status}
            }))
            .await
            .assert_ok();
        app.post(&hook_url)
            .header("x-gitlab-token", "gl-hook-secret")
            .header("x-gitlab-event", "Deployment Hook")
            .json(json!({
                "object_kind": "deployment", "project": repo, "deployment_id": 504,
                "environment": "production", "ref": "main", "sha": "bbb444555666", "status": status
            }))
            .await
            .assert_ok();

        let page = app.get(&deployments_url).acting_as(&owner).await.assert_inertia();
        for (prop, external_id) in [("pipelines", "gl-pipeline:503"), ("deployments", "gl-deploy:504")] {
            let row = page.page().props[prop]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["external_id"] == external_id)
                .unwrap();
            assert_eq!(row["status"], expected, "{external_id}: {status}");
            assert_eq!(row["issue_id"], issue.id);
        }
    }

    // 6. Bi-directional GitLab Issue Sync + SHA-256 loop suppression
    let gl_issue_hook = json!({
        "object_kind": "issue",
        "project": { "path_with_namespace": "platform/core-api", "web_url": format!("{base_url}/platform/core-api") },
        "object_attributes": {
            "id": 700,
            "iid": 77,
            "title": "GitLab Incident #77",
            "description": "Synced from GitLab",
            "state": "opened",
            "action": "open",
            "url": format!("{base_url}/platform/core-api/-/issues/77")
        },
        "labels": []
    });
    let gl_sync_resp: Value = app
        .post(&hook_url)
        .header("x-gitlab-token", "gl-hook-secret")
        .header("x-gitlab-event", "Issue Hook")
        .json(gl_issue_hook.clone())
        .await
        .assert_status(200)
        .json();
    let synced_issue_id = gl_sync_resp["synced_issue_ids"][0].as_u64().unwrap();
    let synced_issue = Issue::find_or_fail(synced_issue_id).await?;
    assert_eq!(synced_issue.summary, "GitLab Incident #77");
    assert!(
        GitLabIssueSyncLink::first_where(GitLabIssueSyncLink::issue_id.eq(synced_issue_id))
            .await?
            .is_some()
    );

    // Outbound sync with identical canonical content is suppressed (0 PUTs)
    GitLabService::sync_issue_to_gitlab(&synced_issue, None).await?;
    assert_eq!(mock_state.lock().unwrap().issues_updated.len(), 0);

    // Updating issue summary in Compasify pushes a single PUT to GitLab & updates hash
    let updated_issue = update_issue(
        synced_issue,
        &owner,
        UpdateIssueParams {
            summary: Sometimes::Present("GitLab Incident #77 (Triaged)".to_owned()),
            ..Default::default()
        },
        0,
    )
    .await?;
    GitLabService::sync_issue_to_gitlab(&updated_issue, None).await?;
    assert_eq!(mock_state.lock().unwrap().issues_updated.len(), 1);

    let before = GitLabIssueSyncLink::first_where(GitLabIssueSyncLink::issue_id.eq(synced_issue_id))
        .await?
        .unwrap();
    let workflow =
        app::services::workflow_engine::WorkflowEngine::resolve_workflow(&project, updated_issue.issue_type_id)
            .await?
            .unwrap();
    let done = app::models::Status::first_where(
        app::models::Status::organization_id.eq(org.id) & app::models::Status::slug.eq("done"),
    )
    .await?
    .unwrap();
    use app::models::WorkflowTransition;
    let mut edge = WorkflowTransition::first_where(
        WorkflowTransition::workflow_id.eq(workflow.id) & WorkflowTransition::to_status_id.eq(done.id),
    )
    .await?
    .unwrap();
    update!(edge {
        validators: json!([{"type":"handoff","version":1,"outputs":["test_report"]}])
    })
    .await?;
    let mut close = gl_issue_hook;
    close["object_attributes"]["state"] = json!("closed");
    close["object_attributes"]["action"] = json!("close");
    let mut first_seen_closed = close.clone();
    first_seen_closed["object_attributes"]["id"] = json!(701);
    first_seen_closed["object_attributes"]["iid"] = json!(78);
    first_seen_closed["object_attributes"]["title"] = json!("Closed before first sync");
    let rejected: Value = app
        .post(&hook_url)
        .header("x-gitlab-token", "gl-hook-secret")
        .header("x-gitlab-event", "Issue Hook")
        .json(first_seen_closed.clone())
        .await
        .assert_ok()
        .json();
    assert_eq!(rejected["synced_issue_ids"], json!([]));
    assert_eq!(rejected["warnings"].as_array().unwrap().len(), 1);
    assert!(
        !GitLabIssueSyncLink::query()
            .filter(GitLabIssueSyncLink::gitlab_issue_iid.eq(78u64))
            .exists()
            .await?
    );
    assert!(
        !Issue::query()
            .filter(Issue::summary.eq("Closed before first sync"))
            .exists()
            .await?
    );
    let rejected: Value = app
        .post(&hook_url)
        .header("x-gitlab-token", "gl-hook-secret")
        .header("x-gitlab-event", "Issue Hook")
        .json(close.clone())
        .await
        .assert_ok()
        .json();
    assert_eq!(rejected["synced_issue_ids"], json!([]));
    assert_eq!(rejected["warnings"].as_array().unwrap().len(), 1);
    use app::models::IntegrationDeliveryLog;
    let logs = IntegrationDeliveryLog::query()
        .filter(
            IntegrationDeliveryLog::organization_id.eq(org.id)
                & IntegrationDeliveryLog::event_name.eq("gitlab.issue_sync_denied"),
        )
        .get()
        .await?;
    assert_eq!(logs.len(), 2);
    assert!(
        logs.iter()
            .all(|l| l.status_code == Some(422) && !l.payload_excerpt.to_string().contains("Incident"))
    );
    assert_eq!(
        Issue::find_or_fail(synced_issue_id).await?.summary,
        updated_issue.summary
    );
    assert_eq!(
        GitLabIssueSyncLink::find_or_fail(before.id).await?.last_synced_hash,
        before.last_synced_hash
    );
    assert_eq!(
        Issue::find_or_fail(synced_issue_id).await?.status_id,
        updated_issue.status_id
    );
    update!(edge { validators: json!([]) }).await?;
    let retry: Value = app
        .post(&hook_url)
        .header("x-gitlab-token", "gl-hook-secret")
        .header("x-gitlab-event", "Issue Hook")
        .json(close)
        .await
        .assert_ok()
        .json();
    assert_eq!(retry["synced_issue_ids"], json!([synced_issue_id]));
    assert_eq!(Issue::find_or_fail(synced_issue_id).await?.status_id, done.id);

    // The organization-wide Done status is no longer reachable here.
    use app::models::{Status, StatusCategory, WorkflowStatus};
    let shipped = create!(Status {
        organization_id: org.id,
        name: "Shipped",
        slug: "shipped",
        category: StatusCategory::Done,
        is_system: false
    })
    .await?;
    create!(WorkflowStatus {
        workflow_id: workflow.id,
        status_id: shipped.id
    })
    .await?;
    update!(edge {
        to_status_id: shipped.id
    })
    .await?;
    let imported: Value = app
        .post(&hook_url)
        .header("x-gitlab-token", "gl-hook-secret")
        .header("x-gitlab-event", "Issue Hook")
        .json(first_seen_closed)
        .await
        .assert_ok()
        .json();
    let imported_id = imported["synced_issue_ids"][0].as_u64().unwrap();
    assert_eq!(Issue::find_or_fail(imported_id).await?.status_id, shipped.id);

    Ok(())
}

#[laravel::test]
async fn ci_webhooks_and_concurrent_alert_incident_dedup(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let org = create_organization_with_defaults(&owner, "CI Alert Org", Some("ci-org")).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "OPS", "name": "Ops Project", "template": "kanban" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("OPS"))
        .await?
        .unwrap();
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let _issue = create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: owner.clone(),
        issue_type_id: task_type.id,
        status_id: None,
        priority_id: None,
        summary: "Deploy OPS-1 to Staging".to_owned(),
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
    .await?;

    // 1. Create CI & Alert receivers with secrets
    let ci_dto: Value = app
        .post("/admin/ci-alert-receivers")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Jenkins CI",
            "kind": "ci",
            "provider": "jenkins",
            "project_id": project.id,
            "secret": "jenkins-ci-secret",
        }))
        .await
        .assert_status(201)
        .json();
    let ci_token = ci_dto["endpoint_token"].as_str().unwrap().to_owned();

    let alert_dto: Value = app
        .post("/admin/ci-alert-receivers")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Sentry Production",
            "kind": "alert",
            "provider": "sentry",
            "project_id": project.id,
            "secret": "sentry-webhook-secret",
        }))
        .await
        .assert_status(201)
        .json();
    let alert_token = alert_dto["endpoint_token"].as_str().unwrap().to_owned();

    // 2. Fail-closed checks on CI & Alert webhooks
    app.post(format!("/webhooks/ci/jenkins/{ci_token}"))
        .json(json!({ "name": "ops/api", "build": { "number": 42, "status": "SUCCESS" } }))
        .await
        .assert_status(401);

    app.post(format!("/webhooks/alerts/sentry/{alert_token}"))
        .header("sentry-hook-signature", "deadbeef")
        .json(json!({ "action": "triggered" }))
        .await
        .assert_status(401);

    // 3. Valid CI pipeline + deployment webhooks
    let ci_pipeline_body = serde_json::to_vec(&json!({
        "name": "ops/core-api",
        "build": {
            "number": 101,
            "status": "SUCCESS",
            "full_url": "https://ci.example.com/job/101",
            "scm": { "branch": "feat/OPS-1-deploy", "commit": "abc1234" }
        }
    }))
    .unwrap();
    let ci_sig = format!(
        "sha256={}",
        sign_hmac_sha256_hex("jenkins-ci-secret", &ci_pipeline_body)
    );
    app.post(format!("/webhooks/ci/jenkins/{ci_token}"))
        .header("content-type", "application/json")
        .header("x-hub-signature-256", &ci_sig)
        .body(ci_pipeline_body)
        .await
        .assert_status(200);
    assert_eq!(
        DevPipeline::query()
            .filter(DevPipeline::project_id.eq(project.id))
            .count()
            .await?,
        1
    );

    let ci_deploy_body = serde_json::to_vec(&json!({
        "name": "ops/core-api",
        "environment": "staging",
        "build": {
            "number": 102,
            "status": "SUCCESS",
            "full_url": "https://ci.example.com/job/102",
            "scm": { "branch": "feat/OPS-1-deploy", "commit": "abc1235" }
        }
    }))
    .unwrap();
    let ci_dep_sig = format!("sha256={}", sign_hmac_sha256_hex("jenkins-ci-secret", &ci_deploy_body));
    app.post(format!("/webhooks/ci/jenkins/{ci_token}"))
        .header("content-type", "application/json")
        .header("x-hub-signature-256", &ci_dep_sig)
        .body(ci_deploy_body)
        .await
        .assert_status(200);
    assert_eq!(
        DevDeployment::query()
            .filter(DevDeployment::project_id.eq(project.id))
            .count()
            .await?,
        1
    );

    // 4. 5 concurrent firing Sentry alerts with same fingerprint -> strictly 1 AlertIncident, 1 Issue, occurrence_count == 5!
    let receiver_model = CiAlertReceiver::first_where(CiAlertReceiver::endpoint_token.eq(&alert_token))
        .await?
        .unwrap();
    let headers = vec![("content-type".to_owned(), "application/json".to_owned())];
    let sentry_firing_bytes = serde_json::to_vec(&json!({
        "action": "triggered",
        "data": {
            "issue": {
                "id": "SENTRY-FP-777",
                "title": "NullPointerException in CheckoutHandler",
                "level": "error",
                "permalink": "https://sentry.example.com/issues/777/"
            },
            "event": {
                "event_id": "evt-999",
                "title": "NullPointerException in CheckoutHandler",
                "level": "error",
                "web_url": "https://sentry.example.com/issues/777/"
            }
        }
    }))
    .unwrap();

    let (r1, r2, r3, r4, r5) = tokio::join!(
        GitLabService::process_alert_webhook(&receiver_model, &headers, &sentry_firing_bytes),
        GitLabService::process_alert_webhook(&receiver_model, &headers, &sentry_firing_bytes),
        GitLabService::process_alert_webhook(&receiver_model, &headers, &sentry_firing_bytes),
        GitLabService::process_alert_webhook(&receiver_model, &headers, &sentry_firing_bytes),
        GitLabService::process_alert_webhook(&receiver_model, &headers, &sentry_firing_bytes),
    );
    r1?;
    r2?;
    r3?;
    r4?;
    r5?;

    let incidents = AlertIncident::query()
        .filter(AlertIncident::project_id.eq(project.id))
        .get()
        .await?;
    assert_eq!(incidents.len(), 1);
    assert_eq!(incidents[0].occurrence_count, 5);
    assert_eq!(incidents[0].status, "firing");
    let linked_issue_id = incidents[0].issue_id.expect("auto-created issue");

    // 5. Resolved alert webhook via HTTP with valid Sentry signature transitions incident to resolved
    let sentry_resolved_bytes = serde_json::to_vec(&json!({
        "action": "resolved",
        "data": {
            "issue": {
                "id": "SENTRY-FP-777",
                "title": "NullPointerException in CheckoutHandler",
                "level": "error",
                "status": "resolved",
                "permalink": "https://sentry.example.com/issues/777/"
            }
        }
    }))
    .unwrap();
    let sentry_sig = sign_hmac_sha256_hex("sentry-webhook-secret", &sentry_resolved_bytes);
    app.post(format!("/webhooks/alerts/sentry/{alert_token}"))
        .header("content-type", "application/json")
        .header("sentry-hook-signature", &sentry_sig)
        .body(sentry_resolved_bytes)
        .await
        .assert_status(200);

    let resolved_inc = AlertIncident::find_or_fail(incidents[0].id).await?;
    assert_eq!(resolved_inc.status, "resolved");
    assert!(resolved_inc.resolved_at.is_some());
    assert_eq!(
        Comment::query()
            .filter(Comment::issue_id.eq(linked_issue_id))
            .count()
            .await?,
        1
    );

    // 6. Deployments Inertia page renders cleanly
    app.get(format!("/projects/{}/deployments", project.id))
        .acting_as(&owner)
        .await
        .assert_ok();

    Ok(())
}

#[tokio::test]
#[ignore = "Read-only probe against optional local .env GITLAB_* server"]
async fn env_gitlab_readonly_probe() {
    let defaults = gitlab_env_defaults();
    let Some(base_url) = defaults.base_url else {
        eprintln!("Skipping env_gitlab_readonly_probe: GITLAB_URL not set");
        return;
    };
    let mut secrets = SecretMap::new();
    if let Some(tok) = defaults.token {
        secrets.insert("api_token", tok);
    }
    let ctx = PluginContext {
        organization_id: 0,
        project_id: None,
        config: json!({
            "base_url": base_url,
            "auth_mode": "pat",
        }),
        secrets,
        ssrf_policy: SsrfPolicy::new(defaults.ssrf_allowlist),
        tls: SelfHostedTlsConfig {
            custom_ca_pem: defaults.custom_ca_pem,
            allow_insecure_tls: defaults.allow_insecure_tls,
            timeout_secs: 15,
        },
    };
    let report = GitLabClient::new()
        .test_connection(&ctx)
        .await
        .expect("read-only GET GitLab probe should succeed");
    assert!(report.reachable);
    assert!(report.authenticated);
}
