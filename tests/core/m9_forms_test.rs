use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Attachment as AttachmentModel, CustomField, CustomFieldContext, CustomFieldType, FormChannel, FormSubmission,
    FormSubmissionRoute, Issue, IssueCustomFieldValue, IssueSecurityLevel, IssueSecurityLevelMember,
    IssueSecurityScheme, IssueType, OrgRole, Organization, OrganizationMember, Priority, Project, ProjectForm,
    ProjectRole, ProjectRoleAssignment, SecurityMemberType, SubjectType, SystemSetting, User,
};
use laravel::http::client::Attachment;
use laravel::model::{create, update};
use laravel::storage;
use laravel::stream::TryStreamExt;
use laravel::testing::prelude::*;
use serde_json::json;

struct FormsFixture {
    #[allow(dead_code)]
    org: Organization,
    #[allow(dead_code)]
    other_org: Organization,
    owner: User,
    dev: User,
    viewer: User,
    stranger: User,
    project: Project,
    other_project: Project,
    task_type: IssueType,
    subtask_type: IssueType,
    high_priority: Priority,
    low_priority: Priority,
    cf_env: CustomField,
    cf_ticket_ref: CustomField,
    foreign_cf: CustomField,
}

#[laravel::test]
async fn publish_requires_an_answer_path_for_required_custom_fields(app: Application) -> laravel::Result<()> {
    let f = setup_forms_fixture(&app).await?;
    let mut context = CustomFieldContext::first_where(CustomFieldContext::custom_field_id.eq(f.cf_env.id))
        .await?
        .unwrap();
    update!(context { is_required: true }).await?;
    let forms_url = format!("/projects/{}/forms", f.project.id);
    let summary = json!({ "source": "standard", "field_key": "summary", "label": "Summary" });
    let field_key = format!("cf_{}", f.cf_env.id);
    let mut environment = json!({ "source": "custom", "field_key": field_key, "label": "Environment" });
    let draft = app
        .post(&forms_url)
        .acting_as(&f.owner)
        .json(json!({
            "title": "Publish readiness", "issue_type_id": f.task_type.id, "is_active": false,
            "public_enabled": true, "fields_config": [summary],
        }))
        .await
        .assert_created()
        .json();
    let form_url = format!("{forms_url}/{}", draft["id"].as_u64().unwrap());
    let refused = app
        .patch(&form_url)
        .acting_as(&f.owner)
        .json(json!({ "is_active": true }))
        .await
        .assert_unprocessable()
        .json();
    assert!(refused["errors"].get("fields_config").is_some());
    environment["show_when"] = json!({ "field_key": "summary", "equals": "Only some answers" });
    app.patch(&form_url)
        .acting_as(&f.owner)
        .json(json!({
            "is_active": true, "fields_config": [summary, environment],
        }))
        .await
        .assert_unprocessable();
    environment.as_object_mut().unwrap().remove("show_when");
    environment["hidden"] = json!(true);
    environment["default_value"] = json!("Not an allowed option");
    app.patch(&form_url)
        .acting_as(&f.owner)
        .json(json!({
            "is_active": true, "fields_config": [summary, environment],
        }))
        .await
        .assert_unprocessable();
    assert!(
        !ProjectForm::find_or_fail(draft["id"].as_u64().unwrap())
            .await?
            .is_active
    );

    environment["default_value"] = json!("Staging");
    app.patch(&form_url)
        .acting_as(&f.owner)
        .json(json!({
            "is_active": true, "fields_config": [summary, environment],
        }))
        .await
        .assert_ok();
    let intake_url = format!("/intake/{}", draft["public_token"].as_str().unwrap());
    let result = app
        .post(&intake_url)
        .json(json!({ "summary": "Hidden default works" }))
        .await
        .assert_created()
        .json();
    let issue = Issue::find_or_fail(result["issue"]["id"].as_u64().unwrap()).await?;
    assert_eq!(issue.custom_fields[&field_key], "Staging");

    environment["hidden"] = json!(false);
    environment["default_value"] = json!(null);
    app.patch(&form_url)
        .acting_as(&f.owner)
        .json(json!({ "fields_config": [summary, environment] }))
        .await
        .assert_ok();
    app.post(&intake_url)
        .json(json!({ "summary": "No answer" }))
        .await
        .assert_unprocessable();
    app.post(&intake_url)
        .json(json!({ "summary": "Answered", (field_key.as_str()): "Production" }))
        .await
        .assert_created();
    update!(context {
        default_value: Some(json!("Production"))
    })
    .await?;
    app.patch(&form_url)
        .acting_as(&f.owner)
        .json(json!({ "fields_config": [summary] }))
        .await
        .assert_ok();
    let result = app
        .post(&intake_url)
        .json(json!({ "summary": "Context default works" }))
        .await
        .assert_created()
        .json();
    let issue = Issue::find_or_fail(result["issue"]["id"].as_u64().unwrap()).await?;
    assert_eq!(issue.custom_fields[&field_key], "Production");
    Ok(())
}

#[laravel::test]
async fn internal_form_distinguishes_missing_custom_answer_from_explicit_null(app: Application) -> laravel::Result<()> {
    let f = setup_forms_fixture(&app).await?;
    let mut context = CustomFieldContext::first_where(CustomFieldContext::custom_field_id.eq(f.cf_env.id))
        .await?
        .unwrap();
    update!(context {
        default_value: Some(json!("Staging"))
    })
    .await?;
    let field_key = format!("cf_{}", f.cf_env.id);
    let forms_url = format!("/projects/{}/forms", f.project.id);
    let summary = json!({ "source": "standard", "field_key": "summary", "label": "Summary" });
    let environment = json!({ "source": "custom", "field_key": field_key, "label": "Environment" });
    let form = app
        .post(&forms_url)
        .acting_as(&f.owner)
        .json(json!({
            "title": "Context defaults", "issue_type_id": f.task_type.id, "fields_config": [summary, environment],
        }))
        .await
        .assert_created()
        .json();
    let form_url = format!("{forms_url}/{}", form["id"].as_u64().unwrap());
    let index = app.get(&forms_url).acting_as(&f.dev).await.assert_inertia();
    assert_eq!(index.page().props["canCreateIssues"], true);
    assert_eq!(index.page().props["canAdminister"], false);
    assert_eq!(index.page().props["customFields"], json!([]));
    let submit_url = format!("{form_url}/submit");
    let page = app.get(&submit_url).acting_as(&f.dev).await.assert_inertia();
    assert_eq!(page.page().props["metadata"]["customFields"][0]["id"], f.cf_env.id);
    for form_default in [None, Some("Production")] {
        let mut field = environment.clone();
        field["default_value"] = json!(form_default);
        app.patch(&form_url)
            .acting_as(&f.owner)
            .json(json!({ "fields_config": [summary, field] }))
            .await
            .assert_ok();
        for (values, expected) in [
            (
                json!({ "summary": "Use default" }),
                Some(json!(form_default.unwrap_or("Staging"))),
            ),
            (json!({ "summary": "Clear default", (field_key.as_str()): null }), None),
        ] {
            let result = app
                .post(&submit_url)
                .acting_as(&f.dev)
                .form([("values", &values.to_string())])
                .header("Accept", "application/json")
                .await
                .assert_created()
                .json();
            let issue = Issue::find_or_fail(result["issue"]["id"].as_u64().unwrap()).await?;
            assert_eq!(issue.custom_fields.get(&field_key).cloned(), expected);
        }
    }
    Ok(())
}

#[laravel::test]
async fn public_intake_ignores_people_fields_and_defaults_at_both_boundaries(app: Application) -> laravel::Result<()> {
    let f = setup_forms_fixture(&app).await?;
    let person = create!(CustomField {
        organization_id: f.org.id,
        name: "Internal contact",
        field_key: "internal_contact",
        field_type: CustomFieldType::UserPicker,
    })
    .await?;
    let people = create!(CustomField {
        organization_id: f.org.id,
        name: "Internal reviewers",
        field_key: "internal_reviewers",
        field_type: CustomFieldType::MultiUserPicker,
    })
    .await?;
    let mut context = create!(CustomFieldContext {
        custom_field_id: people.id,
        project_ids: Some(json!([f.project.id])),
        default_value: Some(json!([f.owner.id])),
        is_required: false,
    })
    .await?;
    let person_key = format!("cf_{}", person.id);
    let people_key = format!("cf_{}", people.id);
    let forms_url = format!("/projects/{}/forms", f.project.id);
    let created = app
        .post(&forms_url)
        .acting_as(&f.owner)
        .json(json!({
            "title": "External questions", "issue_type_id": f.task_type.id, "public_enabled": true,
            "fields_config": [
                { "source": "standard", "field_key": "summary", "label": "Summary" },
                { "source": "custom", "field_key": person_key, "label": "Internal contact", "required": true,
                    "default_value": f.dev.id },
                { "source": "custom", "field_key": people_key, "label": "Internal reviewers", "hidden": true,
                    "default_value": [f.dev.id] }
            ]
        }))
        .await
        .assert_created()
        .json();
    let intake_url = format!("/intake/{}", created["public_token"].as_str().unwrap());
    let public = app
        .get(&intake_url)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(public["form"]["fields_config"].as_array().unwrap().len(), 1);
    assert!(public["metadata"].get("customFields").is_none());
    assert!(public["metadata"].get("users").is_none());

    for user_id in [f.dev.id, f.stranger.id] {
        let result = app
            .post(&intake_url)
            .json(json!({
                "summary": "External question", "custom_fields": { "internal_contact": user_id,
                    (format!("cf[{}]", people.id)): [user_id] },
            }))
            .await
            .assert_created()
            .json();
        let submission = FormSubmission::find_or_fail(result["submission_id"].as_u64().unwrap()).await?;
        assert_eq!(submission.payload, json!({ "summary": "External question" }));
        let issue = Issue::find_or_fail(submission.issue_id.unwrap()).await?;
        assert!(issue.custom_fields.get(&person_key).is_none());
        assert!(issue.custom_fields.get(&people_key).is_none());
    }

    let browser = app.get(&forms_url).acting_as(&f.viewer).await.assert_inertia();
    assert_eq!(browser.page().props["users"], json!([]));
    assert_eq!(browser.page().props["customFields"], json!([]));
    let admin = app.get(&forms_url).acting_as(&f.owner).await.assert_inertia();
    let admin_page = admin.page();
    assert!(
        admin_page.props["users"]
            .as_array()
            .unwrap()
            .contains(&json!({ "id": f.dev.id, "name": f.dev.name }))
    );
    let internal_url = format!("{forms_url}/{}/submit", created["id"].as_u64().unwrap());
    let internal = app
        .get(&internal_url)
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(
        internal["metadata"]["users"]
            .as_array()
            .unwrap()
            .iter()
            .all(|user| user.as_object().unwrap().len() == 2)
    );
    let internal_result = app
        .post(&internal_url)
        .acting_as(&f.dev)
        .json(json!({ "summary": "Internal question" }))
        .await
        .assert_created()
        .json();
    let submission = FormSubmission::find_or_fail(internal_result["submission_id"].as_u64().unwrap()).await?;
    assert_eq!(submission.payload[&person_key], f.dev.id);

    update!(context { is_required: true }).await?;
    app.get(&intake_url).await.assert_not_found();
    app.post(&intake_url)
        .json(json!({ "summary": "Now incompatible" }))
        .await
        .assert_not_found();
    app.post(&forms_url)
        .acting_as(&f.owner)
        .json(json!({
            "title": "Incompatible form", "issue_type_id": f.task_type.id, "public_enabled": true,
            "fields_config": [{ "source": "standard", "field_key": "summary", "label": "Summary" }],
        }))
        .await
        .assert_unprocessable();
    Ok(())
}

#[laravel::test]
async fn intake_checks_field_context_and_uses_strict_dates_for_conditions(app: Application) -> laravel::Result<()> {
    let f = setup_forms_fixture(&app).await?;
    let forms_url = format!("/projects/{}/forms", f.project.id);
    let mut context = CustomFieldContext::first_where(CustomFieldContext::custom_field_id.eq(f.cf_env.id))
        .await?
        .unwrap();
    let key = format!("cf_{}", f.cf_env.id);
    let config = json!([
        { "source": "standard", "field_key": "summary", "label": "Summary" },
        { "source": "standard", "field_key": "due_date", "label": "Due date" },
        { "source": "standard", "field_key": "description", "label": "Description", "required": true,
            "show_when": { "field_key": "due_date", "equals": "2027-01-10" } },
        { "source": "custom", "field_key": key, "label": "Environment" },
    ]);
    update!(context {
        project_ids: Some(json!([f.other_project.id]))
    })
    .await?;
    let form = json!({ "title": "Dated request", "public_enabled": true, "issue_type_id": f.task_type.id, "fields_config": config });
    app.post(&forms_url)
        .acting_as(&f.owner)
        .json(form.clone())
        .await
        .assert_unprocessable();
    update!(context {
        project_ids: Some(json!([f.project.id]))
    })
    .await?;
    let created = app
        .post(&forms_url)
        .acting_as(&f.owner)
        .json(form)
        .await
        .assert_created()
        .json();
    let mut invalid_dates = config;
    invalid_dates[2]["show_when"]["equals"] = json!("2027-01-10T00:00:00Z");
    let form_url = format!("{forms_url}/{}", created["id"].as_u64().unwrap());
    app.patch(&form_url)
        .acting_as(&f.owner)
        .json(json!({ "fields_config": invalid_dates }))
        .await
        .assert_unprocessable();
    update!(context {
        project_ids: Some(json!([f.other_project.id]))
    })
    .await?;
    let intake_url = format!("/intake/{}", created["public_token"].as_str().unwrap());
    let public = app
        .get(&intake_url)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(public["form"]["fields_config"].as_array().unwrap().len(), 3);
    let internal = app
        .get(format!("{form_url}/submit"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(internal["form"]["fields_config"].as_array().unwrap().len(), 3);

    for (date, error) in [
        ("2027-01-10", "description"),
        ("2027-01-10T00:00:00Z", "due_date"),
        ("2027-02-30", "due_date"),
    ] {
        let result = app
            .post(&intake_url)
            .json(json!({ "summary": "Dated request", "due_date": date }))
            .await
            .assert_unprocessable()
            .json();
        assert!(result["errors"].get(error).is_some());
    }
    let result = app
        .post(&intake_url)
        .json(json!({ "summary": "Dated request", "due_date": "2027-01-10",
            "description": "Details", "custom_fields": { "environment": "Production" }
        }))
        .await
        .assert_created()
        .json();
    let submission = FormSubmission::find_or_fail(result["submission_id"].as_u64().unwrap()).await?;
    assert!(submission.payload.get(&key).is_none());
    let issue = Issue::find_or_fail(submission.issue_id.unwrap()).await?;
    assert!(issue.custom_fields.get(&key).is_none());
    Ok(())
}

#[laravel::test]
async fn form_visibility_is_persisted_and_enforced_on_public_submissions(app: Application) -> laravel::Result<()> {
    let mut f = setup_forms_fixture(&app).await?;
    let forms_url = format!("/projects/{}/forms", f.project.id);
    let expected_priority = format!("0{}", f.high_priority.id);
    let component = app
        .post(format!("/projects/{}/components", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "name": "Mobile", "lead_id": f.dev.id, "description": "Internal only" }))
        .await
        .assert_created()
        .json();
    let created = app
        .post(&forms_url)
        .acting_as(&f.owner)
        .json(json!({
            "title": "Conditional intake",
            "issue_type_id": f.task_type.id,
            "public_enabled": true,
            "fields_config": [
                { "source": "standard", "field_key": "summary", "label": "Summary", "order": 0 },
                { "source": "standard", "field_key": "description", "label": "Description", "required": true, "order": 1,
                    "show_when": { "field_key": "priority_id", "equals": expected_priority } },
                { "source": "standard", "field_key": "priority_id", "label": "Priority", "order": 2 },
                { "source": "standard", "field_key": "component_ids", "label": "Component", "order": 3 },
                { "source": "custom", "field_key": format!("cf_{}", f.cf_env.id), "custom_field_id": f.cf_env.id,
                    "label": "Environment", "order": 4 }
            ]
        }))
        .await
        .assert_created()
        .json();
    let intake_url = format!("/intake/{}", created["public_token"].as_str().unwrap());
    let preview = app.get(&intake_url).await.assert_inertia();
    assert_eq!(
        preview.page().props["form"]["fields_config"][1]["show_when"]["equals"],
        expected_priority
    );
    let preview = preview.page();
    let props = &preview.props;
    assert_eq!(
        props["metadata"]["components"],
        json!([{ "id": component["id"], "name": "Mobile" }])
    );
    assert_eq!(
        props["metadata"]["customFields"][0],
        json!({
            "id": f.cf_env.id, "name": "Environment", "field_type": "single_select", "description": null,
            "options": ["Production", "Staging"],
        })
    );

    for priority in [json!(f.high_priority.id), json!(expected_priority)] {
        let errors = app
            .post(&intake_url)
            .json(json!({ "summary": "Incident", "priority_id": priority }))
            .await
            .assert_unprocessable()
            .json();
        assert!(errors["errors"].get("description").is_some());
    }
    let result = app
        .post(&intake_url)
        .json(json!({
            "summary": "Question", "description": "A hidden answer must not persist"
        }))
        .await
        .assert_created()
        .json();
    let submission = FormSubmission::find_or_fail(result["submission_id"].as_u64().unwrap()).await?;
    assert_eq!(submission.payload["summary"], "Question");
    assert!(submission.payload.get("description").is_none());

    let scheme = create!(IssueSecurityScheme {
        organization_id: f.org.id,
        name: "Intake security"
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Developer only",
        is_default: false
    })
    .await?;
    create!(IssueSecurityLevelMember {
        issue_security_level_id: level.id,
        member_type: SecurityMemberType::User,
        member_id: Some(f.dev.id)
    })
    .await?;
    update!(f.project { issue_security_scheme_id: Some(scheme.id) }).await?;
    let mut restricted_issue = Issue::find_or_fail(result["issue"]["id"].as_u64().unwrap()).await?;
    let visible = app
        .post(&intake_url)
        .json(json!({ "summary": "Visible response" }))
        .await
        .assert_created()
        .json();
    update!(restricted_issue {
        security_level_id: Some(level.id)
    })
    .await?;
    for _ in 0..50 {
        create!(FormSubmission {
            organization_id: f.org.id,
            project_id: f.project.id,
            project_form_id: submission.project_form_id,
            issue_id: Some(restricted_issue.id),
            channel: FormChannel::Public,
            payload: json!({"summary": "Restricted response"}),
        })
        .await?;
    }
    let purged_result = app
        .post(&intake_url)
        .json(json!({ "summary": "Purged response" }))
        .await
        .assert_created()
        .json();
    let purged_issue = Issue::find_or_fail(purged_result["issue"]["id"].as_u64().unwrap()).await?;
    purged_issue.delete().await?;
    let purged_submission = FormSubmission::find_or_fail(purged_result["submission_id"].as_u64().unwrap()).await?;
    assert_eq!(purged_submission.issue_id, None);

    let owner_page = app.get(&forms_url).acting_as(&f.owner).await.assert_inertia();
    assert_eq!(owner_page.page().props["submissions"].as_array().unwrap().len(), 1);
    assert_eq!(
        owner_page.page().props["submissions"][0]["id"],
        visible["submission_id"]
    );
    assert_eq!(owner_page.page().props["forms"][0]["submission_count"], 1);
    let viewer_page = app.get(&forms_url).acting_as(&f.viewer).await.assert_inertia();
    assert_eq!(viewer_page.page().props["submissions"], json!([]));
    assert_eq!(viewer_page.page().props["forms"][0]["submission_count"], 0);
    Ok(())
}

#[laravel::test]
async fn forms_require_a_usable_summary_on_create_and_update(app: Application) -> laravel::Result<()> {
    let f = setup_forms_fixture(&app).await?;
    let url = format!("/projects/{}/forms", f.project.id);
    app.post(&url)
        .acting_as(&f.owner)
        .json(json!({
            "title": "No summary", "issue_type_id": f.task_type.id, "fields_config": [],
        }))
        .await
        .assert_unprocessable();
    let created = app
        .post(&url)
        .acting_as(&f.owner)
        .json(json!({
            "title": "Has summary", "issue_type_id": f.task_type.id, "public_enabled": true,
            "fields_config": [{ "source": "standard", "field_key": "summary", "label": "Summary", "hidden": true,
                "default_value": "Generated summary" }],
        }))
        .await
        .assert_created()
        .json();
    let id = created["id"].as_u64().unwrap();
    app.patch(format!("{url}/{id}"))
        .acting_as(&f.owner)
        .json(json!({
            "fields_config": [{ "source": "standard", "field_key": "summary", "label": "Summary", "hidden": true }],
        }))
        .await
        .assert_unprocessable();
    let intake_url = format!("/intake/{}", created["public_token"].as_str().unwrap());
    let result = app.post(intake_url).json(json!({})).await.assert_created().json();
    let submission = FormSubmission::find_or_fail(result["submission_id"].as_u64().unwrap()).await?;
    assert_eq!(submission.payload["summary"], "Generated summary");
    Ok(())
}

async fn add_member(org_id: u64, user_id: u64, role: OrgRole) -> laravel::Result<()> {
    create!(OrganizationMember {
        organization_id: org_id,
        user_id,
        role,
        joined_at: laravel::now(),
    })
    .await?;
    Ok(())
}

async fn assign_role(org_id: u64, project_id: u64, user_id: u64, role_name: &str) -> laravel::Result<()> {
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org_id) & ProjectRole::name.eq(role_name))
        .await?
        .expect("role exists");
    create!(ProjectRoleAssignment {
        project_id,
        project_role_id: role.id,
        subject_type: SubjectType::User,
        subject_id: user_id,
    })
    .await?;
    Ok(())
}

async fn setup_forms_fixture(app: &Application) -> laravel::Result<FormsFixture> {
    let owner = User::factory().create().await?;
    let dev = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let stranger = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Forms Org", Some("forms-org")).await?;
    let other_org =
        create_organization_with_defaults(&stranger, "Foreign Forms Org", Some("foreign-forms-org")).await?;

    add_member(org.id, dev.id, OrgRole::Member).await?;
    add_member(org.id, viewer.id, OrgRole::Member).await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "FRM", "name": "Forms Project", "template": "scrum", "access_level": "private" }))
        .await
        .assert_redirect();
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "FR2", "name": "Second Project", "template": "kanban", "access_level": "open" }))
        .await
        .assert_redirect();

    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("FRM"))
        .await?
        .unwrap();
    let other_project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("FR2"))
        .await?
        .unwrap();

    assign_role(org.id, project.id, dev.id, "Developers").await?;
    assign_role(org.id, project.id, viewer.id, "Viewers").await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let subtask_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("sub-task"))
        .await?
        .unwrap();

    let priorities = Priority::query()
        .filter(Priority::organization_id.eq(org.id))
        .order_by(Priority::rank)
        .get()
        .await?;
    let high_priority = priorities[0].clone();
    let low_priority = priorities.last().unwrap().clone();

    let cf_env = create!(CustomField {
        organization_id: org.id,
        name: "Environment",
        field_key: "environment",
        field_type: CustomFieldType::SingleSelect,
        options: json!(["Production", "Staging"]),
    })
    .await?;
    create!(CustomFieldContext {
        custom_field_id: cf_env.id,
        project_ids: Some(json!([project.id])),
        issue_type_ids: Some(json!([task_type.id])),
        is_required: false,
    })
    .await?;

    let cf_ticket_ref = create!(CustomField {
        organization_id: org.id,
        name: "Customer Ref",
        field_key: "customer_ref",
        field_type: CustomFieldType::ShortText,
        options: json!([]),
    })
    .await?;
    create!(CustomFieldContext {
        custom_field_id: cf_ticket_ref.id,
        project_ids: Some(json!([project.id])),
        issue_type_ids: Some(json!([task_type.id])),
        is_required: false,
    })
    .await?;

    let foreign_cf = create!(CustomField {
        organization_id: other_org.id,
        name: "Foreign CF",
        field_key: "foreign_cf",
        field_type: CustomFieldType::ShortText,
        options: json!([]),
    })
    .await?;

    Ok(FormsFixture {
        org,
        other_org,
        owner,
        dev,
        viewer,
        stranger,
        project,
        other_project,
        task_type,
        subtask_type,
        high_priority,
        low_priority,
        cf_env,
        cf_ticket_ref,
        foreign_cf,
    })
}

#[laravel::test]
async fn form_builder_crud_validation_and_tab_toggle_work(app: Application) -> laravel::Result<()> {
    let f = setup_forms_fixture(&app).await?;

    // Unauthenticated cannot access forms builder
    app.get(format!("/projects/{}/forms", f.project.id))
        .await
        .assert_redirect();

    // Enable project `forms` tab via enabled_views
    app.patch(format!("/projects/{}/views", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "enabled_views": ["board", "issues", "forms"] }))
        .await
        .assert_ok();
    let reloaded_project = Project::find_or_fail(f.project.id).await?;
    assert_eq!(reloaded_project.enabled_views, json!(["board", "issues", "forms"]));

    // Non-admin dev/viewer cannot create forms (403); stranger gets 404
    app.post(format!("/projects/{}/forms", f.project.id))
        .acting_as(&f.dev)
        .json(json!({
            "title": "Dev Form",
            "issue_type_id": f.task_type.id,
        }))
        .await
        .assert_forbidden();

    app.post(format!("/projects/{}/forms", f.project.id))
        .acting_as(&f.stranger)
        .json(json!({
            "title": "Stranger Form",
            "issue_type_id": f.task_type.id,
        }))
        .await
        .assert_not_found();

    // Validation: subtask issue_type_id rejected (422)
    app.post(format!("/projects/{}/forms", f.project.id))
        .acting_as(&f.owner)
        .json(json!({
            "title": "Bad Subtask Form",
            "issue_type_id": f.subtask_type.id,
        }))
        .await
        .assert_unprocessable();

    // Validation: foreign organization custom_field_id rejected (422)
    app.post(format!("/projects/{}/forms", f.project.id))
        .acting_as(&f.owner)
        .json(json!({
            "title": "Foreign CF Form",
            "issue_type_id": f.task_type.id,
            "fields_config": [{
                "id": "f1",
                "source": "custom",
                "field_key": format!("cf_{}", f.foreign_cf.id),
                "custom_field_id": f.foreign_cf.id,
                "label": "Foreign",
                "required": false,
                "hidden": false,
                "order": 0
            }]
        }))
        .await
        .assert_unprocessable();

    // Validation: cross-org default_reporter_id rejected (422)
    app.post(format!("/projects/{}/forms", f.project.id))
        .acting_as(&f.owner)
        .json(json!({
            "title": "Foreign Reporter Form",
            "issue_type_id": f.task_type.id,
            "default_reporter_id": f.stranger.id,
        }))
        .await
        .assert_unprocessable();

    // Admin creates valid form mapping Issue Type + Standard Fields + Custom Fields + defaults
    let cf_env_key = format!("cf_{}", f.cf_env.id);
    let cf_ref_key = format!("cf_{}", f.cf_ticket_ref.id);
    let created = app
        .post(format!("/projects/{}/forms", f.project.id))
        .acting_as(&f.owner)
        .json(json!({
            "title": "Support Triage Intake",
            "description": "Report customer incidents directly into backlog",
            "issue_type_id": f.task_type.id,
            "default_reporter_id": f.owner.id,
            "allow_attachments": true,
            "internal_enabled": true,
            "public_enabled": false,
            "route_to_inbox": true,
            "is_active": true,
            "confirmation_message": "Thanks! Your request is queued.",
            "fields_config": [
                {
                    "id": "fld_summary",
                    "source": "standard",
                    "field_key": "summary",
                    "label": "Issue Summary",
                    "required": true,
                    "hidden": false,
                    "order": 0
                },
                {
                    "id": "fld_desc",
                    "source": "standard",
                    "field_key": "description",
                    "label": "Details",
                    "required": false,
                    "hidden": false,
                    "order": 1
                },
                {
                    "id": "fld_prio",
                    "source": "standard",
                    "field_key": "priority_id",
                    "label": "Priority",
                    "required": false,
                    "hidden": true,
                    "default_value": f.high_priority.id,
                    "order": 2
                },
                {
                    "id": "fld_labels",
                    "source": "standard",
                    "field_key": "labels",
                    "label": "Labels",
                    "required": false,
                    "hidden": true,
                    "default_value": ["intake", "triage"],
                    "order": 3
                },
                {
                    "id": "fld_env",
                    "source": "custom",
                    "field_key": cf_env_key,
                    "custom_field_id": f.cf_env.id,
                    "label": "Environment",
                    "required": true,
                    "hidden": false,
                    "default_value": "Production",
                    "order": 4
                },
                {
                    "id": "fld_ref",
                    "source": "custom",
                    "field_key": cf_ref_key,
                    "custom_field_id": f.cf_ticket_ref.id,
                    "label": "Customer Ref",
                    "required": true,
                    "hidden": false,
                    "order": 5
                }
            ]
        }))
        .await
        .assert_created()
        .json();

    let form_id = created["id"].as_u64().unwrap();
    assert_eq!(created["title"], "Support Triage Intake");

    // Inertia index page renders for dev (browse)
    app.get(format!("/projects/{}/forms", f.project.id))
        .acting_as(&f.dev)
        .await
        .assert_inertia()
        .component("Projects/Forms")
        .has("forms")
        .has("customFields");

    // Cross-project mismatch on update/delete returns 404
    app.patch(format!("/projects/{}/forms/{}", f.other_project.id, form_id))
        .acting_as(&f.owner)
        .json(json!({ "title": "Cross Project" }))
        .await
        .assert_not_found();

    // Regression: invalid fields_config on PATCH returns 422 and does NOT partially mutate title
    app.patch(format!("/projects/{}/forms/{}", f.project.id, form_id))
        .acting_as(&f.owner)
        .json(json!({
            "title": "Should Not Mutate Title",
            "fields_config": [{
                "id": "bad_cf",
                "source": "custom",
                "field_key": format!("cf_{}", f.foreign_cf.id),
                "custom_field_id": f.foreign_cf.id,
                "label": "Foreign CF",
                "required": false,
                "hidden": false,
                "order": 0
            }]
        }))
        .await
        .assert_unprocessable();
    assert_eq!(ProjectForm::find_or_fail(form_id).await?.title, "Support Triage Intake");

    // Update & delete
    app.patch(format!("/projects/{}/forms/{}", f.project.id, form_id))
        .acting_as(&f.owner)
        .json(json!({ "title": "Support Triage Intake v2", "public_enabled": true }))
        .await
        .assert_ok();
    assert!(ProjectForm::find_or_fail(form_id).await?.public_enabled);

    app.delete(format!("/projects/{}/forms/{}", f.project.id, form_id))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_successful();
    assert!(ProjectForm::find(form_id).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn internal_and_public_form_submissions_enforce_toggles_validation_attachments_and_backlog_routing(
    app: Application,
) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let s3_disk = storage::fake("s3")?;
    let mut settings = SystemSetting::current().await?;
    update!(settings { storage_driver: "s3" }).await?;
    let f = setup_forms_fixture(&app).await?;

    let cf_env_key = format!("cf_{}", f.cf_env.id);
    let cf_ref_key = format!("cf_{}", f.cf_ticket_ref.id);

    // Create form with both channels initially enabled, allow_attachments = true, route_to_inbox = true (falls back to backlog)
    let created = app
        .post(format!("/projects/{}/forms", f.project.id))
        .acting_as(&f.owner)
        .json(json!({
            "title": "Bug Intake Form",
            "description": "Public & Internal Intake",
            "issue_type_id": f.task_type.id,
            "default_reporter_id": f.owner.id,
            "allow_attachments": true,
            "internal_enabled": true,
            "public_enabled": true,
            "route_to_inbox": true,
            "is_active": true,
            "confirmation_message": "Received into backlog!",
            "fields_config": [
                {
                    "id": "s1",
                    "source": "standard",
                    "field_key": "summary",
                    "label": "Summary",
                    "required": true,
                    "hidden": false,
                    "order": 0
                },
                {
                    "id": "s2",
                    "source": "standard",
                    "field_key": "description",
                    "label": "Description",
                    "required": false,
                    "hidden": false,
                    "order": 1
                },
                {
                    "id": "s3",
                    "source": "standard",
                    "field_key": "priority_id",
                    "label": "Priority",
                    "required": false,
                    "hidden": true,
                    "default_value": f.high_priority.id,
                    "order": 2
                },
                {
                    "id": "s4",
                    "source": "standard",
                    "field_key": "labels",
                    "label": "Labels",
                    "required": false,
                    "hidden": true,
                    "default_value": ["intake"],
                    "order": 3
                },
                {
                    "id": "s5",
                    "source": "standard",
                    "field_key": "reporter_name",
                    "label": "Your Name",
                    "required": false,
                    "hidden": false,
                    "order": 4
                },
                {
                    "id": "s6",
                    "source": "standard",
                    "field_key": "reporter_email",
                    "label": "Your Email",
                    "required": false,
                    "hidden": false,
                    "order": 5
                },
                {
                    "id": "c1",
                    "source": "custom",
                    "field_key": cf_env_key,
                    "custom_field_id": f.cf_env.id,
                    "label": "Environment",
                    "required": true,
                    "hidden": false,
                    "default_value": "Staging",
                    "order": 6
                },
                {
                    "id": "c2",
                    "source": "custom",
                    "field_key": cf_ref_key,
                    "custom_field_id": f.cf_ticket_ref.id,
                    "label": "Customer Ref",
                    "required": true,
                    "hidden": false,
                    "order": 7
                }
            ]
        }))
        .await
        .assert_created()
        .json();

    let form_id = created["id"].as_u64().unwrap();
    let token = created["public_token"].as_str().unwrap().to_owned();

    // =========================================================================
    // 1. Authenticated Internal Submission
    // =========================================================================
    app.get(format!("/projects/{}/forms/{}/submit", f.project.id, form_id))
        .acting_as(&f.dev)
        .await
        .assert_inertia()
        .component("Forms/Submit")
        .has("form")
        .has("metadata");

    // Viewer lacks CreateIssues -> 403 even on internal submit
    app.post(format!("/projects/{}/forms/{}/submit", f.project.id, form_id))
        .acting_as(&f.viewer)
        .json(json!({ "summary": "Should be forbidden" }))
        .await
        .assert_forbidden();

    let internal_cf = json!({
        cf_env_key.clone(): "Production",
        cf_ref_key.clone(): "CUST-101"
    });
    // Force the last insert to fail after the issue and attachment were written.
    laravel::db::query!("ALTER TABLE form_submissions ADD CONSTRAINT fail_submission CHECK (false) NOT VALID")
        .statement()
        .await?;
    app.post(format!("/projects/{}/forms/{}/submit", f.project.id, form_id))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .attach(
            "attachments[]",
            Attachment::from_data(b"internal log payload".as_slice(), "internal-log.txt"),
        )
        .form([
            ("summary", "Internal Form Bug Report"),
            ("description", "Reproduced internally"),
            ("custom_fields", &internal_cf.to_string()),
        ])
        .await
        .assert_status(500);
    laravel::db::query!("ALTER TABLE form_submissions DROP CONSTRAINT fail_submission")
        .statement()
        .await?;
    assert!(
        Issue::first_where(Issue::summary.eq("Internal Form Bug Report"))
            .await?
            .is_none()
    );
    let leftovers: Vec<String> = storage::disk("s3")?.all_files("attachments").try_collect().await?;
    assert!(leftovers.is_empty(), "Orphaned attachments: {leftovers:?}");
    let internal_res = app
        .post(format!("/projects/{}/forms/{}/submit", f.project.id, form_id))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .attach(
            "attachments[]",
            Attachment::from_data(b"internal log payload".as_slice(), "internal-log.txt"),
        )
        .form([
            ("summary", "Internal Form Bug Report"),
            ("description", "Reproduced internally"),
            ("custom_fields", &internal_cf.to_string()),
        ])
        .await
        .assert_created()
        .json();

    assert_eq!(internal_res["routed_to"], "inbox");
    let internal_issue_id = internal_res["issue"]["id"].as_u64().unwrap();
    let internal_issue = Issue::find_or_fail(internal_issue_id).await?;
    assert_eq!(internal_issue.project_id, f.project.id);
    assert_eq!(internal_issue.sprint_id, None);
    assert_eq!(internal_issue.reporter_id, f.dev.id);
    assert_eq!(internal_issue.priority_id, f.high_priority.id);
    assert_eq!(internal_issue.custom_fields[&cf_env_key], json!("Production"));
    assert_eq!(internal_issue.custom_fields[&cf_ref_key], json!("CUST-101"));

    let internal_atts = AttachmentModel::query()
        .filter(AttachmentModel::issue_id.eq(internal_issue_id))
        .get()
        .await?;
    assert_eq!(internal_atts.len(), 1);
    assert_eq!(internal_atts[0].filename, "internal-log.txt");
    assert_eq!(internal_atts[0].storage_disk, "s3");
    s3_disk.assert_exists(&internal_atts[0].storage_path).await;

    let internal_sub_id = internal_res["submission_id"].as_u64().unwrap();
    let internal_sub = FormSubmission::find_or_fail(internal_sub_id).await?;
    assert_eq!(internal_sub.channel, FormChannel::Internal);
    assert_eq!(internal_sub.routed_to, FormSubmissionRoute::Inbox);
    assert_eq!(internal_sub.attachment_count, 1);

    // =========================================================================
    // 2. Unauthenticated Public Intake (GET & POST /intake/{token})
    // =========================================================================
    let public_page = app.get(format!("/intake/{token}")).await.assert_inertia();
    public_page
        .component("Forms/PublicSubmit")
        .has("form")
        .has("project")
        .has("issueType")
        .has("metadata");

    // Zero PII leak: guest props must NOT contain org member emails or `users` list, and must hide `hidden: true` fields
    let page_props = &public_page.page().props;
    assert!(page_props["metadata"].get("users").is_none());
    let serialized_props = serde_json::to_string(page_props).unwrap();
    assert!(!serialized_props.contains(&f.owner.email));
    assert!(!serialized_props.contains(&f.dev.email));
    let visible_fields = page_props["form"]["fields_config"].as_array().unwrap();
    assert!(visible_fields.iter().all(|fld| fld["hidden"] == false));

    // Missing required field `cf_ticket_ref` -> 422 and NO orphaned Issue created
    let issue_count_before = Issue::query()
        .filter(Issue::project_id.eq(f.project.id))
        .count()
        .await?;
    app.post(format!("/intake/{token}"))
        .json(json!({
            "summary": "Missing Required CF",
            "custom_fields": { cf_env_key.clone(): "Staging" }
        }))
        .await
        .assert_unprocessable();
    let issue_count_after = Issue::query()
        .filter(Issue::project_id.eq(f.project.id))
        .count()
        .await?;
    assert_eq!(issue_count_before, issue_count_after);

    // Valid unauthenticated public intake with multipart attachment, custom fields, and attempted hidden/unconfigured injection
    let public_cf = json!({
        cf_env_key.clone(): "Staging",
        cf_ref_key.clone(): "EXT-900"
    });
    let public_res = app
        .post(format!("/intake/{token}"))
        .header("Accept", "application/json")
        .attach(
            "attachments[]",
            Attachment::from_data(b"public screenshot bytes".as_slice(), "screenshot.png"),
        )
        .form([
            ("summary", "Public Checkout Error"),
            ("description", "Button freezes on Safari"),
            ("reporter_name", "External Alice"),
            ("reporter_email", "alice@customer.example"),
            // Attempted injection of unconfigured / hidden fields must be ignored:
            ("assignee_id", &f.dev.id.to_string()),
            ("priority_id", &f.low_priority.id.to_string()),
            ("custom_fields", &public_cf.to_string()),
        ])
        .await
        .assert_created()
        .json();

    assert_eq!(public_res["routed_to"], "inbox");
    let pub_issue_id = public_res["issue"]["id"].as_u64().unwrap();
    let pub_issue = Issue::find_or_fail(pub_issue_id).await?;
    assert_eq!(pub_issue.project_id, f.project.id);
    assert_eq!(pub_issue.sprint_id, None);
    assert_eq!(pub_issue.reporter_id, f.owner.id);
    // Injected assignee_id ignored; hidden default priority_id preserved
    assert_eq!(pub_issue.assignee_id, None);
    assert_eq!(pub_issue.priority_id, f.high_priority.id);
    assert_eq!(pub_issue.custom_fields[&cf_env_key], json!("Staging"));
    assert_eq!(pub_issue.custom_fields[&cf_ref_key], json!("EXT-900"));
    assert!(
        pub_issue
            .description_text
            .as_deref()
            .unwrap_or("")
            .contains("External Alice")
    );

    let cf_row = IssueCustomFieldValue::first_where(
        IssueCustomFieldValue::issue_id.eq(pub_issue_id)
            & IssueCustomFieldValue::custom_field_id.eq(f.cf_ticket_ref.id),
    )
    .await?
    .expect("custom field value synced");
    assert_eq!(cf_row.value_text.as_deref(), Some("EXT-900"));

    let pub_atts = AttachmentModel::query()
        .filter(AttachmentModel::issue_id.eq(pub_issue_id))
        .get()
        .await?;
    assert_eq!(pub_atts.len(), 1);
    assert_eq!(pub_atts[0].filename, "screenshot.png");

    let pub_sub_id = public_res["submission_id"].as_u64().unwrap();
    let pub_sub = FormSubmission::find_or_fail(pub_sub_id).await?;
    assert_eq!(pub_sub.channel, FormChannel::Public);
    assert_eq!(pub_sub.submitted_by, None);
    assert_eq!(pub_sub.submitter_name.as_deref(), Some("External Alice"));
    assert_eq!(pub_sub.submitter_email.as_deref(), Some("alice@customer.example"));
    assert_eq!(pub_sub.routed_to, FormSubmissionRoute::Inbox);

    // Alias check: submitter_name / submitter_email also accepted when reporter_name / reporter_email configured
    let alias_res = app
        .post(format!("/intake/{token}"))
        .json(json!({
            "summary": "Public Alias Check",
            "submitter_name": "External Bob",
            "submitter_email": "bob@customer.example",
            "custom_fields": {
                cf_env_key.clone(): "Production",
                cf_ref_key.clone(): "EXT-901"
            }
        }))
        .await
        .assert_created()
        .json();
    let alias_sub = FormSubmission::find_or_fail(alias_res["submission_id"].as_u64().unwrap()).await?;
    assert_eq!(alias_sub.submitter_name.as_deref(), Some("External Bob"));
    assert_eq!(alias_sub.submitter_email.as_deref(), Some("bob@customer.example"));

    // =========================================================================
    // 3. Disabled Toggles & Attachment Rejection
    // =========================================================================
    // Disable attachments -> uploading attachment returns 422
    app.patch(format!("/projects/{}/forms/{}", f.project.id, form_id))
        .acting_as(&f.owner)
        .json(json!({ "allow_attachments": false }))
        .await
        .assert_ok();
    app.post(format!("/intake/{token}"))
        .header("Accept", "application/json")
        .attach("attachments[]", Attachment::from_data(b"nope".as_slice(), "nope.txt"))
        .form([
            ("summary", "Disallowed Attachment"),
            ("custom_fields", &public_cf.to_string()),
        ])
        .await
        .assert_unprocessable();

    // Disable public_enabled -> 403 on BOTH GET and POST (even with invalid/empty payload!)
    app.patch(format!("/projects/{}/forms/{}", f.project.id, form_id))
        .acting_as(&f.owner)
        .json(json!({ "public_enabled": false }))
        .await
        .assert_ok();
    app.get(format!("/intake/{token}")).await.assert_forbidden();
    app.post(format!("/intake/{token}"))
        .json(json!({}))
        .await
        .assert_forbidden();

    // Disable internal_enabled -> 403 on BOTH GET and POST (even with empty payload!)
    app.patch(format!("/projects/{}/forms/{}", f.project.id, form_id))
        .acting_as(&f.owner)
        .json(json!({ "internal_enabled": false }))
        .await
        .assert_ok();
    app.get(format!("/projects/{}/forms/{}/submit", f.project.id, form_id))
        .acting_as(&f.dev)
        .await
        .assert_forbidden();
    app.post(format!("/projects/{}/forms/{}/submit", f.project.id, form_id))
        .acting_as(&f.dev)
        .json(json!({}))
        .await
        .assert_forbidden();

    // Deactivate form (is_active = false) -> 404 on BOTH internal and public GET/POST
    app.patch(format!("/projects/{}/forms/{}", f.project.id, form_id))
        .acting_as(&f.owner)
        .json(json!({ "is_active": false, "public_enabled": true, "internal_enabled": true }))
        .await
        .assert_ok();
    app.get(format!("/intake/{token}")).await.assert_not_found();
    app.post(format!("/intake/{token}"))
        .json(json!({}))
        .await
        .assert_not_found();
    app.get(format!("/projects/{}/forms/{}/submit", f.project.id, form_id))
        .acting_as(&f.dev)
        .await
        .assert_not_found();

    // Invalid token -> 404
    app.get("/intake/nonexistent-token-999").await.assert_not_found();
    app.post("/intake/nonexistent-token-999")
        .json(json!({}))
        .await
        .assert_not_found();

    Ok(())
}
