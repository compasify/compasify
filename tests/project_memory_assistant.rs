use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Issue, IssueKeyRedirect, IssueLink, IssueLinkType, IssueSecurityLevel, IssueSecurityLevelMember,
    IssueSecurityScheme, IssueType, OrgRole, OrganizationMember, PersonalApiToken, Project, ProjectMemory, ProjectRole,
    ProjectRoleAssignment, SecurityMemberType, Sprint, SprintState, Status, StatusCategory, SubjectType, User,
};
use laravel::http::client::{self, Attachment};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

async fn workspace(app: &Application) -> laravel::Result<(User, User, Project)> {
    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Decision workspace", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now()
    })
    .await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"MEM", "name":"Memory", "template":"scrum"}))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("MEM"))
        .await?
        .unwrap();
    let developer =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: developer.id,
        subject_type: SubjectType::User,
        subject_id: member.id
    })
    .await?;
    Ok((owner, member, project))
}

async fn issue(app: &Application, owner: &User, project: &Project, summary: &str) -> laravel::Result<Issue> {
    let task =
        IssueType::first_where(IssueType::organization_id.eq(project.organization_id) & IssueType::slug.eq("task"))
            .await?
            .unwrap();
    let response: Value = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(owner)
        .json(json!({"issue_type_id":task.id,"summary":summary}))
        .await
        .assert_created()
        .json();
    Issue::find_or_fail(response["id"].as_u64().unwrap()).await
}

async fn restrict_to(project: &mut Project, issue: &mut Issue, user: &User) -> laravel::Result<()> {
    let scheme = create!(IssueSecurityScheme {
        organization_id: project.organization_id,
        name: "Restricted source",
        description: None
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Only the owner",
        description: None,
        is_default: false
    })
    .await?;
    create!(IssueSecurityLevelMember {
        issue_security_level_id: level.id,
        member_type: SecurityMemberType::User,
        member_id: Some(user.id)
    })
    .await?;
    update!(project {
        issue_security_scheme_id: Some(scheme.id)
    })
    .await?;
    update!(issue {
        security_level_id: Some(level.id)
    })
    .await?;
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn decision_publication_rechecks_source_visibility(app: Application) -> laravel::Result<()> {
    let (owner, member, mut project) = workspace(&app).await?;
    let mut source = issue(&app, &owner, &project, "Source issue").await?;
    let path = format!("/projects/{}/memory", project.id);
    let content = "Use the reporting snapshot from the source issue";
    let proposal = json!({"content":content,"source_ref":format!("issue:{}",source.key)});
    app.post(&path)
        .acting_as(&member)
        .json(json!({"content":content,"source_ref":"arbitrary note"}))
        .await
        .assert_status(422);
    app.post(&path)
        .acting_as(&member)
        .json(proposal.clone())
        .await
        .assert_redirect();

    let memory = ProjectMemory::first_where(ProjectMemory::project_id.eq(project.id))
        .await?
        .unwrap();
    assert_eq!(memory.source_ref, format!("issue:{}", source.id));
    assert_eq!(memory.category, "decision");
    assert_eq!(memory.state, "pending");
    app.assert_database_has("memory_revisions", json!({"project_memory_id":memory.id,"version":1}))
        .await;
    app.patch(&path)
        .acting_as(&owner)
        .json(json!({"memory_id":memory.id,"expected_version":1,"action":"approve"}))
        .await
        .assert_redirect();
    app.get(&path)
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("total", 1);

    let raw_token = format!("jc_test_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(raw_token.as_bytes()));
    let mut token = create!(PersonalApiToken {
        user_id: member.id,
        name: "Project-only token",
        token_prefix: &raw_token[..12],
        token_hash: &hash,
        scopes: laravel::db::Json(vec!["read:projects".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    let published = format!("/api/v1/projects/{}/memories", project.id);
    let visible: Value = app.get(&published).token(&raw_token).await.assert_ok().json();
    assert_eq!(visible, json!([]));
    update!(token {
        scopes: laravel::db::Json(vec!["read:projects".to_owned(), "read:issues".to_owned()])
    })
    .await?;
    let visible: Value = app.get(&published).token(&raw_token).await.assert_ok().json();
    assert_eq!(visible[0]["id"], memory.id);

    restrict_to(&mut project, &mut source, &owner).await?;
    app.get(format!("{path}?q=reporting"))
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("total", 0)
        .has_count("memories", 0);
    app.get(&path)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("total", 1);
    let denied: Value = app
        .post(&path)
        .acting_as(&member)
        .json(proposal)
        .await
        .assert_status(422)
        .json();
    let unknown: Value = app
        .post(&path)
        .acting_as(&member)
        .json(json!({"content":content,"source_ref":"issue:MEM-999999"}))
        .await
        .assert_status(422)
        .json();
    assert_eq!(denied["errors"], unknown["errors"]);
    let visible: Value = app.get(&published).token(&raw_token).await.assert_ok().json();
    assert_eq!(visible, json!([]));
    app.assert_database_count("project_memories", 1).await;
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn keyed_memory_replays_reject_unparseable_bodies_and_recheck_permissions(
    app: Application,
) -> laravel::Result<()> {
    let (owner, member, mut project) = workspace(&app).await?;
    let mut source = issue(&app, &owner, &project, "Source issue").await?;
    let raw = format!("jc_test_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(raw.as_bytes()));
    create!(PersonalApiToken {
        user_id: member.id,
        name: "Memory writer",
        token_prefix: &raw[..12],
        token_hash: &hash,
        scopes: laravel::db::Json(vec!["read:issues".to_owned(), "write:projects".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    let path = format!("/api/v1/projects/{}/memories", project.id);
    let original_key = source.key.clone();
    let body = json!({"category":"decision","content":"Private decision", "source_ref":format!("issue:{original_key}"),"confidence":100}).to_string();
    let post = || {
        app.post(&path)
            .token(&raw)
            .header("idempotency-key", "decision")
            .header("accept", "application/json")
    };
    post()
        .header("content-type", "application/json")
        .body(body.clone())
        .await
        .assert_created();
    post()
        .header("content-type", "application/json")
        .body(body.clone())
        .await
        .assert_created()
        .assert_header("idempotency-replayed", "true");
    post()
        .header("content-type", "text/plain")
        .body(body.clone())
        .await
        .assert_status(422)
        .assert_header_missing("idempotency-replayed");
    post()
        .attach("file", Attachment::from_data(b"input".as_slice(), "input.txt"))
        .await
        .assert_status(415)
        .assert_header_missing("idempotency-replayed");
    restrict_to(&mut project, &mut source, &owner).await?;
    post()
        .header("content-type", "application/json")
        .body(body.clone())
        .await
        .assert_status(422)
        .assert_header_missing("idempotency-replayed");
    let mut replacement = issue(&app, &owner, &project, "Visible issue with a reused key").await?;
    update!(source { key: "MEM-999" }).await?;
    update!(replacement { key: original_key }).await?;
    post()
        .header("content-type", "application/json")
        .body(body)
        .await
        .assert_status(422)
        .assert_header_missing("idempotency-replayed");
    app.assert_database_count("project_memories", 1).await;
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn legacy_issue_keys_are_hidden_even_after_reuse_and_redirect(app: Application) -> laravel::Result<()> {
    let (owner, mut member, mut project) = workspace(&app).await?;
    let mut original = issue(&app, &owner, &project, "Old issue key").await?;
    let old_key = original.key.clone();
    let source_ref = format!("issue:{old_key}");
    let legacy = create!(ProjectMemory {
        project_id: project.id,
        author_id: Some(owner.id),
        category: "architecture",
        content: "Legacy source note",
        source_ref: &source_ref,
        confidence: 95,
        version: 1,
        state: "approved",
        pinned: true,
    })
    .await?;
    let stable = format!("issue:{}", original.id);
    let verified = create!(ProjectMemory {
        project_id: project.id,
        author_id: Some(owner.id),
        category: "architecture",
        content: "Verified source note",
        source_ref: &stable,
        confidence: 95,
        version: 1,
        state: "approved",
        pinned: true,
    })
    .await?;
    let pid = project.id as i64;
    laravel::db::query!(
        "INSERT INTO project_memories
            (project_id, category, content, source_ref, confidence, version, state, pinned, created_at, updated_at)
         SELECT {pid}, 'architecture', 'Unavailable source', 'issue:0invalid-' || number,
            50, 1, 'approved', FALSE, NOW(), NOW()
         FROM generate_series(1, 260) AS refs(number)"
    )
    .insert()
    .await?;
    let path = format!("/projects/{}/memory", project.id);
    app.get(&path)
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("total", 1);
    update!(original { key: "MEM-999" }).await?;
    let mut replacement = issue(&app, &owner, &project, "Reused key").await?;
    update!(replacement { key: &old_key }).await?;
    app.get(&path)
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("total", 1)
        .equals("memories.0.source_ref", &stable);
    app.get(format!("{path}?q=Legacy+source+note"))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("total", 0);
    let raw_token = format!("jc_test_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(raw_token.as_bytes()));
    create!(PersonalApiToken {
        user_id: member.id,
        name: "Memory reader",
        token_prefix: &raw_token[..12],
        token_hash: &hash,
        scopes: laravel::db::Json(vec!["read:projects".to_owned(), "read:issues".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    let api = format!("/api/v1/projects/{}", project.id);
    let published: Value = app
        .get(format!("{api}/memories"))
        .token(&raw_token)
        .await
        .assert_ok()
        .json();
    let published = published.as_array().expect("published memories must be a JSON array");
    assert_eq!(published.len(), 1);
    assert_eq!(published[0]["id"], verified.id);
    let context: Value = app
        .get(format!("{api}/context"))
        .token(&raw_token)
        .await
        .assert_ok()
        .json();
    assert_eq!(context["memories_total"], 1);
    assert_eq!(context["memories"][0]["id"], verified.id);
    create!(IssueKeyRedirect {
        organization_id: project.organization_id,
        old_key: &old_key,
        issue_id: original.id
    })
    .await?;
    let source_url = format!("{path}/issues/{}", original.id);
    app.get(&path)
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("total", 1)
        .equals(&format!("sourceLinks.{stable}"), &source_url);
    let other_org = create_organization_with_defaults(&member, "Other workspace", None).await?;
    update!(member {
        active_organization_id: Some(other_org.id)
    })
    .await?;
    app.post("/projects")
        .acting_as(&member)
        .json(json!({"key":"MEM","name":"Other Memory","template":"scrum"}))
        .await
        .assert_redirect();
    let other = Project::first_where(Project::organization_id.eq(other_org.id) & Project::key.eq("MEM"))
        .await?
        .unwrap();
    let mut same_key = issue(&app, &member, &other, "Same key in the active workspace").await?;
    update!(same_key { key: &original.key }).await?;
    app.get(&source_url)
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("issue.id", original.id);
    app.get(format!("/projects/{}/memory/issues/{}", other.id, original.id))
        .acting_as(&member)
        .await
        .assert_not_found();
    app.patch(&path)
        .acting_as(&owner)
        .json(json!({"memory_id":legacy.id,"expected_version":1,"action":"pin"}))
        .await
        .assert_not_found();
    restrict_to(&mut project, &mut original, &owner).await?;
    app.get(&source_url).acting_as(&member).await.assert_not_found();
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn archived_project_memory_is_read_only(app: Application) -> laravel::Result<()> {
    let (owner, member, mut project) = workspace(&app).await?;
    let source = issue(&app, &owner, &project, "Source").await?;
    let path = format!("/projects/{}/memory", project.id);
    let proposal = json!({"content":"Keep this decision","source_ref":format!("issue:{}", source.id)});
    app.post(&path)
        .acting_as(&member)
        .json(proposal.clone())
        .await
        .assert_redirect();
    let memory = ProjectMemory::first_where(ProjectMemory::project_id.eq(project.id))
        .await?
        .unwrap();
    let developers = ProjectRole::first_where(
        ProjectRole::organization_id.eq(project.organization_id) & ProjectRole::name.eq("Developers"),
    )
    .await?
    .unwrap();
    let docs_path = format!("/projects/{}/docs", project.id);
    let mut doc_ids = Vec::new();
    for title in ["Role-shared decision source", "Unshared decision source"] {
        let page: Value = app
            .post(&docs_path)
            .acting_as(&owner)
            .json(json!({"title":title,"access":"private"}))
            .await
            .assert_created()
            .json();
        let page_id = page["id"].as_u64().unwrap();
        doc_ids.push(page_id);
        create!(ProjectMemory {
            project_id: project.id,
            author_id: Some(owner.id),
            category: "decision",
            content: title,
            source_ref: format!("doc:{page_id}"),
            confidence: 100,
            state: "approved",
            version: 1,
            pinned: true,
        })
        .await?;
    }
    let shared_page = doc_ids[0];
    app.post(format!("/docs/{shared_page}/shares"))
        .acting_as(&owner)
        .json(json!({"subject_type":"project_role","subject_id":developers.id,"role":"viewer"}))
        .await
        .assert_ok();

    update!(project {
        archived_at: Some(laravel::now())
    })
    .await?;
    app.get(&path)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("canReview", false)
        .equals("canPropose", false)
        .equals("canCreate", false)
        .equals("total", 3);
    let shared_source = format!("doc:{shared_page}");
    let shared_url = format!("{docs_path}/{shared_page}");
    app.get(&path)
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("total", 2)
        .equals(&format!("sourceLinks.{shared_source}"), &shared_url);
    app.get(&shared_url)
        .acting_as(&member)
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.get(format!("{docs_path}/{}", doc_ids[1]))
        .acting_as(&member)
        .await
        .assert_not_found();

    let raw_token = format!("jc_test_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(raw_token.as_bytes()));
    create!(PersonalApiToken {
        user_id: member.id,
        name: "Archived project reader",
        token_prefix: &raw_token[..12],
        token_hash: &hash,
        scopes: laravel::db::Json(vec!["read:projects".to_owned(), "read:docs".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    let api = format!("/api/v1/projects/{}", project.id);
    let published: Value = app
        .get(format!("{api}/memories"))
        .token(&raw_token)
        .await
        .assert_ok()
        .json();
    let published = published.as_array().expect("published memories must be a JSON array");
    assert_eq!(published.len(), 1);
    assert_eq!(published[0]["source_ref"], shared_source);
    let context: Value = app
        .get(format!("{api}/context"))
        .token(&raw_token)
        .await
        .assert_ok()
        .json();
    let pages = context["pages"].as_array().unwrap();
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0]["id"], shared_page);
    assert_eq!(pages[0]["url"], shared_url);
    assert_eq!(context["memories_total"], 1);
    assert_eq!(context["memories"][0]["source_ref"], shared_source);

    app.patch(&path)
        .acting_as(&owner)
        .json(json!({"memory_id":memory.id,"expected_version":1,"action":"approve"}))
        .await
        .assert_status(422);
    app.post(&path)
        .acting_as(&member)
        .json(proposal)
        .await
        .assert_status(422);
    app.post(format!("{path}/issue-draft"))
        .acting_as(&member)
        .json(json!({"description":"Draft"}))
        .await
        .assert_status(422);
    app.assert_database_has(
        "project_memories",
        json!({"id":memory.id,"state":"pending","version":1}),
    )
    .await;
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn private_document_decisions_cannot_be_reviewed_by_an_admin_without_source_access(
    app: Application,
) -> laravel::Result<()> {
    let (owner, member, project) = workspace(&app).await?;
    let page: Value = app
        .post(format!("/projects/{}/docs", project.id))
        .acting_as(&member)
        .json(json!({"title":"Private decision notes","access":"private"}))
        .await
        .assert_created()
        .json();
    let page_id = page["id"].as_u64().unwrap();
    let path = format!("/projects/{}/memory", project.id);
    app.post(&path)
        .acting_as(&member)
        .json(json!({"content":"Decision based on private notes","source_ref":format!("doc:{page_id}")}))
        .await
        .assert_redirect();
    let memory = ProjectMemory::first_where(ProjectMemory::project_id.eq(project.id))
        .await?
        .unwrap();
    let review = json!({"memory_id":memory.id,"expected_version":1,"action":"approve"});
    app.get(&path)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("total", 0);
    app.patch(&path)
        .acting_as(&owner)
        .json(review.clone())
        .await
        .assert_not_found();

    app.post(format!("/docs/{page_id}/shares"))
        .acting_as(&member)
        .json(json!({"subject_type":"user","subject_id":owner.id,"role":"viewer"}))
        .await
        .assert_ok();
    app.patch(&path).acting_as(&owner).json(review).await.assert_redirect();
    app.get(&path)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("total", 1);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn sprint_summary_counts_only_visible_work_and_visible_blockers(app: Application) -> laravel::Result<()> {
    let (owner, member, mut project) = workspace(&app).await?;
    let sprint = create!(Sprint {
        project_id: project.id,
        name: "Sprint 1",
        state: SprintState::Active
    })
    .await?;
    let mut blocker = issue(&app, &owner, &project, "Restricted blocker").await?;
    let mut target = issue(&app, &owner, &project, "Flagged work").await?;
    let mut done = issue(&app, &owner, &project, "Completed work").await?;
    let completed = Status::first_where(
        Status::organization_id.eq(project.organization_id) & Status::category.eq(StatusCategory::Done),
    )
    .await?
    .unwrap();
    update!(blocker {
        sprint_id: Some(sprint.id)
    })
    .await?;
    update!(target {
        sprint_id: Some(sprint.id),
        is_flagged: true,
        assignee_id: Some(member.id)
    })
    .await?;
    update!(done {
        sprint_id: Some(sprint.id),
        status_id: completed.id
    })
    .await?;
    create!(IssueLink {
        source_issue_id: blocker.id,
        target_issue_id: target.id,
        link_type: IssueLinkType::Blocks,
        created_by: owner.id
    })
    .await?;
    restrict_to(&mut project, &mut blocker, &owner).await?;

    let path = format!("/projects/{}/memory/sprints/{}", project.id, sprint.id);
    app.get(&path).await.assert_redirect();
    let outsider = User::factory().create().await?;
    app.get(&path).acting_as(&outsider).await.assert_not_found();
    let unrelated = Sprint::factory().create().await?;
    app.get(format!("/projects/{}/memory/sprints/{}", project.id, unrelated.id))
        .acting_as(&member)
        .await
        .assert_not_found();
    let viewer: Value = app
        .get(&path)
        .acting_as(&member)
        .await
        .assert_ok()
        .assert_header("cache-control", "private, no-store")
        .json();
    assert_eq!(viewer["total"], 2);
    assert_eq!(viewer["done"], 1);
    assert_eq!(viewer["remaining"], 1);
    assert_eq!(viewer["risks"][0]["key"], target.key);
    assert_eq!(viewer["risks"][0]["reasons"], json!(["flagged"]));
    assert_eq!(viewer["risks"][0]["blockers"], json!([]));
    let owner_view: Value = app.get(&path).acting_as(&owner).await.assert_ok().json();
    assert_eq!(owner_view["total"], 3);
    let blocked = owner_view["risks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|risk| risk["key"] == target.key)
        .unwrap();
    assert_eq!(blocked["blockers"], json!([[blocker.id, blocker.key]]));
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn draft_is_a_preview_and_the_normal_issue_form_commits_it(app: Application) -> laravel::Result<()> {
    let (owner, _member, project) = workspace(&app).await?;
    let path = format!("/projects/{}/memory/issue-draft", project.id);
    let description = "Update the runbook\nInclude a rollback procedure.";
    let body = json!({"description":description});
    let outsider = User::factory().create().await?;
    app.post(&path)
        .acting_as(&outsider)
        .json(body.clone())
        .await
        .assert_not_found();
    app.post(&path)
        .acting_as(&owner)
        .json(json!({"description":" "}))
        .await
        .assert_status(422);
    let draft: Value = app.post(&path).acting_as(&owner).json(body).await.assert_ok().json();
    assert_eq!(draft["summary"], "Update the runbook");
    assert_eq!(draft["description"], description);
    assert_eq!(draft["generated_by_ai"], false);
    app.assert_database_count("issues", 0).await;

    let task =
        IssueType::first_where(IssueType::organization_id.eq(project.organization_id) & IssueType::slug.eq("task"))
            .await?
            .unwrap();
    let doc =
        json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":draft["description"]}]}]});
    app.post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .json(json!({"issue_type_id":task.id,"summary":draft["summary"],"description_json":doc}))
        .await
        .assert_created();
    app.assert_database_has(
        "issues",
        json!({"project_id":project.id,"summary":"Update the runbook"}),
    )
    .await;
    Ok(())
}

fn configured_assistant() -> Application {
    app::testing::configure()
        .with_env("COMPASIFY_OLLAMA_MODEL", "local-test-model")
        .create()
}

#[cfg(feature = "agent-runtime")]
#[laravel::test(app = configured_assistant)]
async fn assistant_only_sends_the_description_on_explicit_ai_request(app: Application) -> laravel::Result<()> {
    let (owner, member, project) = workspace(&app).await?;
    issue(&app, &owner, &project, "Unrelated issue content").await?;
    let http = client::fake().with(
        "http://127.0.0.1:11434/api/generate",
        client::sequence()
            .push(json!({"done":true,"response":json!({"summary":"Confirm rollout","description":"Check the rollout results."}).to_string()}))
            .push(json!({"done":true,"response":"not JSON"})),
    );
    let path = format!("/projects/{}/memory/issue-draft", project.id);
    app.post(&path)
        .acting_as(&member)
        .json(json!({"description":"Check the rollout"}))
        .await
        .assert_ok();
    http.assert_nothing_sent();

    let input = json!({"description":"Check the rollout","use_ai":true});
    let draft: Value = app
        .post(&path)
        .acting_as(&member)
        .json(input.clone())
        .await
        .assert_ok()
        .json();
    assert_eq!(draft["summary"], "Confirm rollout");
    assert_eq!(draft["generated_by_ai"], true);
    http.assert_sent(|request| {
        request.url() == "http://127.0.0.1:11434/api/generate"
            && request.data()["model"] == "local-test-model"
            && request.data()["prompt"] == "Check the rollout"
            && !request.data().to_string().contains("Unrelated issue content")
    });
    app.post(&path).acting_as(&member).json(input).await.assert_status(503);
    app.assert_database_count("issues", 1).await;
    Ok(())
}

#[laravel::test(app = configured_assistant)]
async fn ai_drafting_requires_runtime_and_both_preferences_while_manual_drafts_stay_open(
    app: Application,
) -> laravel::Result<()> {
    let (owner, member, project) = workspace(&app).await?;
    let http = client::fake();
    let memory = format!("/projects/{}/memory", project.id);
    let draft = format!("{memory}/issue-draft");
    let input = json!({"description":"Manual work","use_ai":true});
    let manual = json!({"description":"Manual work","use_ai":false});
    #[cfg(feature = "agent-runtime")]
    {
        app.get(&memory)
            .acting_as(&member)
            .await
            .assert_inertia()
            .equals("aiEnabled", true);
        let settings = format!("/projects/{}/settings/agent-runtime", project.id);
        app.patch(&settings)
            .acting_as(&owner)
            .json(json!({"enabled":false}))
            .await
            .assert_redirect();
        app.get(&memory)
            .acting_as(&member)
            .await
            .assert_inertia()
            .equals("aiEnabled", false);
        app.post(&draft)
            .acting_as(&member)
            .json(input.clone())
            .await
            .assert_status(403);
        app.post(&draft)
            .acting_as(&member)
            .json(manual.clone())
            .await
            .assert_ok();
        app.patch(&settings)
            .acting_as(&owner)
            .json(json!({"enabled":true}))
            .await
            .assert_redirect();
        app.patch("/profile/agent-runtime")
            .acting_as(&member)
            .json(json!({"enabled":false}))
            .await
            .assert_redirect();
        app.get(&memory)
            .acting_as(&owner)
            .await
            .assert_inertia()
            .equals("aiEnabled", true);
    }
    #[cfg(not(feature = "agent-runtime"))]
    let _ = owner;
    app.get(&memory)
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("aiEnabled", false);
    app.post(&draft).acting_as(&member).json(input).await.assert_status(403);
    let preview: Value = app
        .post(&draft)
        .acting_as(&member)
        .json(manual)
        .await
        .assert_ok()
        .json();
    assert_eq!(preview["summary"], "Manual work");
    assert_eq!(preview["generated_by_ai"], false);
    http.assert_nothing_sent();
    app.assert_database_count("issues", 0).await;
    Ok(())
}
