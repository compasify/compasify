use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::projects::create::{CreateProjectParams, create_project};
use app::models::{
    Comment, DefaultAssignee, IssueType, OrgRole, Organization, OrganizationMember, ProjectTemplate, Status, User,
};
use compasify_docs::models::{Page, PageAccess, PagePublicLink, PageScope};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test(app = app::testing::create)]
async fn itsm_portal_kb_deflection_calendar_sla_pause_cmdb_and_guest_isolation_work(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().create().await?;
    let guest = User::factory().create().await?;
    let org = create_organization_with_defaults(&admin, "ITSM Enterprise Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: guest.id,
        role: OrgRole::Guest,
        joined_at: laravel::now(),
    })
    .await?;

    let org_loaded = Organization::find_or_fail(org.id).await?;
    let project = create_project(CreateProjectParams {
        organization: &org_loaded,
        creator: &admin,
        key: "SUP",
        name: "IT Support Desk",
        description: None,
        template: ProjectTemplate::Kanban,
        lead_id: Some(admin.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
    })
    .await?;

    // 1. Seed an explicitly published KB article (with PagePublicLink) + an internal-only PageAccess::Public doc (NO PagePublicLink)
    let kb_page = create!(Page {
        organization_id: org.id,
        owned_by_id: admin.id,
        created_by_id: admin.id,
        title: "How to reset VPN MFA token",
        slug: "reset-vpn-mfa",
        access: PageAccess::Public,
        scope: PageScope::Workspace,
        content_stripped: Some("Follow these steps to reset your corporate VPN MFA token safely."),
    })
    .await?;
    create!(PagePublicLink {
        organization_id: org.id,
        page_id: kb_page.id,
        token: "kb_pub_vpn_mfa_01",
        created_by_id: admin.id,
    })
    .await?;
    create!(Page {
        organization_id: org.id,
        owned_by_id: admin.id,
        created_by_id: admin.id,
        title: "Internal VPN MFA architecture secrets",
        slug: "internal-vpn-mfa-secrets",
        access: PageAccess::Public,
        scope: PageScope::Workspace,
        content_stripped: Some("CONFIDENTIAL internal VPN MFA reset procedures for SRE only."),
    })
    .await?;

    app.post("/customer-accounts")
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "name": "Acme B2B", "domain": "acme.com", "tier": "enterprise", "arr_cents": 500000 }))
        .await
        .assert_status(201);

    let portal_res = app
        .post(format!("/projects/{}/service-portals", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "slug": "acme-helpdesk", "name": "Acme Help Center" }))
        .await;
    portal_res.assert_status(201);
    let portal_id = portal_res.json()["portal"]["id"].as_u64().unwrap();

    let issue_type = IssueType::query()
        .filter(IssueType::organization_id.eq(org.id) & IssueType::is_subtask.eq(false))
        .first()
        .await?
        .expect("issue type");

    let rt_res = app
        .post(format!(
            "/projects/{}/service-portals/{portal_id}/request-types",
            project.id
        ))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Report Outage",
            "issue_type_id": issue_type.id,
            "itsm_kind": "incident"
        }))
        .await;
    rt_res.assert_status(201);
    let rt_id = rt_res.json()["request_type"]["id"].as_u64().unwrap();

    let statuses = Status::query()
        .filter(Status::organization_id.eq(org.id))
        .order_by(Status::id.asc())
        .get()
        .await?;
    let pause_status_id = statuses.last().unwrap().id;

    app.post(format!("/projects/{}/sla-policies", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "name": "First Response 60m Business Hours",
            "metric_kind": "first_response",
            "target_minutes": 60,
            "business_hours_only": true,
            "work_start_hour": 9,
            "work_end_hour": 17,
            "working_days": [1, 2, 3, 4, 5],
            "pause_status_ids": [pause_status_id]
        }))
        .await
        .assert_status(201);

    // 2. Public KB Deflection returns ONLY the explicitly published KB article (never leaks internal docs)!
    let defl = app
        .post("/portal/acme-helpdesk/deflect")
        .header("Accept", "application/json")
        .json(json!({ "query": "reset VPN MFA token" }))
        .await;
    defl.assert_status(200);
    let articles = defl.json()["articles"].as_array().unwrap().clone();
    assert_eq!(articles.len(), 1);
    assert_eq!(articles[0]["title"], "How to reset VPN MFA token");

    // 3. Unauthenticated Requester submits ticket -> auto B2B account match (boolean, no account name leak) + auto SLA timer started!
    let tick = app
        .post("/portal/acme-helpdesk/tickets")
        .header("Accept", "application/json")
        .json(json!({
            "request_type_id": rt_id,
            "summary": "VPN gateway unreachable",
            "requester_email": "alice@acme.com"
        }))
        .await;
    tick.assert_status(201);
    let ticket_id = tick.json()["ticket"]["id"].as_u64().unwrap();
    assert_eq!(tick.json()["ticket"]["itsm_kind"], "incident");
    assert_eq!(tick.json()["customer_group_matched"], true);
    assert!(tick.json().get("customer_account").is_none());
    assert_eq!(tick.json()["sla_timers"].as_array().unwrap().len(), 1);

    // Move ticket to pause_status -> SLA clock transitions to "paused" and does NOT accumulate time while paused!
    let mut ticket_issue = app::models::Issue::find_or_fail(ticket_id).await?;
    update!(ticket_issue {
        status_id: pause_status_id,
    })
    .await?;
    let t_pause = laravel::now().timestamp().as_second() + 60;
    let eval_res = app
        .post(format!("/issues/{ticket_id}/sla/evaluate"))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "as_of_epoch_secs": t_pause }))
        .await;
    eval_res.assert_status(200);
    assert_eq!(eval_res.json()["sla_timers"][0]["state"], "paused");
    let elapsed_at_pause = eval_res.json()["sla_timers"][0]["elapsed_business_minutes"]
        .as_i64()
        .unwrap();

    // Evaluate 4 hours later while still paused -> elapsed minutes MUST stay identical!
    let eval_later = app
        .post(format!("/issues/{ticket_id}/sla/evaluate"))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "as_of_epoch_secs": t_pause + 14_400 }))
        .await;
    eval_later.assert_status(200);
    assert_eq!(eval_later.json()["sla_timers"][0]["state"], "paused");
    assert_eq!(
        eval_later.json()["sla_timers"][0]["elapsed_business_minutes"]
            .as_i64()
            .unwrap(),
        elapsed_at_pause
    );

    // 4. CMDB Asset creation & linking
    let asset_res = app
        .post("/cmdb/assets")
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "asset_type": "server", "name": "prod-vpn-gw-01", "identifier": "CI-1001" }))
        .await;
    asset_res.assert_status(201);
    let asset_id = asset_res.json()["asset"]["id"].as_u64().unwrap();

    app.post(format!("/issues/{ticket_id}/cmdb-assets"))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "asset_id": asset_id, "relation_kind": "affected" }))
        .await
        .assert_status(201);

    // 5. Strict Sandboxed Guest Security Isolation:
    //    - Add 1 public comment and 1 INTERNAL NOTE on the shared ticket
    //    - Add 1 private (client_visible = false) issue in the same project
    create!(Comment {
        issue_id: ticket_id,
        author_id: admin.id,
        is_internal: false,
        body_json: json!({ "type": "doc", "content": [] }),
        body_text: "Public update: investigating gateway.",
    })
    .await?;
    create!(Comment {
        issue_id: ticket_id,
        author_id: admin.id,
        is_internal: true,
        body_json: json!({ "type": "doc", "content": [] }),
        body_text: "SECRET INTERNAL NOTE: margin is 62% cost $40/h",
    })
    .await?;

    let private_issue = create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: admin.clone(),
        issue_type_id: issue_type.id,
        status_id: None,
        priority_id: None,
        summary: "Internal security audit (DO NOT LEAK)".to_owned(),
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

    // Before sharing, guest gets 403 on ticket
    app.get(format!("/guest/shared-work/issues/{ticket_id}"))
        .acting_as(&guest)
        .header("Accept", "application/json")
        .await
        .assert_status(403);

    // Share project with guest (comment level)
    app.post(format!("/projects/{}/guest-shares", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "guest_user_id": guest.id, "access_level": "comment" }))
        .await
        .assert_status(201);

    // Guest can view client_visible ticket, sees ONLY public comment (ZERO internal notes leaked!)
    let g_view = app
        .get(format!("/guest/shared-work/issues/{ticket_id}"))
        .acting_as(&guest)
        .header("Accept", "application/json")
        .await;
    g_view.assert_status(200);
    let comments = g_view.json()["comments"].as_array().unwrap().clone();
    assert_eq!(comments.len(), 1);
    assert_eq!(comments[0]["body_text"], "Public update: investigating gateway.");

    // Guest gets 403 on non-client-visible internal issue!
    app.get(format!("/guest/shared-work/issues/{}", private_issue.id))
        .acting_as(&guest)
        .header("Accept", "application/json")
        .await
        .assert_status(403);

    // Guest is still blocked (403) from internal workspace routes like /projects/{id}/financials
    app.get(format!("/projects/{}/financials", project.id))
        .acting_as(&guest)
        .header("Accept", "application/json")
        .await
        .assert_status(403);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn scim_provisioning_saml_metadata_passkeys_retention_and_org_backup_restore_work(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().create().await?;
    let org = create_organization_with_defaults(&admin, "Compliance Org", None).await?;

    // 1. SCIM 2.0 Token + Create User + Deprovision User
    let tok_res = app
        .post("/admin/scim/tokens")
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "name": "Okta Production SCIM" }))
        .await;
    tok_res.assert_status(201);
    let scim_bearer = tok_res.json()["plain_token"].as_str().unwrap().to_owned();

    let scim_user = app
        .post("/scim/v2/Users")
        .header("Authorization", format!("Bearer {scim_bearer}"))
        .header("Accept", "application/json")
        .json(json!({ "userName": "new.hire@enterprise.io", "displayName": "New Hire", "active": true }))
        .await;
    scim_user.assert_status(201);
    let provisioned_id = scim_user.json()["id"].as_str().unwrap().to_owned();

    let scim_list = app
        .get("/scim/v2/Users")
        .header("Authorization", format!("Bearer {scim_bearer}"))
        .header("Accept", "application/json")
        .await;
    scim_list.assert_status(200);
    assert_eq!(scim_list.json()["totalResults"], 2);

    // Deprovision via SCIM PATCH active: false -> removes Org membership immediately!
    let scim_deprov = app
        .patch(format!("/scim/v2/Users/{provisioned_id}"))
        .header("Authorization", format!("Bearer {scim_bearer}"))
        .header("Accept", "application/json")
        .json(json!({ "active": false }))
        .await;
    scim_deprov.assert_status(200);
    assert_eq!(scim_deprov.json()["active"], false);

    // Cross-tenant SCIM PATCH against a user NOT in this organization MUST return 404!
    let foreign_user = User::factory().create().await?;
    app.patch(format!("/scim/v2/Users/{}", foreign_user.id))
        .header("Authorization", format!("Bearer {scim_bearer}"))
        .header("Accept", "application/json")
        .json(json!({ "active": false, "displayName": "Hijacked" }))
        .await
        .assert_status(404);

    // 2. SAML 2.0 Provider + Metadata XML
    let saml_res = app
        .post("/admin/saml/providers")
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Entra ID SAML",
            "entity_id": "https://compasify.example/saml/sp",
            "sso_url": "https://login.microsoftonline.com/demo/saml2",
            "x509_certificate": "MIIC_DEMO_CERT"
        }))
        .await;
    saml_res.assert_status(201);
    let saml_id = saml_res.json()["saml_provider"]["id"].as_u64().unwrap();

    let meta = app.get(format!("/auth/saml/{saml_id}/metadata")).await;
    meta.assert_status(200);
    meta.assert_see("EntityDescriptor");

    // 3. Passkeys, SIEM Stream, Retention/Legal Hold, and Full Org Backup + Checksum Restore Verification
    app.post("/profile/passkeys")
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "credential_id": "cred_yubikey_01", "public_key_cose": "cose_pub_hex", "name": "YubiKey 5" }))
        .await
        .assert_status(201);

    app.post("/admin/compliance/siem")
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(
            json!({ "name": "Datadog SIEM", "provider": "datadog", "endpoint_url": "https://siem.example.com/ingest" }),
        )
        .await
        .assert_status(201);

    app.put("/admin/compliance/retention")
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "entity_scope": "audit_logs",
            "retention_days": 2555,
            "legal_hold_enabled": true,
            "legal_hold_reason": "SOC2 Type II hold"
        }))
        .await
        .assert_status(200);

    let snap_res = app
        .post("/admin/compliance/backups")
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({}))
        .await;
    snap_res.assert_status(201);
    let snap_id = snap_res.json()["snapshot"]["id"].as_u64().unwrap();

    let ver_res = app
        .post(format!("/admin/compliance/backups/{snap_id}/verify-restore"))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({}))
        .await;
    ver_res.assert_status(200);
    assert_eq!(ver_res.json()["checksum_verified"], true);
    assert!(org.id > 0);

    Ok(())
}
