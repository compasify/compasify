use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    DevIntegration, Issue, IssueDevLink, IssueType, OrgRole, OrganizationMember, Project, Status, StatusCategory, User,
};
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

/// Answers the few GitLab reads that linking a pasted address needs.
async fn spawn_gitlab() -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let web = base.clone();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut buffer = vec![0; 8192];
            let size = stream.read(&mut buffer).await.unwrap_or(0);
            let head = String::from_utf8_lossy(&buffer[..size]).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            let (status, body) = match path.as_str() {
                "/api/v4/projects/42/merge_requests/30" => (
                    "200 OK",
                    json!({
                        "iid": 30, "title": "No key here", "state": "opened", "source_branch": "patch-1",
                        "target_branch": "main", "web_url": format!("{web}/acme/web/-/merge_requests/30"),
                    }),
                ),
                "/api/v4/projects/42/repository/branches/patch%2Fone" => {
                    ("200 OK", json!({ "name": "patch/one", "commit": { "id": "abc" } }))
                }
                list if list.starts_with("/api/v4/projects/43/repository/branches?") => ("200 OK", json!([])),
                list if list.starts_with("/api/v4/projects/43/merge_requests?") => (
                    "200 OK",
                    json!([
                        {
                            "iid": 50, "title": "Named by a commit", "state": "opened", "source_branch": "patch-50",
                            "target_branch": "main", "web_url": format!("{web}/acme/web/-/merge_requests/50"),
                            "author": { "username": "author.gl" },
                            "reviewers": [{ "username": "dev.gl", "state": "active" }],
                        },
                        {
                            "iid": 51, "title": "Named by a comment", "state": "opened", "source_branch": "patch-51",
                            "target_branch": "main", "web_url": format!("{web}/acme/web/-/merge_requests/51"),
                            "reviewers": [{ "username": "dev.gl", "state": "active" }],
                        },
                        {
                            "iid": 52, "title": "Only an internal note", "state": "opened", "source_branch": "patch-52",
                            "target_branch": "main", "web_url": format!("{web}/acme/web/-/merge_requests/52"),
                        },
                    ]),
                ),
                "/api/v4/projects/43/merge_requests/50/reviewers" => (
                    "200 OK",
                    json!([{ "user": { "username": "dev.gl", "state": "active" }, "state": "unreviewed" }]),
                ),
                "/api/v4/projects/43/merge_requests/51/reviewers" => (
                    "200 OK",
                    json!([{ "user": { "username": "dev.gl", "state": "active" }, "state": "approved" }]),
                ),
                "/api/v4/projects/43/merge_requests/50/commits?per_page=100" => (
                    "200 OK",
                    json!([{ "id": "c50c50c50c50", "message": "Fix for KAN-1", "web_url": "" }]),
                ),
                "/api/v4/projects/43/merge_requests/51/notes?per_page=100" => {
                    ("200 OK", json!([{ "body": "see #kan-1", "system": false }]))
                }
                "/api/v4/projects/43/merge_requests/52/notes?per_page=100" => {
                    ("200 OK", json!([{ "body": "secretly KAN-1", "internal": true }]))
                }
                quiet if quiet.contains("/merge_requests/5") => ("200 OK", json!([])),
                _ => ("404 Not Found", json!({ "message": "404 Not found" })),
            };
            let body = body.to_string();
            let _ = stream
                .write_all(
                    format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                )
                .await;
        }
    });
    base
}

async fn new_project(app: &Application, owner: &User, org_id: u64, key: &str) -> laravel::Result<Project> {
    app.post("/projects")
        .acting_as(owner)
        .json(json!({ "key": key, "name": format!("Project {key}"), "template": "kanban" }))
        .await
        .assert_redirect();
    Ok(
        Project::first_where(Project::organization_id.eq(org_id) & Project::key.eq(key))
            .await?
            .unwrap(),
    )
}

#[laravel::test]
async fn commits_comments_and_pasted_addresses_link_issues_reliably(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let org = create_organization_with_defaults(&owner, "Link Org", Some("link-org")).await?;
    let project = new_project(&app, &owner, org.id, "KAN").await?;
    let other_project = new_project(&app, &owner, org.id, "OPS").await?;
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let first = new_issue(&owner, &project, task.id, "First").await?;
    let second = new_issue(&owner, &project, task.id, "Second").await?;
    let elsewhere = new_issue(&owner, &other_project, task.id, "In another project").await?;
    let pasted = new_issue(&owner, &project, task.id, "Linked by hand").await?;

    let gitlab = spawn_gitlab().await;
    let instance: Value = app
        .post("/admin/gitlab-instances")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "GitLab", "base_url": gitlab, "auth_mode": "pat", "token": "test-token",
            "webhook_secret": "test-hook", "ssrf_allowlist": ["127.0.0.1/32"],
        }))
        .await
        .json();
    app.post(format!("/projects/{}/gitlab/repo-mappings", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "gitlab_instance_id": instance["id"], "gitlab_project_id": "42", "path_with_namespace": "acme/web",
        }))
        .await
        .assert_status(201);

    let hook_url = format!("/webhooks/gitlab/instance/{}", instance["id"]);
    let repository = json!({ "id": 42, "path_with_namespace": "acme/web", "web_url": format!("{gitlab}/acme/web") });
    let send = async |event: &str, body: Value| -> Value {
        app.post(&hook_url)
            .header("x-gitlab-token", "test-hook")
            .header("x-gitlab-event", event)
            .json(body)
            .await
            .assert_ok()
            .json()
    };
    let visible = async |issue: &Issue| -> Vec<Value> {
        app.get(format!("/browse/{}", issue.key))
            .acting_as(&owner)
            .await
            .assert_ok()
            .assert_inertia()
            .page()
            .props["devLinks"]
            .as_array()
            .unwrap()
            .clone()
    };

    // One commit names three issues in two projects, and its command runs once although GitLab repeats the commit.
    let push = |branch: &str, after: &str| {
        json!({
            "object_kind": "push", "ref": format!("refs/heads/{branch}"), "after": after, "project": repository,
            "commits": [{
                "id": "aaaaaaaaaaaa",
                "message": format!("#{} #time 1h\nAlso #{} and {}", first.key, second.key.to_lowercase(), elsewhere.key),
                "author": { "name": "Owner", "email": owner.email },
            }],
        })
    };
    let branch = format!("feat/{}-login", first.key.to_lowercase());
    let summary = send("Push Hook", push(&branch, "aaaaaaaaaaaa")).await;
    assert_eq!(summary["smart_worklogs"], 1, "{summary}");
    let repeated = send("Push Hook", push("main", "bbbbbbbbbbbb")).await;
    assert_eq!(repeated["smart_worklogs"], 0, "{repeated}");
    assert_eq!(Issue::find_or_fail(first.id).await?.time_spent_minutes, 60);
    for issue in [&first, &second, &elsewhere] {
        let commits = visible(issue)
            .await
            .iter()
            .filter(|link| link["kind"] == "commit")
            .count();
        assert_eq!(commits, 1, "{} shows the commit", issue.key);
    }

    // Deleting the branch in GitLab is reflected instead of reviving it.
    let mut deleted = push(&branch, "0000000000000000000000000000000000000000");
    deleted["commits"] = json!([]);
    send("Push Hook", deleted).await;
    let links = visible(&first).await;
    let branch_link = links.iter().find(|link| link["kind"] == "branch").unwrap();
    assert_eq!(branch_link["status"], "deleted");

    // A comment links the issue and leaves its status alone.
    let before = Issue::find_or_fail(second.id).await?.status_id;
    send(
        "Note Hook",
        json!({
            "object_kind": "note", "project": repository,
            "object_attributes": {
                "note": format!("see #{}", second.key), "noteable_type": "MergeRequest",
                "url": format!("{gitlab}/acme/web/-/merge_requests/9#note_3"),
            },
            "merge_request": {
                "iid": 9, "title": "Tidy", "state": "opened", "source_branch": "tidy", "target_branch": "main",
            },
        }),
    )
    .await;
    let links = visible(&second).await;
    let request = links.iter().find(|link| link["kind"] == "pull_request").unwrap();
    assert_eq!(request["url"], format!("{gitlab}/acme/web/-/merge_requests/9"));
    assert_eq!(Issue::find_or_fail(second.id).await?.status_id, before);

    // A removed link stays removed when GitLab reports the merge request again.
    app.delete(format!("/issues/{}/dev-links/{}", second.id, request["id"]))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_ok();
    send(
        "Merge Request Hook",
        json!({
            "object_kind": "merge_request", "project": repository,
            "user": { "name": "Owner", "email": owner.email },
            "object_attributes": {
                "iid": 9, "title": format!("{} Tidy", second.key), "state": "merged", "action": "merge",
                "source_branch": "tidy", "target_branch": "main",
                "url": format!("{gitlab}/acme/web/-/merge_requests/9"),
            },
        }),
    )
    .await;
    assert!(visible(&second).await.iter().all(|link| link["kind"] != "pull_request"));
    assert_eq!(Issue::find_or_fail(second.id).await?.status_id, before);

    // Addresses can be pasted, only for repositories that are connected.
    let paste = async |user: &User, url: String| {
        app.post(format!("/issues/{}/dev-links", pasted.id))
            .acting_as(user)
            .header("Accept", "application/json")
            .json(json!({ "url": url }))
            .await
    };
    paste(&owner, format!("{gitlab}/acme/web/-/merge_requests/30"))
        .await
        .assert_status(201);
    paste(&owner, format!("{gitlab}/acme/web/-/tree/patch/one"))
        .await
        .assert_status(201);
    paste(&owner, format!("{gitlab}/acme/web/-/merge_requests/404"))
        .await
        .assert_status(422);
    paste(&owner, format!("{gitlab}/acme/secret/-/merge_requests/30"))
        .await
        .assert_status(422);
    assert_eq!(visible(&pasted).await.len(), 2);
    let outsider = User::factory().create().await?;
    let refused = paste(&outsider, format!("{gitlab}/acme/web/-/merge_requests/30"))
        .await
        .status();
    assert!(matches!(refused.as_u16(), 403 | 404), "{refused}");
    Ok(())
}

#[laravel::test]
async fn project_settings_leave_out_repositories_of_other_projects(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let org = create_organization_with_defaults(&owner, "Scope Org", Some("scope-org")).await?;
    let web = new_project(&app, &owner, org.id, "WEB").await?;
    let api = new_project(&app, &owner, org.id, "API").await?;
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
    let mut mapping_ids = vec![];
    for (project, id, path) in [(&web, "42", "acme/web"), (&api, "43", "acme/api")] {
        let mapping: Value = app
            .post(format!("/projects/{}/gitlab/repo-mappings", project.id))
            .acting_as(&owner)
            .header("Accept", "application/json")
            .json(json!({
                "gitlab_instance_id": instance["id"],
                "gitlab_project_id": id,
                "path_with_namespace": path,
            }))
            .await
            .assert_status(201)
            .json();
        mapping_ids.push(mapping["id"].as_u64().unwrap());
    }
    app.post("/admin/integrations")
        .acting_as(&owner)
        .json(
            json!({ "provider": "github", "name": "Shared", "webhook_secret": "shared-hook", "repo_filter": "acme/*" }),
        )
        .await;
    assert_eq!(DevIntegration::query().count().await?, 3);

    app.get(format!("/projects/{}/settings", web.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("gitlabRepoMappings", 1)
        .has_count("devIntegrations", 1)
        .equals("devIntegrations.0.name", "Shared");

    // A removed mapping leaves its connection behind, and it must not turn into a shared one.
    app.delete(format!("/projects/{}/gitlab/repo-mappings/{}", api.id, mapping_ids[1]))
        .acting_as(&owner)
        .await;
    app.get(format!("/projects/{}/settings", web.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("devIntegrations", 1);
    Ok(())
}

#[laravel::test]
async fn open_merge_requests_are_listed_for_reviewers_and_when_no_issue_is_linked(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let org = create_organization_with_defaults(&owner, "Review Org", Some("review-org")).await?;
    let project = new_project(&app, &owner, org.id, "KAN").await?;
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let issue = new_issue(&owner, &project, task.id, "Planned work").await?;
    let gitlab = spawn_gitlab().await;
    let instance: Value = app
        .post("/admin/gitlab-instances")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "GitLab", "base_url": gitlab, "auth_mode": "pat", "token": "test-token",
            "webhook_secret": "test-hook", "ssrf_allowlist": ["127.0.0.1/32"],
        }))
        .await
        .json();
    let mapping: Value = app
        .post(format!("/projects/{}/gitlab/repo-mappings", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "gitlab_instance_id": instance["id"], "gitlab_project_id": "43", "path_with_namespace": "acme/web",
        }))
        .await
        .assert_status(201)
        .json();
    assert!(mapping.is_object());

    let waiting = async |person: &User| -> Value {
        app.get("/merge-requests/review-requests")
            .acting_as(person)
            .header("Accept", "application/json")
            .await
            .assert_ok()
            .json()
    };
    let iids = |list: &Value| -> Vec<u64> {
        let mut iids: Vec<u64> = list
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|mr| mr["iid"].as_u64())
            .collect();
        iids.sort_unstable();
        iids
    };
    let unlinked = async || -> Vec<u64> {
        let page: Value = app
            .get(format!("/projects/{}/development", project.id))
            .acting_as(&owner)
            .header("Accept", "application/json")
            .await
            .assert_ok()
            .json();
        iids(&page["unlinkedMergeRequests"])
    };

    // Connecting the repository reads commits and public comments, so only the internal note leaves one unlinked.
    assert_eq!(unlinked().await, [52]);
    let unknown = waiting(&owner).await;
    assert_eq!(unknown["account_linked"], false);
    assert_eq!(iids(&unknown["merge_requests"]), [0_u64; 0]);

    app.put(format!("/admin/gitlab-instances/{}/user-links", instance["id"]))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "links": [{ "member_email": owner.email, "gitlab_username": "Dev.GL" }] }))
        .await
        .assert_ok();
    let mine = waiting(&owner).await;
    assert_eq!(
        iids(&mine["merge_requests"]),
        [50],
        "an approved one no longer waits: {mine}"
    );
    assert_eq!(mine["merge_requests"][0]["issue_keys"], json!([issue.key]));

    let outsider = User::factory().create().await?;
    create_organization_with_defaults(&outsider, "Elsewhere", Some("elsewhere")).await?;
    assert_eq!(waiting(&outsider).await["has_repositories"], false);

    let repository = json!({ "id": 43, "path_with_namespace": "acme/web", "web_url": format!("{gitlab}/acme/web") });
    let send = async |event: &str, body: Value| {
        app.post(format!("/webhooks/gitlab/instance/{}", instance["id"]))
            .header("x-gitlab-token", "test-hook")
            .header("x-gitlab-event", event)
            .json(body)
            .await
            .assert_ok();
    };
    let merge_request = |iid: u64, action: &str, state: &str| {
        json!({
            "object_kind": "merge_request", "project": repository,
            "user": { "username": "dev.gl", "name": "Dev" },
            "reviewers": [{ "username": "dev.gl", "email": "[REDACTED]" }],
            "object_attributes": {
                "iid": iid, "title": "Unplanned", "state": state, "action": action,
                "source_branch": format!("patch-{iid}"), "target_branch": "main",
                "url": format!("{gitlab}/acme/web/-/merge_requests/{iid}"),
            },
        })
    };
    for iid in [60, 61] {
        send("Merge Request Hook", merge_request(iid, "open", "opened")).await;
    }
    assert_eq!(unlinked().await, [52, 60, 61]);
    assert_eq!(iids(&waiting(&owner).await["merge_requests"]), [50, 60, 61]);

    // A commit pushed to its branch links one, a comment on it links the other.
    send(
        "Push Hook",
        json!({
            "object_kind": "push", "ref": "refs/heads/patch-60", "after": "d60d60d60d60", "project": repository,
            "commits": [{ "id": "d60d60d60d60", "message": format!("Work on {}", issue.key) }],
        }),
    )
    .await;
    send(
        "Note Hook",
        json!({
            "object_kind": "note", "project": repository, "user": { "username": "dev.gl" },
            "object_attributes": { "note": format!("for #{}", issue.key), "noteable_type": "MergeRequest" },
            "merge_request": {
                "iid": 61, "title": "Unplanned", "state": "opened", "source_branch": "patch-61",
                "target_branch": "main", "url": format!("{gitlab}/acme/web/-/merge_requests/61"),
            },
        }),
    )
    .await;
    assert_eq!(unlinked().await, [52]);

    // An approval answers the request, also when a later event of an older GitLab omits the review state.
    send("Merge Request Hook", merge_request(60, "approved", "opened")).await;
    send("Merge Request Hook", merge_request(60, "update", "opened")).await;
    send("Merge Request Hook", merge_request(61, "merge", "merged")).await;
    assert_eq!(iids(&waiting(&owner).await["merge_requests"]), [50]);

    // The merged one names no issue itself; its link came from a comment and still follows it.
    let links = app
        .get(format!("/browse/{}", issue.key))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .page()
        .props["devLinks"]
        .as_array()
        .unwrap()
        .clone();
    let merged = links
        .iter()
        .find(|link| link["external_id"] == "mr:acme/web!61")
        .expect("the comment linked the merge request");
    assert_eq!(merged["status"], "merged");
    assert_eq!(merged["metadata"]["state"], "merged");
    Ok(())
}
