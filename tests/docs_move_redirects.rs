#![recursion_limit = "256"]

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    OrgRole, Organization, OrganizationMember, Page, PageLog, PageLogEntityType, Project, ProjectRole,
    ProjectRoleAssignment, SubjectType, User,
};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

struct Fixture {
    owner: User,
    dev: User,
    viewer: User,
    outsider: User,
    alpha: Project,
    beta: Project,
    gamma: Project,
}

async fn add_member(org: &Organization, user: &User) -> laravel::Result<()> {
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: user.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    Ok(())
}

async fn assign_role(org: &Organization, project: &Project, user: &User, role_name: &str) -> laravel::Result<()> {
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq(role_name))
        .await?
        .expect("role exists");
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: role.id,
        subject_type: SubjectType::User,
        subject_id: user.id,
    })
    .await?;
    Ok(())
}

async fn create_project(app: &Application, owner: &User, org: &Organization, key: &str) -> laravel::Result<Project> {
    app.post("/projects")
        .acting_as(owner)
        .json(json!({ "key": key, "name": format!("{key} Project"), "template": "scrum" }))
        .await
        .assert_redirect();
    Ok(
        Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq(key))
            .await?
            .expect("project created"),
    )
}

async fn fixture(app: &Application) -> laravel::Result<Fixture> {
    let owner = User::factory().super_admin().create().await?;
    let dev = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let outsider = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Redirects Org", Some("redirects-org")).await?;
    for user in [&dev, &viewer, &outsider] {
        add_member(&org, user).await?;
    }

    let alpha = create_project(app, &owner, &org, "ALPHA").await?;
    let beta = create_project(app, &owner, &org, "BETA").await?;
    let gamma = create_project(app, &owner, &org, "GAMMA").await?;

    // dev & viewer only have access to ALPHA (not BETA or GAMMA)
    assign_role(&org, &alpha, &dev, "Developers").await?;
    assign_role(&org, &alpha, &viewer, "Viewers").await?;

    Ok(Fixture {
        owner,
        dev,
        viewer,
        outsider,
        alpha,
        beta,
        gamma,
    })
}

async fn create_page(app: &Application, user: &User, url: &str, body: Value) -> u64 {
    app.post(url)
        .acting_as(user)
        .header("accept", "application/json")
        .json(body)
        .await
        .assert_status(201)
        .json()["id"]
        .as_u64()
        .unwrap()
}

#[laravel::test]
async fn page_search_excludes_redirects_and_backlinks_sync_on_save(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    let target_id = create_page(
        &app,
        &f.owner,
        "/docs",
        json!({ "title": "Gateway Architecture Guide" }),
    )
    .await;
    let stub_id = create_page(&app, &f.owner, "/docs", json!({ "title": "Legacy Gateway Stub" })).await;
    let secret_id = create_page(
        &app,
        &f.owner,
        "/docs",
        json!({ "title": "Private Gateway Key", "access": "private" }),
    )
    .await;

    // Redirect stub -> target
    app.post(format!("/docs/{stub_id}/redirect"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "target_page_id": target_id }))
        .await
        .assert_ok()
        .assert_json_path("moved_to_page_id", target_id);

    // GET /docs/page-search?q=Gateway resolves visible target, excludes redirect stub & private page for dev
    let search: Value = app
        .get("/docs/page-search?q=Gateway")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let hit_ids: Vec<u64> = search["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_u64().unwrap())
        .collect();
    assert!(hit_ids.contains(&target_id));
    assert!(
        !hit_ids.contains(&stub_id),
        "redirect stub must be excluded from /docs/page-search"
    );
    assert!(
        !hit_ids.contains(&secret_id),
        "private page must not appear in another user's /docs/page-search"
    );

    // Workspace tree also excludes redirect stub
    let tree: Value = app
        .get("/docs")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let tree_ids: Vec<u64> = tree["tree"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_u64().unwrap())
        .collect();
    assert!(!tree_ids.contains(&stub_id));

    // Saving a page with pageEmbed and [[page:...]] updates PageLog backlinks
    let source_id = create_page(&app, &f.dev, "/docs", json!({ "title": "Caller Page" })).await;
    app.patch(format!("/docs/{source_id}/content"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "content_json": {
                "type": "doc",
                "content": [
                    { "type": "paragraph", "content": [{ "type": "pageEmbed", "attrs": { "page_id": target_id, "title": "Gateway Architecture Guide" } }] }
                ]
            },
            "expected_version": 1
        }))
        .await
        .assert_ok();

    assert!(
        PageLog::query()
            .filter(
                PageLog::page_id.eq(source_id)
                    & PageLog::entity_type.eq(PageLogEntityType::Page)
                    & PageLog::target_page_id.eq(target_id)
            )
            .exists()
            .await?
    );

    let wiki_syntax_id = create_page(
        &app,
        &f.dev,
        "/docs",
        json!({
            "title": "Markdown Wiki Embed",
            "content_markdown": format!("See [[page:{target_id}|Gateway Architecture Guide]]")
        }),
    )
    .await;
    assert!(
        PageLog::query()
            .filter(
                PageLog::page_id.eq(wiki_syntax_id)
                    & PageLog::entity_type.eq(PageLogEntityType::Page)
                    & PageLog::target_page_id.eq(target_id)
            )
            .exists()
            .await?
    );

    let target_shown: Value = app
        .get(format!("/docs/{target_id}"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let backlink_ids: Vec<u64> = target_shown["links"]["backlinks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["id"].as_u64().unwrap())
        .collect();
    assert!(backlink_ids.contains(&source_id));
    assert!(backlink_ids.contains(&wiki_syntax_id));

    Ok(())
}

#[laravel::test]
async fn multi_hop_redirects_same_space_and_cross_project_enforce_auth_and_cycles(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    // 1. Same-space multi-hop redirect chain: A -> B -> C
    let page_a = create_page(&app, &f.owner, "/docs", json!({ "title": "Hop A" })).await;
    let page_b = create_page(&app, &f.owner, "/docs", json!({ "title": "Hop B" })).await;
    let page_c = create_page(
        &app,
        &f.owner,
        "/docs",
        json!({ "title": "Final Secret Destination C" }),
    )
    .await;

    app.post(format!("/docs/{page_a}/redirect"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "target_page_id": page_b }))
        .await
        .assert_ok();
    app.post(format!("/docs/{page_b}/redirect"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "target_page_id": page_c }))
        .await
        .assert_ok();

    // Cycle protection: C -> A must fail with 422, and C -> C must fail with 422
    app.post(format!("/docs/{page_c}/redirect"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "target_page_id": page_a }))
        .await
        .assert_status(422);
    app.post(format!("/docs/{page_c}/redirect"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "target_page_id": page_c }))
        .await
        .assert_status(422);

    // Authorized viewer accessing A redirects directly to C
    app.get(format!("/docs/{page_a}"))
        .acting_as(&f.viewer)
        .await
        .assert_redirect_to(format!("/docs/{page_c}"));

    // Even if intermediate hop B is soft-deleted, A still traverses B -> C
    app.delete(format!("/docs/{page_b}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.get(format!("/docs/{page_a}"))
        .acting_as(&f.viewer)
        .await
        .assert_redirect_to(format!("/docs/{page_c}"));

    // 2. Unauthorized user when C is Private: returns 404 without leaking C's existence, title, or URL
    app.patch(format!("/docs/{page_c}/access"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "access": "private" }))
        .await
        .assert_ok();

    app.get(format!("/docs/{page_a}"))
        .acting_as(&f.owner)
        .await
        .assert_redirect_to(format!("/docs/{page_c}"));

    let denied_html = app.get(format!("/docs/{page_a}")).acting_as(&f.dev).await;
    denied_html.assert_status(404);
    assert!(denied_html.header("location").is_none());
    assert!(!denied_html.text().contains("Final Secret Destination C"));
    assert!(!denied_html.text().contains(&format!("/docs/{page_c}")));

    let denied_json = app
        .get(format!("/docs/{page_a}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await;
    denied_json.assert_status(404);
    assert!(denied_json.header("location").is_none());
    assert!(!denied_json.text().contains("Final Secret Destination C"));

    // 3. Cross-project multi-hop move & replace chain:
    //    Project ALPHA -> BETA -> GAMMA, plus OldAlphaDoc -> MovedPage
    let alpha_url = format!("/projects/{}/docs", f.alpha.id);
    let moved_page = create_page(&app, &f.owner, &alpha_url, json!({ "title": "Cross Project Page" })).await;
    let old_alpha_stub = create_page(&app, &f.owner, &alpha_url, json!({ "title": "Old Alpha Page" })).await;

    app.post(format!("/docs/{old_alpha_stub}/redirect"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "target_page_id": moved_page }))
        .await
        .assert_ok();

    app.patch(format!("/docs/{moved_page}/move"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "project_id": f.beta.id }))
        .await
        .assert_ok()
        .assert_json_path("project_id", f.beta.id);

    app.patch(format!("/docs/{moved_page}/move"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "project_id": f.gamma.id }))
        .await
        .assert_ok()
        .assert_json_path("project_id", f.gamma.id);

    let expected_gamma_url = format!("/projects/{}/docs/{moved_page}", f.gamma.id);

    // Authorized owner follows both ALPHA -> GAMMA and BETA -> GAMMA and OldAlphaStub -> GAMMA
    app.get(format!("/projects/{}/docs/{moved_page}", f.alpha.id))
        .acting_as(&f.owner)
        .await
        .assert_redirect_to(&expected_gamma_url);
    app.get(format!("/projects/{}/docs/{moved_page}", f.beta.id))
        .acting_as(&f.owner)
        .await
        .assert_redirect_to(&expected_gamma_url);
    app.get(format!("/projects/{}/docs/{old_alpha_stub}", f.alpha.id))
        .acting_as(&f.owner)
        .await
        .assert_redirect_to(&expected_gamma_url);
    app.get(format!("/docs/{old_alpha_stub}"))
        .acting_as(&f.owner)
        .await
        .assert_redirect_to(&expected_gamma_url);

    // Unauthorized viewer (has ALPHA access, NO BETA/GAMMA access) gets 404 without leaking GAMMA URL
    for hidden_url in [
        format!("/projects/{}/docs/{moved_page}", f.alpha.id),
        format!("/projects/{}/docs/{old_alpha_stub}", f.alpha.id),
        format!("/docs/{old_alpha_stub}"),
    ] {
        let resp = app.get(&hidden_url).acting_as(&f.viewer).await;
        resp.assert_status(404);
        assert!(resp.header("location").is_none());
        assert!(!resp.text().contains(&expected_gamma_url));
        assert!(!resp.text().contains("Cross Project Page"));
    }

    // Outsider gets 404 everywhere
    app.get(format!("/docs/{old_alpha_stub}"))
        .acting_as(&f.outsider)
        .await
        .assert_status(404);

    // 4. Docs/Show.tsx Accept: application/json fetch to /docs/{id} for a non-redirected project page returns 200 JSON
    let normal_proj_page = create_page(&app, &f.dev, &alpha_url, json!({ "title": "Normal Alpha Doc" })).await;
    app.get(format!("/docs/{normal_proj_page}"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("id", normal_proj_page)
        .assert_json_path("title", "Normal Alpha Doc");

    // Without Accept: application/json, /docs/{id} redirects to /projects/{alpha}/docs/{id}
    app.get(format!("/docs/{normal_proj_page}"))
        .acting_as(&f.viewer)
        .await
        .assert_redirect_to(format!("/projects/{}/docs/{normal_proj_page}", f.alpha.id));

    // Also verify a moved-but-not-replaced project page still returns 200 JSON on GET /docs/{moved_page} for authorized owner
    app.get(format!("/docs/{moved_page}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("id", moved_page)
        .assert_json_path("project_id", f.gamma.id);

    // Sanity check Page rows are intact
    let final_c = Page::find_or_fail(page_c).await?;
    assert!(final_c.moved_to_page_id.is_none());

    Ok(())
}
