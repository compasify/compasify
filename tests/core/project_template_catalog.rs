use std::collections::{HashMap, HashSet};

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::projects::from_template::{CreateProjectFromTemplateParams, create_project_from_template};
use app::models::{
    AutomationRule, Board, BoardType, CustomField, DefaultAssignee, Issue, IssueType, Organization, Project,
    ProjectAccessLevel, ProjectTemplate, Sprint, SprintState, StatusCategory, User,
};
use app::support::project_blueprints::{self, BlueprintCategory, ProjectTemplateBlueprint, with_board_model};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const ALLOWED_VIEWS: [&str; 8] = [
    "backlog",
    "board",
    "issues",
    "releases",
    "components",
    "reports",
    "docs",
    "designs",
];
const ALLOWED_TRIGGERS: [&str; 4] = [
    "issue_created",
    "issue_transitioned",
    "field_value_changed",
    "comment_added",
];
const ALLOWED_ACTIONS: [&str; 5] = [
    "add_comment",
    "edit_issue",
    "assign",
    "create_subtasks",
    "transition_issue",
];
const PRIORITY_SLUGS: [&str; 5] = ["highest", "high", "medium", "low", "lowest"];

fn collect_strings(value: &Value, key: &str, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                if k == key
                    && let Some(s) = v.as_str()
                {
                    out.push(s.to_owned());
                }
                collect_strings(v, key, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|v| collect_strings(v, key, out)),
        _ => {}
    }
}

fn collect_objects<'a>(value: &'a Value, key: &str, out: &mut Vec<&'a serde_json::Map<String, Value>>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                if k == key
                    && let Some(obj) = v.as_object()
                {
                    out.push(obj);
                }
                collect_objects(v, key, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|v| collect_objects(v, key, out)),
        _ => {}
    }
}

fn assert_blueprint_is_internally_valid(bp: &ProjectTemplateBlueprint) {
    let key = &bp.key;
    let status_slugs: HashSet<&str> = bp.workflow.statuses.iter().map(|s| s.slug.as_str()).collect();
    assert_eq!(
        status_slugs.len(),
        bp.workflow.statuses.len(),
        "{key}: duplicate status slugs"
    );
    assert_eq!(
        bp.workflow.statuses.iter().filter(|s| s.is_initial).count(),
        1,
        "{key}: exactly one initial status"
    );
    assert!(
        bp.workflow.statuses.iter().any(|s| s.category == StatusCategory::Done),
        "{key}: needs a done status"
    );

    for col in &bp.board.columns {
        for slug in &col.status_slugs {
            assert!(
                status_slugs.contains(slug.as_str()),
                "{key}: column {} uses unknown {slug}",
                col.name
            );
        }
    }
    for tr in &bp.workflow.transitions {
        assert!(
            status_slugs.contains(tr.to_slug.as_str()),
            "{key}: transition to unknown {}",
            tr.to_slug
        );
    }
    for view in &bp.enabled_views {
        assert!(ALLOWED_VIEWS.contains(&view.as_str()), "{key}: unsupported view {view}");
    }

    let types: HashMap<&str, _> = bp.issue_types.iter().map(|t| (t.slug.as_str(), t)).collect();
    assert_eq!(types.len(), bp.issue_types.len(), "{key}: duplicate issue type slugs");
    assert!(
        bp.issue_types.iter().any(|t| t.hierarchy_level == 1 && !t.is_subtask),
        "{key}: needs a standard issue type"
    );
    let has_subtask_type = bp.issue_types.iter().any(|t| t.is_subtask);

    let field_keys: HashSet<&str> = bp.custom_fields.iter().map(|f| f.field_key.as_str()).collect();
    assert_eq!(
        field_keys.len(),
        bp.custom_fields.len(),
        "{key}: duplicate custom field keys"
    );

    for (idx, issue) in bp.sample_data.issues.iter().enumerate() {
        let issue_type = types
            .get(issue.issue_type_slug.as_str())
            .unwrap_or_else(|| panic!("{key}: sample {idx} uses unknown type {}", issue.issue_type_slug));
        assert!(
            status_slugs.contains(issue.status_slug.as_str()),
            "{key}: sample {idx} uses unknown status {}",
            issue.status_slug
        );
        assert!(
            PRIORITY_SLUGS.contains(&issue.priority_slug.as_str()),
            "{key}: sample {idx} priority"
        );
        if let Some(epic) = issue.epic_index {
            assert!(epic < idx, "{key}: sample {idx} epic must come first");
            let epic_type = types[bp.sample_data.issues[epic].issue_type_slug.as_str()];
            assert!(
                epic_type.hierarchy_level >= 2,
                "{key}: sample {idx} epic is not epic-level"
            );
            assert_eq!(
                issue_type.hierarchy_level, 1,
                "{key}: sample {idx} only standard types join epics"
            );
        }
        if let Some(parent) = issue.parent_index {
            assert!(parent < idx, "{key}: sample {idx} parent must come first");
            assert!(
                issue_type.is_subtask,
                "{key}: sample {idx} with parent must be a sub-task"
            );
            let parent_type = types[bp.sample_data.issues[parent].issue_type_slug.as_str()];
            assert!(
                !parent_type.is_subtask,
                "{key}: sample {idx} parent cannot be a sub-task"
            );
        } else {
            assert!(!issue_type.is_subtask, "{key}: sub-task sample {idx} needs a parent");
        }
        if let Some(sprint) = issue.sprint_index {
            assert!(sprint < bp.sample_data.sprints.len(), "{key}: sample {idx} sprint");
        }
    }

    for preset in &bp.automation_presets {
        let name = &preset.name;
        assert!(
            ALLOWED_TRIGGERS.contains(&preset.trigger_type.as_str()),
            "{key}/{name}: unsupported trigger"
        );
        let both = json!([preset.trigger_config, preset.rule_tree]);

        let mut slugs = Vec::new();
        collect_strings(&both, "to_status_slug", &mut slugs);
        collect_strings(&both, "status_slug", &mut slugs);
        for slug in slugs {
            assert!(
                status_slugs.contains(slug.as_str()),
                "{key}/{name}: unknown status {slug}"
            );
        }
        if preset.trigger_type == "issue_transitioned" {
            assert!(
                preset.trigger_config.get("to_status_slug").is_some(),
                "{key}/{name}: transition triggers need a target status"
            );
        }

        let mut fields = Vec::new();
        collect_strings(&both, "field_key", &mut fields);
        for field in &fields {
            assert!(
                field_keys.contains(field.as_str()),
                "{key}/{name}: unknown field {field}"
            );
        }
        let mut cf_maps = Vec::new();
        collect_objects(&both, "custom_fields", &mut cf_maps);
        for map in cf_maps {
            for field in map.keys() {
                assert!(
                    field_keys.contains(field.as_str()),
                    "{key}/{name}: unknown field {field}"
                );
            }
        }

        let actions = preset.rule_tree["actions"].as_array().expect("actions array");
        assert!(!actions.is_empty(), "{key}/{name}: needs at least one action");
        for action in actions {
            let kind = action["type"].as_str().unwrap_or_default();
            assert!(
                ALLOWED_ACTIONS.contains(&kind),
                "{key}/{name}: unsupported action {kind}"
            );
            if kind == "create_subtasks" {
                assert!(
                    has_subtask_type,
                    "{key}/{name}: creates sub-tasks without a sub-task type"
                );
            }
        }

        for cond in preset.rule_tree["conditions"].as_array().into_iter().flatten() {
            if cond["field"] == "issue_type" {
                let wanted = cond["value"].as_str().unwrap_or_default();
                assert!(
                    bp.issue_types.iter().any(|t| t.name == wanted),
                    "{key}/{name}: condition on unknown type {wanted}"
                );
            }
        }
    }

    if bp.key == "blank" {
        assert_eq!(bp.category, BlueprintCategory::Custom);
    } else {
        assert_ne!(
            bp.category,
            BlueprintCategory::Custom,
            "{key}: built-ins need a real category"
        );
    }
    assert!(
        !bp.extra_categories.contains(&bp.category),
        "{key}: extra repeats primary category"
    );
}

#[test]
fn every_builtin_blueprint_is_internally_valid() {
    let blueprints = project_blueprints::all_builtin_blueprints();
    let keys: HashSet<&str> = blueprints.iter().map(|bp| bp.key.as_str()).collect();
    assert_eq!(keys.len(), blueprints.len(), "duplicate blueprint keys");
    for bp in &blueprints {
        assert_blueprint_is_internally_valid(bp);
    }
}

#[test]
fn shared_slugs_mean_the_same_thing_in_every_blueprint() {
    // Statuses, issue types, and custom fields are organization-wide and reused by slug, so the first
    // template applied would silently win any disagreement.
    let mut statuses: HashMap<String, StatusCategory> = HashMap::from([
        ("to-do".to_owned(), StatusCategory::ToDo),
        ("in-progress".to_owned(), StatusCategory::InProgress),
        ("done".to_owned(), StatusCategory::Done),
    ]);
    let mut types: HashMap<String, (i32, bool)> = HashMap::from([
        ("epic".to_owned(), (2, false)),
        ("story".to_owned(), (1, false)),
        ("task".to_owned(), (1, false)),
        ("bug".to_owned(), (1, false)),
        ("sub-task".to_owned(), (0, true)),
    ]);
    let mut fields: HashMap<String, Value> = HashMap::new();

    for bp in project_blueprints::all_builtin_blueprints() {
        for st in &bp.workflow.statuses {
            let known = *statuses.entry(st.slug.clone()).or_insert(st.category);
            assert_eq!(known, st.category, "{}: status {} changes category", bp.key, st.slug);
        }
        for it in &bp.issue_types {
            let shape = (it.hierarchy_level, it.is_subtask);
            let known = *types.entry(it.slug.clone()).or_insert(shape);
            assert_eq!(known, shape, "{}: issue type {} changes hierarchy", bp.key, it.slug);
        }
        for cf in &bp.custom_fields {
            let shape = json!({ "type": cf.field_type, "options": cf.options });
            let known = fields.entry(cf.field_key.clone()).or_insert_with(|| shape.clone());
            assert_eq!(
                *known, shape,
                "{}: field {} changes type or options",
                bp.key, cf.field_key
            );
        }
    }
}

#[test]
fn catalog_covers_jira_style_categories_and_reads_legacy_slugs() {
    let blueprints = project_blueprints::all_builtin_blueprints();
    for category in BlueprintCategory::ALL {
        if category == BlueprintCategory::Custom {
            continue;
        }
        assert!(
            blueprints
                .iter()
                .any(|bp| bp.category == category || bp.extra_categories.contains(&category)),
            "no template listed under {}",
            category.as_str()
        );
        assert_eq!(BlueprintCategory::from_slug(category.as_str()), category);
    }

    assert_eq!(
        BlueprintCategory::from_slug("product_design"),
        BlueprintCategory::ProductManagement
    );
    assert_eq!(BlueprintCategory::from_slug("it_ops"), BlueprintCategory::It);
    assert_eq!(
        BlueprintCategory::from_slug("marketing_hr"),
        BlueprintCategory::Marketing
    );
    assert_eq!(BlueprintCategory::from_slug("nonsense"), BlueprintCategory::Custom);

    let mut stored = serde_json::to_value(project_blueprints::find_builtin("software_kanban").unwrap()).unwrap();
    stored["category"] = json!("it_ops");
    stored.as_object_mut().unwrap().remove("extra_categories");
    let restored: ProjectTemplateBlueprint = serde_json::from_value(stored).expect("legacy blueprint json");
    assert_eq!(restored.category, BlueprintCategory::It);
    assert!(restored.extra_categories.is_empty());
}

async fn create_from(org: &Organization, owner: &User, key: &str, blueprint_key: &str) -> laravel::Result<Project> {
    create_project_from_template(CreateProjectFromTemplateParams {
        organization: org,
        creator: owner,
        key,
        name: key,
        description: None,
        blueprint_key,
        template_override: None,
        access_level: ProjectAccessLevel::Open,
        lead_id: Some(owner.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
        seed_sample_data: true,
    })
    .await
}

async fn type_id(org: &Organization, slug: &str) -> laravel::Result<u64> {
    Ok(
        IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq(slug))
            .await?
            .expect("issue type")
            .id,
    )
}

#[laravel::test]
async fn template_projects_only_offer_their_own_issue_types(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Scoped Types Org", None).await?;

    let sales = create_from(&org, &owner, "SALES", "sales_pipeline").await?;
    let scrum = create_from(&org, &owner, "SCRUM", "software_scrum").await?;

    let lead = type_id(&org, "lead").await?;
    let customer = type_id(&org, "customer").await?;
    let task = type_id(&org, "task").await?;

    let mut sales_types = sales.scoped_issue_type_ids().expect("sales project is scoped");
    sales_types.sort_unstable();
    let mut expected = vec![lead, customer];
    expected.sort_unstable();
    assert_eq!(sales_types, expected);
    assert!(
        !scrum.allows_issue_type(lead),
        "sales types must not leak into software projects"
    );
    assert!(scrum.allows_issue_type(task));

    let offered: Vec<u64> = IssueType::for_project(&sales, &[])
        .await?
        .iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(offered.len(), 2);
    assert!(offered.contains(&lead) && offered.contains(&customer));

    app.post(format!("/projects/{}/issues", sales.id))
        .acting_as(&owner)
        .json(json!({ "issue_type_id": task, "summary": "Wrong type" }))
        .await
        .assert_unprocessable();
    app.post(format!("/projects/{}/issues", sales.id))
        .acting_as(&owner)
        .json(json!({ "issue_type_id": lead, "summary": "Contoso expansion" }))
        .await
        .assert_created();
    app.post(format!("/projects/{}/issues", scrum.id))
        .acting_as(&owner)
        .json(json!({ "issue_type_id": lead, "summary": "Lead in a software project" }))
        .await
        .assert_unprocessable();

    app.get(format!("/projects/{}/issues", sales.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("issueTypes", 2);

    // Admins widen the scope from project settings; an empty list is rejected.
    app.patch(format!("/projects/{}/settings", sales.id))
        .acting_as(&owner)
        .json(json!({ "issue_type_ids": [] }))
        .await
        .assert_unprocessable();
    app.patch(format!("/projects/{}/settings", sales.id))
        .acting_as(&owner)
        .json(json!({ "issue_type_ids": [lead, customer, task] }))
        .await
        .assert_redirect();
    let sales = Project::find_or_fail(sales.id).await?;
    assert!(sales.allows_issue_type(task));
    app.post(format!("/projects/{}/issues", sales.id))
        .acting_as(&owner)
        .json(json!({ "issue_type_id": task, "summary": "Prepare pricing sheet" }))
        .await
        .assert_created();

    // Clearing the scope makes every organization type available again.
    app.patch(format!("/projects/{}/settings", sales.id))
        .acting_as(&owner)
        .json(json!({ "issue_type_ids": null }))
        .await
        .assert_redirect();
    let sales = Project::find_or_fail(sales.id).await?;
    assert!(sales.scoped_issue_type_ids().is_none());
    assert!(sales.allows_issue_type(type_id(&org, "bug").await?));

    Ok(())
}

#[laravel::test]
async fn moving_an_issue_requires_a_type_the_target_project_offers(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Move Scope Org", None).await?;
    let scrum = create_from(&org, &owner, "DEV", "software_scrum").await?;
    let sales = create_from(&org, &owner, "DEAL", "sales_pipeline").await?;

    // The sample story has a sub-task, which blocks every move, so use a story without one.
    let created = app
        .post(format!("/projects/{}/issues", scrum.id))
        .acting_as(&owner)
        .json(json!({ "issue_type_id": type_id(&org, "story").await?, "summary": "Movable story" }))
        .await
        .assert_created()
        .json();
    let story = Issue::find_or_fail(created["id"].as_u64().unwrap()).await?;

    let type_refused = "Choose an issue type that is available in the target project.";
    let blocked = app::actions::issues::move_issue::move_issue(story.clone(), sales.clone(), None, &owner).await;
    assert_eq!(blocked.unwrap_err().to_string(), type_refused);

    let lead = type_id(&org, "lead").await?;
    // A valid type alone cannot carry a Scrum status into the Sales pipeline.
    let incompatible =
        app::actions::issues::move_issue::move_issue(story.clone(), sales.clone(), Some(lead), &owner).await;
    let incompatible = incompatible.unwrap_err();
    assert_eq!(incompatible.status().as_u16(), 422);
    assert!(
        incompatible
            .to_string()
            .starts_with("No ungated workflow path to this status."),
        "refused for its status, not for another reason: {incompatible}"
    );
    assert_eq!(Issue::find_or_fail(story.id).await?.project_id, scrum.id);
    app.patch(format!("/projects/{}/settings", sales.id))
        .acting_as(&owner)
        .json(json!({"workflow_scheme_id":scrum.workflow_scheme_id}))
        .await
        .assert_redirect();
    let sales = Project::find_or_fail(sales.id).await?;
    assert_eq!(sales.workflow_scheme_id, scrum.workflow_scheme_id);
    let blocked = app::actions::issues::move_issue::move_issue(story.clone(), sales.clone(), None, &owner).await;
    assert_eq!(blocked.unwrap_err().to_string(), type_refused);
    let moved = app::actions::issues::move_issue::move_issue(story, sales.clone(), Some(lead), &owner).await?;
    assert_eq!(moved.project_id, sales.id);
    assert_eq!(moved.issue_type_id, lead);

    Ok(())
}

#[laravel::test]
async fn catalog_automation_resolves_status_and_field_symbols(_app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Automation Symbols Org", None).await?;
    let project = create_from(&org, &owner, "DEVR", "dev_requests").await?;

    let urgency =
        CustomField::first_where(CustomField::organization_id.eq(org.id) & CustomField::field_key.eq("urgency"))
            .await?
            .expect("urgency field");
    let rule = AutomationRule::first_where(AutomationRule::project_id.eq(project.id))
        .await?
        .expect("escalation rule");
    let serialized = rule.rule_tree.to_string();
    assert!(
        serialized.contains(&format!("\"cf_{}\"", urgency.id)),
        "custom_fields keys map to cf ids"
    );
    assert!(!serialized.contains("\"urgency\""), "field keys are not left behind");

    let finance = create_from(&org, &owner, "FIN", "finance_service").await?;
    let amount =
        CustomField::first_where(CustomField::organization_id.eq(org.id) & CustomField::field_key.eq("amount"))
            .await?
            .expect("amount field");
    let rule = AutomationRule::first_where(AutomationRule::project_id.eq(finance.id))
        .await?
        .expect("amount rule");
    assert_eq!(
        rule.rule_tree["conditions"][0]["field"],
        json!(format!("cf_{}", amount.id))
    );

    let approvals = create_from(&org, &owner, "APRV", "project_approvals").await?;
    let rule = AutomationRule::first_where(AutomationRule::project_id.eq(approvals.id))
        .await?
        .expect("approval rule");
    assert!(
        rule.trigger_config
            .get("to_status_id")
            .and_then(Value::as_u64)
            .is_some()
    );

    Ok(())
}

fn builtin(key: &str) -> ProjectTemplateBlueprint {
    project_blueprints::find_builtin(key).unwrap_or_else(|| panic!("missing builtin {key}"))
}

fn category_of(bp: &ProjectTemplateBlueprint, status_slug: &str) -> StatusCategory {
    bp.workflow
        .statuses
        .iter()
        .find(|s| s.slug == status_slug)
        .unwrap_or_else(|| panic!("{}: unknown status {status_slug}", bp.key))
        .category
}

fn is_epic_level(bp: &ProjectTemplateBlueprint, type_slug: &str) -> bool {
    bp.issue_types
        .iter()
        .any(|t| t.slug == type_slug && t.hierarchy_level >= 2)
}

#[test]
fn kanban_template_converted_to_scrum_gains_backlog_reports_and_sample_sprints() {
    let original = builtin("marketing_campaign");
    assert_eq!(original.base_template, ProjectTemplate::Kanban);
    assert!(original.sample_data.sprints.is_empty());

    let scrum = with_board_model(original, ProjectTemplate::Scrum);

    assert_eq!(scrum.base_template, ProjectTemplate::Scrum);
    assert_eq!(scrum.board.board_type, BoardType::Scrum);
    assert_eq!(scrum.enabled_views, ["backlog", "board", "issues", "reports"]);

    assert_eq!(scrum.sample_data.sprints.len(), 2);
    let (first, second) = (&scrum.sample_data.sprints[0], &scrum.sample_data.sprints[1]);
    assert_eq!(first.name, "Sprint 1");
    assert_eq!(first.state, SprintState::Active);
    assert_eq!(
        first.goal.as_deref(),
        Some("Deliver the first increment of Marketing Campaign")
    );
    assert_eq!(second.name, "Sprint 2");
    assert_eq!(second.state, SprintState::Future);
    assert!(second.goal.is_none());

    let issues = &scrum.sample_data.issues;
    assert_eq!(issues[0].issue_type_slug, "epic");
    assert_eq!(issues[0].sprint_index, None, "epics stay out of sprints");
    assert_eq!(issues[1].status_slug, "legal-brand-review");
    assert_eq!(
        issues[1].sprint_index,
        Some(0),
        "in-progress work joins the active sprint"
    );
    assert_eq!(issues[2].status_slug, "ideation");
    assert_eq!(
        issues[2].sprint_index,
        Some(0),
        "sub-tasks follow their parent even when to do"
    );

    assert_blueprint_is_internally_valid(&scrum);
}

#[test]
fn every_kanban_blueprint_plans_sprints_by_status_category() {
    let mut converted = 0;
    for bp in project_blueprints::all_builtin_blueprints() {
        if bp.base_template != ProjectTemplate::Kanban {
            continue;
        }
        let key = bp.key.clone();
        let scrum = with_board_model(bp, ProjectTemplate::Scrum);
        assert_blueprint_is_internally_valid(&scrum);
        assert_eq!(scrum.board.board_type, BoardType::Scrum, "{key}");
        if scrum.enabled_views.is_empty() {
            continue;
        }
        converted += 1;
        assert_eq!(
            scrum.enabled_views.first().map(String::as_str),
            Some("backlog"),
            "{key}"
        );
        assert!(scrum.enabled_views.iter().any(|v| v == "reports"), "{key}");

        if scrum.sample_data.issues.is_empty() {
            assert!(scrum.sample_data.sprints.is_empty(), "{key}: no samples, no sprints");
            continue;
        }
        assert_eq!(scrum.sample_data.sprints.len(), 2, "{key}");
        for (idx, issue) in scrum.sample_data.issues.iter().enumerate() {
            let expected = match issue.parent_index {
                Some(parent) => scrum.sample_data.issues[parent].sprint_index,
                None if is_epic_level(&scrum, &issue.issue_type_slug) => None,
                None if category_of(&scrum, &issue.status_slug) == StatusCategory::ToDo => None,
                None => Some(0),
            };
            assert_eq!(issue.sprint_index, expected, "{key}: sample {idx} sprint");
        }
    }
    assert!(converted > 10, "expected most catalog templates to be converted");
}

#[test]
fn scrum_template_converted_to_kanban_drops_backlog_and_sprints() {
    let original = builtin("software_scrum");
    assert!(!original.sample_data.sprints.is_empty());
    assert!(original.sample_data.issues.iter().any(|i| i.sprint_index.is_some()));

    let kanban = with_board_model(original, ProjectTemplate::Kanban);

    assert_eq!(kanban.base_template, ProjectTemplate::Kanban);
    assert_eq!(kanban.board.board_type, BoardType::Kanban);
    assert!(!kanban.enabled_views.iter().any(|v| v == "backlog"));
    assert!(kanban.enabled_views.iter().any(|v| v == "board"));
    assert!(kanban.sample_data.sprints.is_empty());
    assert!(kanban.sample_data.issues.iter().all(|i| i.sprint_index.is_none()));
    assert!(!kanban.sample_data.issues.is_empty());
    assert_blueprint_is_internally_valid(&kanban);
}

#[test]
fn converting_to_the_same_board_model_keeps_the_blueprint_intact() {
    let original = serde_json::to_value(builtin("software_scrum")).unwrap();
    let same = with_board_model(builtin("software_scrum"), ProjectTemplate::Scrum);
    assert_eq!(serde_json::to_value(&same).unwrap(), original);
    assert_eq!(same.sample_data.sprints.len(), 2);

    let kanban = serde_json::to_value(builtin("software_kanban")).unwrap();
    let same = with_board_model(builtin("software_kanban"), ProjectTemplate::Kanban);
    assert_eq!(serde_json::to_value(&same).unwrap(), kanban);
}

#[test]
fn blank_blueprint_without_samples_only_adjusts_views_when_switching_models() {
    let blank = builtin("blank");
    assert!(blank.sample_data.issues.is_empty());

    let scrum = with_board_model(blank, ProjectTemplate::Scrum);
    assert_eq!(
        scrum.enabled_views,
        ["backlog", "board", "issues", "releases", "components", "reports"]
    );
    assert!(scrum.sample_data.sprints.is_empty());
    assert_eq!(scrum.board.board_type, BoardType::Scrum);

    let kanban = with_board_model(scrum, ProjectTemplate::Kanban);
    assert_eq!(
        kanban.enabled_views,
        ["board", "issues", "releases", "components", "reports"]
    );
}
async fn sprints_of(project: &Project) -> laravel::Result<Vec<Sprint>> {
    Sprint::query()
        .filter(Sprint::project_id.eq(project.id))
        .order_by(Sprint::position.asc())
        .get()
        .await
}

async fn project_by_key(org: &Organization, key: &str) -> laravel::Result<Project> {
    Ok(
        Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq(key))
            .await?
            .expect("project created"),
    )
}

#[laravel::test]
async fn creating_a_kanban_template_project_as_scrum_gets_a_backlog_and_active_sprint(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Scrum Marketing Org", None).await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({
            "key": "MKT",
            "name": "Marketing as Scrum",
            "blueprint_key": "marketing_campaign",
            "board_type": "scrum",
            "access_level": "open",
            "seed_sample_data": true
        }))
        .await
        .assert_redirect();

    let project = project_by_key(&org, "MKT").await?;
    assert_eq!(project.blueprint_key.as_deref(), Some("marketing_campaign"));
    assert_eq!(project.template, ProjectTemplate::Scrum);
    assert!(project.enabled_views.as_array().unwrap().iter().any(|v| v == "backlog"));

    let board = Board::first_where(Board::project_id.eq(project.id))
        .await?
        .expect("board");
    assert_eq!(board.board_type, BoardType::Scrum);

    let sprints = sprints_of(&project).await?;
    assert_eq!(sprints.len(), 2);
    let active = sprints
        .iter()
        .find(|s| s.state == SprintState::Active)
        .expect("active sprint");
    assert!(Issue::query().filter(Issue::sprint_id.eq(active.id)).count().await? >= 2);

    app.get(format!("/projects/{}/backlog", project.id))
        .acting_as(&owner)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn creating_a_scrum_template_project_as_kanban_has_no_sprints(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Kanban Software Org", None).await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({
            "key": "KAN",
            "name": "Software as Kanban",
            "blueprint_key": "software_scrum",
            "board_type": "kanban",
            "access_level": "open",
            "seed_sample_data": true
        }))
        .await
        .assert_redirect();

    let project = project_by_key(&org, "KAN").await?;
    assert_eq!(project.template, ProjectTemplate::Kanban);
    assert!(!project.enabled_views.as_array().unwrap().iter().any(|v| v == "backlog"));
    let board = Board::first_where(Board::project_id.eq(project.id))
        .await?
        .expect("board");
    assert_eq!(board.board_type, BoardType::Kanban);
    assert!(sprints_of(&project).await?.is_empty());
    assert!(Issue::query().filter(Issue::project_id.eq(project.id)).count().await? > 0);
    assert_eq!(
        Issue::query()
            .filter(Issue::project_id.eq(project.id) & Issue::sprint_id.is_not_null())
            .count()
            .await?,
        0
    );

    Ok(())
}

#[laravel::test]
async fn legacy_template_field_does_not_change_a_non_blank_template_model(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Legacy Template Org", None).await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({
            "key": "LEG",
            "name": "Legacy payload",
            "template": "scrum",
            "blueprint_key": "marketing_campaign",
            "access_level": "open",
            "seed_sample_data": true
        }))
        .await
        .assert_redirect();

    let project = project_by_key(&org, "LEG").await?;
    assert_eq!(project.template, ProjectTemplate::Kanban);
    let board = Board::first_where(Board::project_id.eq(project.id))
        .await?
        .expect("board");
    assert_eq!(board.board_type, BoardType::Kanban);
    assert!(sprints_of(&project).await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn blank_template_still_follows_the_legacy_template_field(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Blank Legacy Org", None).await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({
            "key": "BLK",
            "name": "Blank kanban",
            "template": "kanban",
            "blueprint_key": "blank",
            "access_level": "open"
        }))
        .await
        .assert_redirect();

    let project = project_by_key(&org, "BLK").await?;
    assert_eq!(project.template, ProjectTemplate::Kanban);
    let board = Board::first_where(Board::project_id.eq(project.id))
        .await?
        .expect("board");
    assert_eq!(board.board_type, BoardType::Kanban);

    Ok(())
}

#[laravel::test]
async fn every_builtin_blueprint_materializes_as_scrum_and_as_kanban(_app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Board Model Gallery Org", None).await?;

    for (idx, bp) in project_blueprints::all_builtin_blueprints().iter().enumerate() {
        for (prefix, model, board_type) in [
            ("S", ProjectTemplate::Scrum, BoardType::Scrum),
            ("K", ProjectTemplate::Kanban, BoardType::Kanban),
        ] {
            let key = format!("{prefix}{idx}");
            let project = create_project_from_template(CreateProjectFromTemplateParams {
                organization: &org,
                creator: &owner,
                key: &key,
                name: &key,
                description: None,
                blueprint_key: &bp.key,
                template_override: Some(model),
                access_level: ProjectAccessLevel::Open,
                lead_id: Some(owner.id),
                default_assignee: DefaultAssignee::Unassigned,
                avatar_color: None,
                permission_scheme_id: None,
                category_id: None,
                notification_scheme_id: None,
                seed_sample_data: true,
            })
            .await
            .unwrap_or_else(|e| panic!("{} as {model:?}: {e:?}", bp.key));

            assert_eq!(project.template, model, "{}", bp.key);
            let board = Board::first_where(Board::project_id.eq(project.id))
                .await?
                .expect("board");
            assert_eq!(board.board_type, board_type, "{}", bp.key);

            let sprints = sprints_of(&project).await?;
            if model == ProjectTemplate::Kanban {
                assert!(sprints.is_empty(), "{}: kanban has no sprints", bp.key);
            } else if !bp.sample_data.issues.is_empty() {
                assert!(
                    sprints.iter().any(|s| s.state == SprintState::Active),
                    "{}: scrum samples include an active sprint",
                    bp.key
                );
            }
        }
    }

    Ok(())
}
