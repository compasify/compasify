use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{
    BoardType, CustomFieldType, OrganizationProjectTemplate, ProjectTemplate, SprintState, StatusCategory,
};

mod catalog;

use catalog::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlueprintCategory {
    Software,
    ServiceManagement,
    WorkManagement,
    #[serde(alias = "product_design")]
    ProductManagement,
    #[serde(alias = "marketing_hr")]
    Marketing,
    HumanResources,
    Finance,
    Design,
    Operations,
    Legal,
    Sales,
    #[serde(alias = "it_ops")]
    It,
    Facilities,
    Nonprofit,
    Personal,
    Custom,
}

impl BlueprintCategory {
    pub const ALL: [Self; 16] = [
        Self::Software,
        Self::ServiceManagement,
        Self::WorkManagement,
        Self::ProductManagement,
        Self::Marketing,
        Self::HumanResources,
        Self::Finance,
        Self::Design,
        Self::Operations,
        Self::Legal,
        Self::Sales,
        Self::It,
        Self::Facilities,
        Self::Nonprofit,
        Self::Personal,
        Self::Custom,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Software => "software",
            Self::ServiceManagement => "service_management",
            Self::WorkManagement => "work_management",
            Self::ProductManagement => "product_management",
            Self::Marketing => "marketing",
            Self::HumanResources => "human_resources",
            Self::Finance => "finance",
            Self::Design => "design",
            Self::Operations => "operations",
            Self::Legal => "legal",
            Self::Sales => "sales",
            Self::It => "it",
            Self::Facilities => "facilities",
            Self::Nonprofit => "nonprofit",
            Self::Personal => "personal",
            Self::Custom => "custom",
        }
    }

    /// Also accepts the slugs used before the catalog was split into Jira-style categories.
    pub fn from_slug(s: &str) -> Self {
        match s.trim() {
            "product_design" => Self::ProductManagement,
            "it_ops" => Self::It,
            "marketing_hr" => Self::Marketing,
            slug => Self::ALL
                .into_iter()
                .find(|c| c.as_str() == slug)
                .unwrap_or(Self::Custom),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlueprintIssueType {
    pub name: String,
    pub slug: String,
    pub icon: String,
    pub color: String,
    pub hierarchy_level: i32,
    pub is_subtask: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlueprintWorkflowStatus {
    pub name: String,
    pub slug: String,
    pub category: StatusCategory,
    pub pos_x: i32,
    pub pos_y: i32,
    pub is_initial: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlueprintWorkflowTransition {
    pub from_slug: Option<String>,
    pub to_slug: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default = "empty_json_array")]
    pub transition_fields: Value,
    #[serde(default = "empty_json_array")]
    pub conditions: Value,
    #[serde(default = "empty_json_array")]
    pub validators: Value,
    #[serde(default = "empty_json_array")]
    pub post_functions: Value,
    #[serde(default)]
    pub field_screen_id: Option<u64>,
}

fn empty_json_array() -> Value {
    json!([])
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlueprintWorkflow {
    pub name: String,
    pub statuses: Vec<BlueprintWorkflowStatus>,
    pub transitions: Vec<BlueprintWorkflowTransition>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlueprintBoardColumn {
    pub name: String,
    pub status_slugs: Vec<String>,
    pub min_wip: Option<i32>,
    pub max_wip: Option<i32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlueprintBoardQuickFilter {
    pub name: String,
    pub jql: Option<String>,
    pub filter_spec: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlueprintBoard {
    pub board_type: BoardType,
    pub columns: Vec<BlueprintBoardColumn>,
    pub quick_filters: Vec<BlueprintBoardQuickFilter>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlueprintCustomField {
    pub name: String,
    pub field_key: String,
    pub field_type: CustomFieldType,
    pub options: Value,
    pub is_required: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlueprintAutomationPreset {
    pub name: String,
    pub description: String,
    pub trigger_type: String,
    pub trigger_config: Value,
    pub rule_tree: Value,
    pub is_enabled: bool,
}

pub fn transferable_automation_tree(tree: &Value) -> bool {
    fn has_only_local_actions(node: &Value) -> bool {
        node.is_object()
            && node.get("actions").is_none_or(|actions| {
                actions.as_array().is_some_and(|actions| {
                    actions.iter().all(|action| {
                        matches!(
                            action.get("type").and_then(Value::as_str),
                            Some("edit_issue" | "transition_issue" | "assign" | "create_subtasks" | "add_comment")
                        )
                    })
                })
            })
    }

    has_only_local_actions(tree)
        && tree.get("branches").is_none_or(|branches| {
            branches
                .as_array()
                .is_some_and(|branches| branches.iter().all(has_only_local_actions))
        })
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlueprintSampleSprint {
    pub name: String,
    pub goal: Option<String>,
    pub state: SprintState,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlueprintSampleIssue {
    pub summary: String,
    pub issue_type_slug: String,
    pub status_slug: String,
    pub priority_slug: String,
    pub story_points: Option<f64>,
    pub sprint_index: Option<usize>,
    pub parent_index: Option<usize>,
    pub epic_index: Option<usize>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BlueprintSampleData {
    pub sprints: Vec<BlueprintSampleSprint>,
    pub issues: Vec<BlueprintSampleIssue>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProjectTemplateBlueprint {
    pub key: String,
    pub category: BlueprintCategory,
    #[serde(default)]
    pub extra_categories: Vec<BlueprintCategory>,
    pub name_key: String,
    pub description_key: String,
    pub display_name: String,
    pub display_description: String,
    pub icon: String,
    pub color: String,
    pub base_template: ProjectTemplate,
    pub enabled_views: Vec<String>,
    pub issue_types: Vec<BlueprintIssueType>,
    pub workflow: BlueprintWorkflow,
    pub board: BlueprintBoard,
    pub custom_fields: Vec<BlueprintCustomField>,
    pub automation_presets: Vec<BlueprintAutomationPreset>,
    pub sample_data: BlueprintSampleData,
}

#[derive(Clone, Debug, Serialize)]
pub struct BlueprintIssueTypeDto {
    pub name: String,
    pub slug: String,
    pub icon: String,
    pub color: String,
    pub hierarchy_level: i32,
    pub is_subtask: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct BlueprintWorkflowStatusDto {
    pub name: String,
    pub slug: String,
    pub category: StatusCategory,
    pub is_initial: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct BlueprintWorkflowDto {
    pub name: String,
    pub statuses: Vec<BlueprintWorkflowStatusDto>,
    pub transitions_count: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct BlueprintBoardColumnDto {
    pub name: String,
    pub status_slugs: Vec<String>,
    pub min_wip: Option<i32>,
    pub max_wip: Option<i32>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BlueprintBoardDto {
    pub board_type: BoardType,
    pub columns: Vec<BlueprintBoardColumnDto>,
    pub quick_filters: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BlueprintCustomFieldDto {
    pub name: String,
    pub field_key: String,
    pub field_type: CustomFieldType,
    pub is_required: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct BlueprintAutomationPresetDto {
    pub name: String,
    pub description: String,
    pub trigger_type: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProjectTemplateBlueprintDto {
    pub key: String,
    pub category: BlueprintCategory,
    pub extra_categories: Vec<BlueprintCategory>,
    pub is_custom: bool,
    pub custom_template_id: Option<u64>,
    pub name_key: String,
    pub description_key: String,
    pub display_name: String,
    pub display_description: String,
    pub icon: String,
    pub color: String,
    pub base_template: ProjectTemplate,
    pub enabled_views: Vec<String>,
    pub issue_types: Vec<BlueprintIssueTypeDto>,
    pub workflow: BlueprintWorkflowDto,
    pub board: BlueprintBoardDto,
    pub custom_fields: Vec<BlueprintCustomFieldDto>,
    pub automation_presets: Vec<BlueprintAutomationPresetDto>,
    pub sample_issue_count: usize,
}

impl ProjectTemplateBlueprint {
    pub fn to_dto(&self, is_custom: bool, custom_template_id: Option<u64>) -> ProjectTemplateBlueprintDto {
        ProjectTemplateBlueprintDto {
            key: self.key.clone(),
            category: self.category,
            extra_categories: self.extra_categories.clone(),
            is_custom,
            custom_template_id,
            name_key: self.name_key.clone(),
            description_key: self.description_key.clone(),
            display_name: self.display_name.clone(),
            display_description: self.display_description.clone(),
            icon: self.icon.clone(),
            color: self.color.clone(),
            base_template: self.base_template,
            enabled_views: self.enabled_views.clone(),
            issue_types: self
                .issue_types
                .iter()
                .map(|it| BlueprintIssueTypeDto {
                    name: it.name.clone(),
                    slug: it.slug.clone(),
                    icon: it.icon.clone(),
                    color: it.color.clone(),
                    hierarchy_level: it.hierarchy_level,
                    is_subtask: it.is_subtask,
                })
                .collect(),
            workflow: BlueprintWorkflowDto {
                name: self.workflow.name.clone(),
                statuses: self
                    .workflow
                    .statuses
                    .iter()
                    .map(|s| BlueprintWorkflowStatusDto {
                        name: s.name.clone(),
                        slug: s.slug.clone(),
                        category: s.category,
                        is_initial: s.is_initial,
                    })
                    .collect(),
                transitions_count: self.workflow.transitions.len(),
            },
            board: BlueprintBoardDto {
                board_type: self.board.board_type,
                columns: self
                    .board
                    .columns
                    .iter()
                    .map(|c| BlueprintBoardColumnDto {
                        name: c.name.clone(),
                        status_slugs: c.status_slugs.clone(),
                        min_wip: c.min_wip,
                        max_wip: c.max_wip,
                    })
                    .collect(),
                quick_filters: self.board.quick_filters.iter().map(|q| q.name.clone()).collect(),
            },
            custom_fields: self
                .custom_fields
                .iter()
                .map(|cf| BlueprintCustomFieldDto {
                    name: cf.name.clone(),
                    field_key: cf.field_key.clone(),
                    field_type: cf.field_type,
                    is_required: cf.is_required,
                })
                .collect(),
            automation_presets: self
                .automation_presets
                .iter()
                .filter(|preset| !is_custom || transferable_automation_tree(&preset.rule_tree))
                .map(|a| BlueprintAutomationPresetDto {
                    name: a.name.clone(),
                    description: a.description.clone(),
                    trigger_type: a.trigger_type.clone(),
                })
                .collect(),
            sample_issue_count: self.sample_data.issues.len(),
        }
    }
}

/// Tabs that every project shows unless they are hidden.
const DEFAULT_TABS: [&str; 5] = ["summary", "docs", "designs", "memory", "deployments"];

impl ProjectTemplateBlueprint {
    /// Tab settings for a new project. One made for docs or designs starts with only its own tabs.
    pub fn view_config(&self) -> Value {
        let listed = |view: &str| self.enabled_views.iter().any(|enabled| enabled == view);
        if listed("board") || !(listed("docs") || listed("designs")) {
            return json!({});
        }
        let hidden: Vec<&str> = DEFAULT_TABS.into_iter().filter(|view| !listed(view)).collect();
        json!({ "hidden_views": hidden, "tab_order": self.enabled_views })
    }
}

pub fn all_builtin_blueprints() -> Vec<ProjectTemplateBlueprint> {
    vec![
        software_scrum(),
        software_kanban(),
        bug_tracking(),
        devops_release(),
        work_project_management(),
        work_task_tracking(),
        work_process_control(),
        product_discovery(),
        design_ux(),
        designs(),
        documents(),
        it_service_desk(),
        marketing_campaign(),
        recruitment_onboarding(),
        dev_requests(),
        product_roadmap(),
        prioritization(),
        general_service(),
        it_asset_management(),
        hr_service(),
        finance_service(),
        facilities_service(),
        legal_service(),
        personal_task_planner(),
        project_approvals(),
        go_to_market(),
        content_management(),
        email_campaign(),
        event_planning(),
        marketing_asset_creation(),
        sales_pipeline(),
        sales_lead_tracking(),
        recruitment_tracking(),
        employee_review(),
        policy_management(),
        budget_planning(),
        budget_approvals(),
        financial_close(),
        procurement(),
        rfp_process(),
        document_management(),
        ip_infringement(),
        grant_tracking(),
        nonprofit_programs(),
        community_management(),
        blank(),
    ]
}

pub fn find_builtin(key: &str) -> Option<ProjectTemplateBlueprint> {
    all_builtin_blueprints().into_iter().find(|bp| bp.key == key)
}

/// Re-targets a blueprint at a Scrum or Kanban board while keeping its workflow, issue types, fields, and
/// automation. Scrum gains a backlog, reports, and sample sprints; Kanban drops sprints and the backlog view.
pub fn with_board_model(mut bp: ProjectTemplateBlueprint, model: ProjectTemplate) -> ProjectTemplateBlueprint {
    let has_view = |bp: &ProjectTemplateBlueprint, view: &str| bp.enabled_views.iter().any(|v| v == view);

    match model {
        ProjectTemplate::Scrum => {
            bp.board.board_type = BoardType::Scrum;
            if !bp.enabled_views.is_empty() {
                if !has_view(&bp, "backlog") {
                    bp.enabled_views.insert(0, "backlog".to_owned());
                }
                if !has_view(&bp, "reports") {
                    bp.enabled_views.push("reports".to_owned());
                }
            }
            if bp.base_template != ProjectTemplate::Scrum && bp.sample_data.sprints.is_empty() {
                plan_sample_sprints(&mut bp);
            }
        }
        ProjectTemplate::Kanban => {
            bp.board.board_type = BoardType::Kanban;
            bp.enabled_views.retain(|v| v != "backlog");
            bp.sample_data.sprints.clear();
            for issue in &mut bp.sample_data.issues {
                issue.sprint_index = None;
            }
        }
    }
    bp.base_template = model;
    bp
}

/// Started and in-flight work joins an active sprint, untouched work stays in the backlog, and sub-tasks
/// follow their parent.
fn plan_sample_sprints(bp: &mut ProjectTemplateBlueprint) {
    if bp.sample_data.issues.is_empty() {
        return;
    }
    let category_of = |slug: &str| {
        bp.workflow
            .statuses
            .iter()
            .find(|s| s.slug == slug)
            .map_or(StatusCategory::ToDo, |s| s.category)
    };
    let is_epic_level = |slug: &str| bp.issue_types.iter().any(|t| t.slug == slug && t.hierarchy_level >= 2);

    let mut sprint_of: Vec<Option<usize>> = Vec::with_capacity(bp.sample_data.issues.len());
    for issue in &bp.sample_data.issues {
        let sprint = if let Some(parent) = issue.parent_index {
            sprint_of.get(parent).copied().flatten()
        } else if is_epic_level(&issue.issue_type_slug) || category_of(&issue.status_slug) == StatusCategory::ToDo {
            None
        } else {
            Some(0)
        };
        sprint_of.push(sprint);
    }
    for (issue, sprint) in bp.sample_data.issues.iter_mut().zip(sprint_of) {
        issue.sprint_index = sprint;
    }

    bp.sample_data.sprints = vec![
        BlueprintSampleSprint {
            name: "Sprint 1".to_owned(),
            goal: Some(format!("Deliver the first increment of {}", bp.display_name)),
            state: SprintState::Active,
        },
        BlueprintSampleSprint {
            name: "Sprint 2".to_owned(),
            goal: None,
            state: SprintState::Future,
        },
    ];
}

pub fn all_builtin_blueprint_dtos() -> Vec<ProjectTemplateBlueprintDto> {
    all_builtin_blueprints()
        .into_iter()
        .map(|bp| bp.to_dto(false, None))
        .collect()
}

pub async fn merged_blueprints_dto(organization_id: u64) -> laravel::Result<Vec<ProjectTemplateBlueprintDto>> {
    let mut dtos = all_builtin_blueprint_dtos();
    let custom_templates = OrganizationProjectTemplate::query()
        .filter(OrganizationProjectTemplate::organization_id.eq(organization_id))
        .order_by(OrganizationProjectTemplate::id.desc())
        .get()
        .await?;

    for tpl in custom_templates {
        if let Ok(mut bp) = serde_json::from_value::<ProjectTemplateBlueprint>(tpl.blueprint_json.clone()) {
            bp.key = format!("custom:{}", tpl.id);
            bp.display_name = tpl.name.clone();
            bp.display_description = tpl.description.clone().unwrap_or_default();
            bp.icon = tpl.icon.clone();
            bp.color = tpl.color.clone();
            bp.category = BlueprintCategory::from_slug(&tpl.category);
            bp.base_template = tpl.base_template;
            dtos.push(bp.to_dto(true, Some(tpl.id)));
        }
    }

    Ok(dtos)
}

fn views(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

fn it_epic() -> BlueprintIssueType {
    BlueprintIssueType {
        name: "Epic".to_owned(),
        slug: "epic".to_owned(),
        icon: "zap".to_owned(),
        color: "#904EE2".to_owned(),
        hierarchy_level: 2,
        is_subtask: false,
    }
}

fn it_story() -> BlueprintIssueType {
    BlueprintIssueType {
        name: "Story".to_owned(),
        slug: "story".to_owned(),
        icon: "bookmark".to_owned(),
        color: "#1F845A".to_owned(),
        hierarchy_level: 1,
        is_subtask: false,
    }
}

fn it_task() -> BlueprintIssueType {
    BlueprintIssueType {
        name: "Task".to_owned(),
        slug: "task".to_owned(),
        icon: "check-square".to_owned(),
        color: "#0C66E4".to_owned(),
        hierarchy_level: 1,
        is_subtask: false,
    }
}

fn it_bug() -> BlueprintIssueType {
    BlueprintIssueType {
        name: "Bug".to_owned(),
        slug: "bug".to_owned(),
        icon: "bug".to_owned(),
        color: "#C9372C".to_owned(),
        hierarchy_level: 1,
        is_subtask: false,
    }
}

fn it_subtask() -> BlueprintIssueType {
    BlueprintIssueType {
        name: "Sub-task".to_owned(),
        slug: "sub-task".to_owned(),
        icon: "git-branch".to_owned(),
        color: "#4BADE8".to_owned(),
        hierarchy_level: 0,
        is_subtask: true,
    }
}

fn default_quick_filters() -> Vec<BlueprintBoardQuickFilter> {
    vec![
        BlueprintBoardQuickFilter {
            name: "Only My Issues".to_owned(),
            jql: Some("assignee = currentUser()".to_owned()),
            filter_spec: json!({ "preset": "only_my_issues" }),
        },
        BlueprintBoardQuickFilter {
            name: "Recently Updated".to_owned(),
            jql: Some("updated >= -24h".to_owned()),
            filter_spec: json!({ "preset": "recently_updated" }),
        },
        BlueprintBoardQuickFilter {
            name: "Blocked".to_owned(),
            jql: Some("issueLinkType = \"is blocked by\"".to_owned()),
            filter_spec: json!({ "preset": "blocked" }),
        },
    ]
}

fn make_statuses(specs: &[(&str, &str, StatusCategory)]) -> Vec<BlueprintWorkflowStatus> {
    specs
        .iter()
        .enumerate()
        .map(|(idx, (name, slug, category))| BlueprintWorkflowStatus {
            name: (*name).to_owned(),
            slug: (*slug).to_owned(),
            category: *category,
            pos_x: 100 + (idx as i32) * 240,
            pos_y: 160,
            is_initial: idx == 0,
        })
        .collect()
}

fn global_transitions_for(statuses: &[BlueprintWorkflowStatus]) -> Vec<BlueprintWorkflowTransition> {
    statuses
        .iter()
        .map(|s| {
            let post_functions = if s.category == StatusCategory::Done {
                json!([{ "type": "set_resolved_at" }])
            } else {
                json!([{ "type": "clear_resolution" }])
            };
            BlueprintWorkflowTransition {
                from_slug: None,
                to_slug: s.slug.clone(),
                name: s.name.clone(),
                description: None,
                transition_fields: json!([]),
                conditions: json!([]),
                validators: json!([]),
                post_functions,
                field_screen_id: None,
            }
        })
        .collect()
}

fn columns_from_statuses(
    statuses: &[BlueprintWorkflowStatus],
    wip_overrides: &[(&str, Option<i32>, Option<i32>)],
) -> Vec<BlueprintBoardColumn> {
    statuses
        .iter()
        .map(|s| {
            let (min_wip, max_wip) = wip_overrides
                .iter()
                .find(|(slug, _, _)| *slug == s.slug)
                .map(|(_, min, max)| (*min, *max))
                .unwrap_or((None, None));
            BlueprintBoardColumn {
                name: s.name.clone(),
                status_slugs: vec![s.slug.clone()],
                min_wip,
                max_wip,
            }
        })
        .collect()
}

fn software_scrum() -> ProjectTemplateBlueprint {
    let statuses = make_statuses(&[
        ("To Do", "to-do", StatusCategory::ToDo),
        ("In Progress", "in-progress", StatusCategory::InProgress),
        ("In Review", "in-review", StatusCategory::InProgress),
        ("Done", "done", StatusCategory::Done),
    ]);
    let transitions = global_transitions_for(&statuses);
    let columns = columns_from_statuses(&statuses, &[]);

    ProjectTemplateBlueprint {
        key: "software_scrum".to_owned(),
        category: BlueprintCategory::Software,
        extra_categories: Vec::new(),
        name_key: "templates.software_scrum.name".to_owned(),
        description_key: "templates.software_scrum.description".to_owned(),
        display_name: "Scrum".to_owned(),
        display_description: "Plan sprints, estimate work in story points, and track velocity on a Scrum board."
            .to_owned(),
        icon: "layers".to_owned(),
        color: "#0C66E4".to_owned(),
        base_template: ProjectTemplate::Scrum,
        enabled_views: views(&["backlog", "board", "issues", "releases", "components", "reports"]),
        issue_types: vec![it_epic(), it_story(), it_task(), it_bug(), it_subtask()],
        workflow: BlueprintWorkflow {
            name: "Software Scrum Workflow".to_owned(),
            statuses,
            transitions,
        },
        board: BlueprintBoard {
            board_type: BoardType::Scrum,
            columns,
            quick_filters: default_quick_filters(),
        },
        custom_fields: vec![BlueprintCustomField {
            name: "Sprint Goal Note".to_owned(),
            field_key: "sprint_goal_note".to_owned(),
            field_type: CustomFieldType::ShortText,
            options: json!([]),
            is_required: false,
        }],
        automation_presets: vec![BlueprintAutomationPreset {
            name: "Auto-assign when moved to In Progress".to_owned(),
            description: "Assigns an unassigned issue using balanced workload when transitioned to In Progress."
                .to_owned(),
            trigger_type: "issue_transitioned".to_owned(),
            trigger_config: json!({ "to_status_slug": "in-progress" }),
            rule_tree: json!({
                "conditions": [
                    { "type": "user_condition", "user_field": "assignee", "check": "is_empty" }
                ],
                "branches": [],
                "actions": [
                    { "type": "assign", "mode": "balanced_workload" }
                ]
            }),
            is_enabled: true,
        }],
        sample_data: BlueprintSampleData {
            sprints: vec![
                BlueprintSampleSprint {
                    name: "Sprint 1".to_owned(),
                    goal: Some("Deliver core authentication and workspace setup".to_owned()),
                    state: SprintState::Active,
                },
                BlueprintSampleSprint {
                    name: "Sprint 2".to_owned(),
                    goal: Some("Expand reporting and polish notifications".to_owned()),
                    state: SprintState::Future,
                },
            ],
            issues: vec![
                BlueprintSampleIssue {
                    summary: "Core Platform Foundation".to_owned(),
                    issue_type_slug: "epic".to_owned(),
                    status_slug: "in-progress".to_owned(),
                    priority_slug: "high".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: None,
                    epic_index: None,
                },
                BlueprintSampleIssue {
                    summary: "Implement user sign-in and session refresh".to_owned(),
                    issue_type_slug: "story".to_owned(),
                    status_slug: "in-progress".to_owned(),
                    priority_slug: "high".to_owned(),
                    story_points: Some(5.0),
                    sprint_index: Some(0),
                    parent_index: None,
                    epic_index: Some(0),
                },
                BlueprintSampleIssue {
                    summary: "Configure CI pipeline and database migrations".to_owned(),
                    issue_type_slug: "task".to_owned(),
                    status_slug: "done".to_owned(),
                    priority_slug: "medium".to_owned(),
                    story_points: Some(3.0),
                    sprint_index: Some(0),
                    parent_index: None,
                    epic_index: Some(0),
                },
                BlueprintSampleIssue {
                    summary: "Fix mobile header alignment on Safari".to_owned(),
                    issue_type_slug: "bug".to_owned(),
                    status_slug: "to-do".to_owned(),
                    priority_slug: "medium".to_owned(),
                    story_points: Some(2.0),
                    sprint_index: Some(1),
                    parent_index: None,
                    epic_index: Some(0),
                },
                BlueprintSampleIssue {
                    summary: "Write integration tests for token expiry".to_owned(),
                    issue_type_slug: "sub-task".to_owned(),
                    status_slug: "to-do".to_owned(),
                    priority_slug: "medium".to_owned(),
                    story_points: None,
                    sprint_index: Some(0),
                    parent_index: Some(1),
                    epic_index: None,
                },
            ],
        },
    }
}

fn software_kanban() -> ProjectTemplateBlueprint {
    let statuses = make_statuses(&[
        ("Backlog", "backlog", StatusCategory::ToDo),
        ("Selected for Dev", "selected-for-dev", StatusCategory::ToDo),
        ("In Progress", "in-progress", StatusCategory::InProgress),
        ("Done", "done", StatusCategory::Done),
    ]);
    let transitions = global_transitions_for(&statuses);
    let columns = columns_from_statuses(&statuses, &[("in-progress", None, Some(4))]);

    ProjectTemplateBlueprint {
        key: "software_kanban".to_owned(),
        category: BlueprintCategory::Software,
        extra_categories: Vec::new(),
        name_key: "templates.software_kanban.name".to_owned(),
        description_key: "templates.software_kanban.description".to_owned(),
        display_name: "Kanban".to_owned(),
        display_description: "Visualize continuous delivery with WIP limits and streamlined status flow.".to_owned(),
        icon: "kanban".to_owned(),
        color: "#00875A".to_owned(),
        base_template: ProjectTemplate::Kanban,
        enabled_views: views(&["board", "issues", "releases", "components", "reports"]),
        issue_types: vec![it_epic(), it_story(), it_task(), it_bug(), it_subtask()],
        workflow: BlueprintWorkflow {
            name: "Software Kanban Workflow".to_owned(),
            statuses,
            transitions,
        },
        board: BlueprintBoard {
            board_type: BoardType::Kanban,
            columns,
            quick_filters: default_quick_filters(),
        },
        custom_fields: vec![BlueprintCustomField {
            name: "Blocked Reason".to_owned(),
            field_key: "blocked_reason".to_owned(),
            field_type: CustomFieldType::ShortText,
            options: json!([]),
            is_required: false,
        }],
        automation_presets: vec![BlueprintAutomationPreset {
            name: "Comment alert when blocked label added".to_owned(),
            description: "Posts a blocker alert comment whenever the 'blocked' label is present on update.".to_owned(),
            trigger_type: "field_value_changed".to_owned(),
            trigger_config: json!({ "fields": ["labels"] }),
            rule_tree: json!({
                "conditions": [
                    { "type": "issue_fields", "field": "labels", "operator": "contains", "value": "blocked" }
                ],
                "branches": [],
                "actions": [
                    { "type": "add_comment", "body": "Blocker alert: {{issue.key}} was marked as blocked. Please update the Blocked Reason field." }
                ]
            }),
            is_enabled: true,
        }],
        sample_data: BlueprintSampleData {
            sprints: Vec::new(),
            issues: vec![
                BlueprintSampleIssue {
                    summary: "Continuous Delivery Stream".to_owned(),
                    issue_type_slug: "epic".to_owned(),
                    status_slug: "selected-for-dev".to_owned(),
                    priority_slug: "high".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: None,
                    epic_index: None,
                },
                BlueprintSampleIssue {
                    summary: "Optimize board query indexing".to_owned(),
                    issue_type_slug: "story".to_owned(),
                    status_slug: "in-progress".to_owned(),
                    priority_slug: "high".to_owned(),
                    story_points: Some(3.0),
                    sprint_index: None,
                    parent_index: None,
                    epic_index: Some(0),
                },
                BlueprintSampleIssue {
                    summary: "Add keyboard navigation to issue cards".to_owned(),
                    issue_type_slug: "task".to_owned(),
                    status_slug: "backlog".to_owned(),
                    priority_slug: "medium".to_owned(),
                    story_points: Some(2.0),
                    sprint_index: None,
                    parent_index: None,
                    epic_index: Some(0),
                },
                BlueprintSampleIssue {
                    summary: "Benchmark database connection pool".to_owned(),
                    issue_type_slug: "sub-task".to_owned(),
                    status_slug: "done".to_owned(),
                    priority_slug: "low".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: Some(1),
                    epic_index: None,
                },
            ],
        },
    }
}

fn bug_tracking() -> ProjectTemplateBlueprint {
    let statuses = make_statuses(&[
        ("Triage", "triage", StatusCategory::ToDo),
        ("Investigating", "investigating", StatusCategory::InProgress),
        ("Fixing", "fixing", StatusCategory::InProgress),
        ("QA Verify", "qa-verify", StatusCategory::InProgress),
        ("Closed", "closed", StatusCategory::Done),
    ]);
    let transitions = global_transitions_for(&statuses);
    let columns = columns_from_statuses(&statuses, &[("fixing", None, Some(5))]);

    ProjectTemplateBlueprint {
        key: "bug_tracking".to_owned(),
        category: BlueprintCategory::Software,
        extra_categories: Vec::new(),
        name_key: "templates.bug_tracking.name".to_owned(),
        description_key: "templates.bug_tracking.description".to_owned(),
        display_name: "Bug Tracking".to_owned(),
        display_description: "Triage, reproduce, fix, and verify defects with severity and environment fields."
            .to_owned(),
        icon: "bug".to_owned(),
        color: "#C9372C".to_owned(),
        base_template: ProjectTemplate::Kanban,
        enabled_views: views(&["board", "issues", "releases", "components", "reports"]),
        issue_types: vec![it_bug(), it_task(), it_subtask()],
        workflow: BlueprintWorkflow {
            name: "Bug Triage & Verification Workflow".to_owned(),
            statuses,
            transitions,
        },
        board: BlueprintBoard {
            board_type: BoardType::Kanban,
            columns,
            quick_filters: default_quick_filters(),
        },
        custom_fields: vec![
            BlueprintCustomField {
                name: "Severity".to_owned(),
                field_key: "severity".to_owned(),
                field_type: CustomFieldType::SingleSelect,
                options: json!(["Critical", "Major", "Minor"]),
                is_required: false,
            },
            BlueprintCustomField {
                name: "Environment".to_owned(),
                field_key: "environment".to_owned(),
                field_type: CustomFieldType::ShortText,
                options: json!([]),
                is_required: false,
            },
        ],
        automation_presets: vec![BlueprintAutomationPreset {
            name: "Auto-set priority High on Critical bug".to_owned(),
            description: "Elevates issue priority to High whenever Severity is Critical.".to_owned(),
            trigger_type: "issue_created".to_owned(),
            trigger_config: json!({}),
            rule_tree: json!({
                "conditions": [
                    { "type": "issue_fields", "field_key": "severity", "operator": "eq", "value": "Critical" }
                ],
                "branches": [],
                "actions": [
                    { "type": "edit_issue", "fields": { "priority": "High" } }
                ]
            }),
            is_enabled: true,
        }],
        sample_data: BlueprintSampleData {
            sprints: Vec::new(),
            issues: vec![
                BlueprintSampleIssue {
                    summary: "Login fails when SSO state expires mid-flow".to_owned(),
                    issue_type_slug: "bug".to_owned(),
                    status_slug: "triage".to_owned(),
                    priority_slug: "high".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: None,
                    epic_index: None,
                },
                BlueprintSampleIssue {
                    summary: "CSV export drops UTF-8 BOM on Windows Excel".to_owned(),
                    issue_type_slug: "bug".to_owned(),
                    status_slug: "fixing".to_owned(),
                    priority_slug: "medium".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: None,
                    epic_index: None,
                },
                BlueprintSampleIssue {
                    summary: "Add regression test for expired OAuth state".to_owned(),
                    issue_type_slug: "sub-task".to_owned(),
                    status_slug: "investigating".to_owned(),
                    priority_slug: "medium".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: Some(0),
                    epic_index: None,
                },
            ],
        },
    }
}

fn devops_release() -> ProjectTemplateBlueprint {
    let statuses = make_statuses(&[
        ("Queued", "queued", StatusCategory::ToDo),
        ("Building", "building", StatusCategory::InProgress),
        ("Staging", "staging", StatusCategory::InProgress),
        ("Prod Approval", "prod-approval", StatusCategory::InProgress),
        ("Deployed", "deployed", StatusCategory::Done),
    ]);
    let transitions = global_transitions_for(&statuses);
    let columns = columns_from_statuses(&statuses, &[]);

    ProjectTemplateBlueprint {
        key: "devops_release".to_owned(),
        category: BlueprintCategory::Software,
        extra_categories: Vec::new(),
        name_key: "templates.devops_release.name".to_owned(),
        description_key: "templates.devops_release.description".to_owned(),
        display_name: "DevOps & Release".to_owned(),
        display_description: "Coordinate CI/CD builds, staging verification, and production approvals.".to_owned(),
        icon: "rocket".to_owned(),
        color: "#6554C0".to_owned(),
        base_template: ProjectTemplate::Kanban,
        enabled_views: views(&["board", "issues", "releases", "components", "reports"]),
        issue_types: vec![it_task(), it_story(), it_bug(), it_subtask()],
        workflow: BlueprintWorkflow {
            name: "DevOps Release Pipeline".to_owned(),
            statuses,
            transitions,
        },
        board: BlueprintBoard {
            board_type: BoardType::Kanban,
            columns,
            quick_filters: default_quick_filters(),
        },
        custom_fields: vec![
            BlueprintCustomField {
                name: "Target Environment".to_owned(),
                field_key: "target_environment".to_owned(),
                field_type: CustomFieldType::SingleSelect,
                options: json!(["Dev", "Staging", "Production"]),
                is_required: false,
            },
            BlueprintCustomField {
                name: "Release Tag".to_owned(),
                field_key: "release_tag".to_owned(),
                field_type: CustomFieldType::ShortText,
                options: json!([]),
                is_required: false,
            },
        ],
        automation_presets: vec![BlueprintAutomationPreset {
            name: "Comment deployment checklist entering Staging".to_owned(),
            description: "Adds a pre-release verification checklist when an item enters Staging.".to_owned(),
            trigger_type: "issue_transitioned".to_owned(),
            trigger_config: json!({ "to_status_slug": "staging" }),
            rule_tree: json!({
                "conditions": [],
                "branches": [],
                "actions": [
                    { "type": "add_comment", "body": "Staging Checklist for {{issue.key}}:\n- Smoke tests passed\n- Database migrations verified\n- Rollback tag recorded" }
                ]
            }),
            is_enabled: true,
        }],
        sample_data: BlueprintSampleData {
            sprints: Vec::new(),
            issues: vec![
                BlueprintSampleIssue {
                    summary: "Deploy v2.4.0 release candidate".to_owned(),
                    issue_type_slug: "task".to_owned(),
                    status_slug: "staging".to_owned(),
                    priority_slug: "high".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: None,
                    epic_index: None,
                },
                BlueprintSampleIssue {
                    summary: "Zero-downtime PostgreSQL index rollout".to_owned(),
                    issue_type_slug: "story".to_owned(),
                    status_slug: "queued".to_owned(),
                    priority_slug: "medium".to_owned(),
                    story_points: Some(3.0),
                    sprint_index: None,
                    parent_index: None,
                    epic_index: None,
                },
                BlueprintSampleIssue {
                    summary: "Verify staging health probes and metrics".to_owned(),
                    issue_type_slug: "sub-task".to_owned(),
                    status_slug: "building".to_owned(),
                    priority_slug: "medium".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: Some(0),
                    epic_index: None,
                },
            ],
        },
    }
}

fn work_project_management() -> ProjectTemplateBlueprint {
    let statuses = make_statuses(&[
        ("To Do", "to-do", StatusCategory::ToDo),
        ("In Progress", "in-progress", StatusCategory::InProgress),
        ("Review", "review", StatusCategory::InProgress),
        ("Completed", "completed", StatusCategory::Done),
    ]);
    let transitions = global_transitions_for(&statuses);
    let columns = columns_from_statuses(&statuses, &[]);

    ProjectTemplateBlueprint {
        key: "work_project_management".to_owned(),
        category: BlueprintCategory::WorkManagement,
        extra_categories: vec![BlueprintCategory::Marketing, BlueprintCategory::Design],
        name_key: "templates.work_project_management.name".to_owned(),
        description_key: "templates.work_project_management.description".to_owned(),
        display_name: "Project Management".to_owned(),
        display_description: "Manage cross-functional business initiatives, milestones, and stakeholder reviews."
            .to_owned(),
        icon: "briefcase".to_owned(),
        color: "#0052CC".to_owned(),
        base_template: ProjectTemplate::Kanban,
        enabled_views: views(&["board", "issues", "reports"]),
        issue_types: vec![it_epic(), it_task(), it_subtask()],
        workflow: BlueprintWorkflow {
            name: "Business Project Workflow".to_owned(),
            statuses,
            transitions,
        },
        board: BlueprintBoard {
            board_type: BoardType::Kanban,
            columns,
            quick_filters: default_quick_filters(),
        },
        custom_fields: vec![
            BlueprintCustomField {
                name: "Department".to_owned(),
                field_key: "department".to_owned(),
                field_type: CustomFieldType::SingleSelect,
                options: json!(["Engineering", "Operations", "Finance", "People"]),
                is_required: false,
            },
            BlueprintCustomField {
                name: "Target Quarter".to_owned(),
                field_key: "target_quarter".to_owned(),
                field_type: CustomFieldType::ShortText,
                options: json!([]),
                is_required: false,
            },
        ],
        automation_presets: vec![BlueprintAutomationPreset {
            name: "Comment reminder on transition to Review".to_owned(),
            description: "Reminds reviewers to sign off when a deliverable moves to Review.".to_owned(),
            trigger_type: "issue_transitioned".to_owned(),
            trigger_config: json!({ "to_status_slug": "review" }),
            rule_tree: json!({
                "conditions": [],
                "branches": [],
                "actions": [
                    { "type": "add_comment", "body": "{{issue.key}} is ready for stakeholder review." }
                ]
            }),
            is_enabled: true,
        }],
        sample_data: BlueprintSampleData {
            sprints: Vec::new(),
            issues: vec![
                BlueprintSampleIssue {
                    summary: "Q4 Operations Rollout".to_owned(),
                    issue_type_slug: "epic".to_owned(),
                    status_slug: "in-progress".to_owned(),
                    priority_slug: "high".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: None,
                    epic_index: None,
                },
                BlueprintSampleIssue {
                    summary: "Finalize vendor procurement contracts".to_owned(),
                    issue_type_slug: "task".to_owned(),
                    status_slug: "review".to_owned(),
                    priority_slug: "high".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: None,
                    epic_index: Some(0),
                },
                BlueprintSampleIssue {
                    summary: "Collect finance sign-off".to_owned(),
                    issue_type_slug: "sub-task".to_owned(),
                    status_slug: "to-do".to_owned(),
                    priority_slug: "medium".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: Some(1),
                    epic_index: None,
                },
            ],
        },
    }
}

fn work_task_tracking() -> ProjectTemplateBlueprint {
    let statuses = make_statuses(&[
        ("To Do", "to-do", StatusCategory::ToDo),
        ("Doing", "doing", StatusCategory::InProgress),
        ("Done", "done", StatusCategory::Done),
    ]);
    let transitions = global_transitions_for(&statuses);
    let columns = columns_from_statuses(&statuses, &[]);

    ProjectTemplateBlueprint {
        key: "work_task_tracking".to_owned(),
        category: BlueprintCategory::WorkManagement,
        extra_categories: vec![BlueprintCategory::Personal],
        name_key: "templates.work_task_tracking.name".to_owned(),
        description_key: "templates.work_task_tracking.description".to_owned(),
        display_name: "Task Tracking".to_owned(),
        display_description: "Lightweight To Do, Doing, Done workflow for everyday team tasks.".to_owned(),
        icon: "check-square".to_owned(),
        color: "#00B8D9".to_owned(),
        base_template: ProjectTemplate::Kanban,
        enabled_views: views(&["board", "issues"]),
        issue_types: vec![it_task(), it_subtask()],
        workflow: BlueprintWorkflow {
            name: "Simple Task Workflow".to_owned(),
            statuses,
            transitions,
        },
        board: BlueprintBoard {
            board_type: BoardType::Kanban,
            columns,
            quick_filters: default_quick_filters(),
        },
        custom_fields: vec![BlueprintCustomField {
            name: "Effort Size".to_owned(),
            field_key: "effort_size".to_owned(),
            field_type: CustomFieldType::SingleSelect,
            options: json!(["S", "M", "L"]),
            is_required: false,
        }],
        automation_presets: vec![BlueprintAutomationPreset {
            name: "Auto-comment when reopened".to_owned(),
            description: "Logs a note when a task moves back to To Do.".to_owned(),
            trigger_type: "issue_transitioned".to_owned(),
            trigger_config: json!({ "to_status_slug": "to-do" }),
            rule_tree: json!({
                "conditions": [],
                "branches": [],
                "actions": [
                    { "type": "add_comment", "body": "Task {{issue.key}} moved back to To Do." }
                ]
            }),
            is_enabled: true,
        }],
        sample_data: BlueprintSampleData {
            sprints: Vec::new(),
            issues: vec![
                BlueprintSampleIssue {
                    summary: "Prepare weekly team sync agenda".to_owned(),
                    issue_type_slug: "task".to_owned(),
                    status_slug: "doing".to_owned(),
                    priority_slug: "medium".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: None,
                    epic_index: None,
                },
                BlueprintSampleIssue {
                    summary: "Update onboarding handbook links".to_owned(),
                    issue_type_slug: "task".to_owned(),
                    status_slug: "to-do".to_owned(),
                    priority_slug: "low".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: None,
                    epic_index: None,
                },
                BlueprintSampleIssue {
                    summary: "Share slide deck with attendees".to_owned(),
                    issue_type_slug: "sub-task".to_owned(),
                    status_slug: "done".to_owned(),
                    priority_slug: "low".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: Some(0),
                    epic_index: None,
                },
            ],
        },
    }
}

fn work_process_control() -> ProjectTemplateBlueprint {
    let statuses = make_statuses(&[
        ("Intake", "intake", StatusCategory::ToDo),
        ("Approval", "approval", StatusCategory::InProgress),
        ("Execution", "execution", StatusCategory::InProgress),
        ("Audit", "audit", StatusCategory::InProgress),
        ("Sign-off", "sign-off", StatusCategory::Done),
    ]);
    let transitions = global_transitions_for(&statuses);
    let columns = columns_from_statuses(&statuses, &[]);

    ProjectTemplateBlueprint {
        key: "work_process_control".to_owned(),
        category: BlueprintCategory::WorkManagement,
        extra_categories: vec![BlueprintCategory::Operations],
        name_key: "templates.work_process_control.name".to_owned(),
        description_key: "templates.work_process_control.description".to_owned(),
        display_name: "Process Control".to_owned(),
        display_description: "Enforce repeatable intake, approval, execution, audit, and sign-off stages.".to_owned(),
        icon: "shield-check".to_owned(),
        color: "#403294".to_owned(),
        base_template: ProjectTemplate::Kanban,
        enabled_views: views(&["board", "issues", "reports"]),
        issue_types: vec![it_task(), it_subtask()],
        workflow: BlueprintWorkflow {
            name: "Process Control Workflow".to_owned(),
            statuses,
            transitions,
        },
        board: BlueprintBoard {
            board_type: BoardType::Kanban,
            columns,
            quick_filters: default_quick_filters(),
        },
        custom_fields: vec![
            BlueprintCustomField {
                name: "Approval Owner".to_owned(),
                field_key: "approval_owner".to_owned(),
                field_type: CustomFieldType::UserPicker,
                options: json!([]),
                is_required: false,
            },
            BlueprintCustomField {
                name: "Risk Level".to_owned(),
                field_key: "risk_level".to_owned(),
                field_type: CustomFieldType::SingleSelect,
                options: json!(["Low", "Medium", "High"]),
                is_required: false,
            },
        ],
        automation_presets: vec![BlueprintAutomationPreset {
            name: "Add audit comment on Sign-off".to_owned(),
            description: "Records an audit completion note when an item reaches Sign-off.".to_owned(),
            trigger_type: "issue_transitioned".to_owned(),
            trigger_config: json!({ "to_status_slug": "sign-off" }),
            rule_tree: json!({
                "conditions": [],
                "branches": [],
                "actions": [
                    { "type": "add_comment", "body": "Process sign-off completed for {{issue.key}}." }
                ]
            }),
            is_enabled: true,
        }],
        sample_data: BlueprintSampleData {
            sprints: Vec::new(),
            issues: vec![
                BlueprintSampleIssue {
                    summary: "Quarterly SOC-2 access review".to_owned(),
                    issue_type_slug: "task".to_owned(),
                    status_slug: "approval".to_owned(),
                    priority_slug: "high".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: None,
                    epic_index: None,
                },
                BlueprintSampleIssue {
                    summary: "Export role membership evidence".to_owned(),
                    issue_type_slug: "sub-task".to_owned(),
                    status_slug: "execution".to_owned(),
                    priority_slug: "medium".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: Some(0),
                    epic_index: None,
                },
            ],
        },
    }
}

fn product_discovery() -> ProjectTemplateBlueprint {
    let statuses = make_statuses(&[
        ("Idea", "idea", StatusCategory::ToDo),
        ("Discovery", "discovery", StatusCategory::InProgress),
        ("Validation", "validation", StatusCategory::InProgress),
        ("Ready for Delivery", "ready-for-delivery", StatusCategory::InProgress),
        ("Archived", "archived", StatusCategory::Done),
    ]);
    let transitions = global_transitions_for(&statuses);
    let columns = columns_from_statuses(&statuses, &[]);

    ProjectTemplateBlueprint {
        key: "product_discovery".to_owned(),
        category: BlueprintCategory::ProductManagement,
        extra_categories: vec![BlueprintCategory::Software],
        name_key: "templates.product_discovery.name".to_owned(),
        description_key: "templates.product_discovery.description".to_owned(),
        display_name: "Product Discovery".to_owned(),
        display_description: "Capture ideas, score customer impact, validate hypotheses, and prepare delivery."
            .to_owned(),
        icon: "compass".to_owned(),
        color: "#FF8B00".to_owned(),
        base_template: ProjectTemplate::Kanban,
        enabled_views: views(&["board", "issues", "reports"]),
        issue_types: vec![it_epic(), it_story(), it_task()],
        workflow: BlueprintWorkflow {
            name: "Product Discovery Workflow".to_owned(),
            statuses,
            transitions,
        },
        board: BlueprintBoard {
            board_type: BoardType::Kanban,
            columns,
            quick_filters: default_quick_filters(),
        },
        custom_fields: vec![
            BlueprintCustomField {
                name: "Impact Score".to_owned(),
                field_key: "impact_score".to_owned(),
                field_type: CustomFieldType::Number,
                options: json!([]),
                is_required: false,
            },
            BlueprintCustomField {
                name: "Customer Segment".to_owned(),
                field_key: "customer_segment".to_owned(),
                field_type: CustomFieldType::SingleSelect,
                options: json!(["Enterprise", "SMB", "Self-Serve"]),
                is_required: false,
            },
        ],
        automation_presets: vec![BlueprintAutomationPreset {
            name: "Add validated label on Ready for Delivery".to_owned(),
            description: "Tags ideas with 'validated' when promoted to Ready for Delivery.".to_owned(),
            trigger_type: "issue_transitioned".to_owned(),
            trigger_config: json!({ "to_status_slug": "ready-for-delivery" }),
            rule_tree: json!({
                "conditions": [],
                "branches": [],
                "actions": [
                    { "type": "edit_issue", "fields": { "labels": ["validated"] } }
                ]
            }),
            is_enabled: true,
        }],
        sample_data: BlueprintSampleData {
            sprints: Vec::new(),
            issues: vec![
                BlueprintSampleIssue {
                    summary: "Self-Serve Workspace Onboarding".to_owned(),
                    issue_type_slug: "epic".to_owned(),
                    status_slug: "discovery".to_owned(),
                    priority_slug: "high".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: None,
                    epic_index: None,
                },
                BlueprintSampleIssue {
                    summary: "Interactive template preview during creation".to_owned(),
                    issue_type_slug: "story".to_owned(),
                    status_slug: "validation".to_owned(),
                    priority_slug: "high".to_owned(),
                    story_points: Some(5.0),
                    sprint_index: None,
                    parent_index: None,
                    epic_index: Some(0),
                },
                BlueprintSampleIssue {
                    summary: "Interview 5 customer admins on setup pain points".to_owned(),
                    issue_type_slug: "task".to_owned(),
                    status_slug: "idea".to_owned(),
                    priority_slug: "medium".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: None,
                    epic_index: Some(0),
                },
            ],
        },
    }
}

fn design_ux() -> ProjectTemplateBlueprint {
    let statuses = make_statuses(&[
        ("Brief", "brief", StatusCategory::ToDo),
        ("Wireframing", "wireframing", StatusCategory::InProgress),
        ("Visual Design", "visual-design", StatusCategory::InProgress),
        ("Design Review", "design-review", StatusCategory::InProgress),
        ("Handoff", "handoff", StatusCategory::Done),
    ]);
    let transitions = global_transitions_for(&statuses);
    let columns = columns_from_statuses(&statuses, &[("design-review", None, Some(3))]);

    ProjectTemplateBlueprint {
        key: "design_ux".to_owned(),
        category: BlueprintCategory::Design,
        extra_categories: vec![BlueprintCategory::ProductManagement],
        name_key: "templates.design_ux.name".to_owned(),
        description_key: "templates.design_ux.description".to_owned(),
        display_name: "Design & UX".to_owned(),
        display_description: "Track design briefs, Figma explorations, design reviews, and engineering handoff."
            .to_owned(),
        icon: "palette".to_owned(),
        color: "#E56910".to_owned(),
        base_template: ProjectTemplate::Kanban,
        enabled_views: views(&["board", "issues", "components"]),
        issue_types: vec![it_story(), it_task(), it_subtask()],
        workflow: BlueprintWorkflow {
            name: "Design & UX Workflow".to_owned(),
            statuses,
            transitions,
        },
        board: BlueprintBoard {
            board_type: BoardType::Kanban,
            columns,
            quick_filters: default_quick_filters(),
        },
        custom_fields: vec![
            BlueprintCustomField {
                name: "Figma URL".to_owned(),
                field_key: "figma_url".to_owned(),
                field_type: CustomFieldType::Url,
                options: json!([]),
                is_required: false,
            },
            BlueprintCustomField {
                name: "Design System Area".to_owned(),
                field_key: "design_system_area".to_owned(),
                field_type: CustomFieldType::SingleSelect,
                options: json!(["Tokens", "Components", "Flows", "Mobile"]),
                is_required: false,
            },
        ],
        automation_presets: vec![BlueprintAutomationPreset {
            name: "Add handoff checklist comment on Handoff".to_owned(),
            description: "Adds an engineering handoff checklist when a design moves to Handoff.".to_owned(),
            trigger_type: "issue_transitioned".to_owned(),
            trigger_config: json!({ "to_status_slug": "handoff" }),
            rule_tree: json!({
                "conditions": [],
                "branches": [],
                "actions": [
                    { "type": "add_comment", "body": "Design Handoff Checklist for {{issue.key}}:\n- Figma specs finalized\n- Dark/Light tokens verified\n- Responsive states documented" }
                ]
            }),
            is_enabled: true,
        }],
        sample_data: BlueprintSampleData {
            sprints: Vec::new(),
            issues: vec![
                BlueprintSampleIssue {
                    summary: "Redesign project sidebar navigation tokens".to_owned(),
                    issue_type_slug: "story".to_owned(),
                    status_slug: "visual-design".to_owned(),
                    priority_slug: "high".to_owned(),
                    story_points: Some(3.0),
                    sprint_index: None,
                    parent_index: None,
                    epic_index: None,
                },
                BlueprintSampleIssue {
                    summary: "Audit empty state illustrations for accessibility".to_owned(),
                    issue_type_slug: "task".to_owned(),
                    status_slug: "brief".to_owned(),
                    priority_slug: "medium".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: None,
                    epic_index: None,
                },
                BlueprintSampleIssue {
                    summary: "Export SVG icon set for issue types".to_owned(),
                    issue_type_slug: "sub-task".to_owned(),
                    status_slug: "design-review".to_owned(),
                    priority_slug: "medium".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: Some(0),
                    epic_index: None,
                },
            ],
        },
    }
}

fn it_service_desk() -> ProjectTemplateBlueprint {
    let statuses = make_statuses(&[
        ("New", "new", StatusCategory::ToDo),
        ("Triaged", "triaged", StatusCategory::InProgress),
        ("In Progress", "in-progress", StatusCategory::InProgress),
        (
            "Waiting for Customer",
            "waiting-for-customer",
            StatusCategory::InProgress,
        ),
        ("Resolved", "resolved", StatusCategory::Done),
    ]);
    let transitions = global_transitions_for(&statuses);
    let columns = columns_from_statuses(&statuses, &[]);

    ProjectTemplateBlueprint {
        key: "it_service_desk".to_owned(),
        category: BlueprintCategory::ServiceManagement,
        extra_categories: vec![BlueprintCategory::It],
        name_key: "templates.it_service_desk.name".to_owned(),
        description_key: "templates.it_service_desk.description".to_owned(),
        display_name: "IT Service Desk".to_owned(),
        display_description: "Handle incidents, service requests, and changes with urgency tracking and auto-triage."
            .to_owned(),
        icon: "headphones".to_owned(),
        color: "#006644".to_owned(),
        base_template: ProjectTemplate::Kanban,
        enabled_views: views(&["board", "issues", "reports"]),
        issue_types: vec![
            BlueprintIssueType {
                name: "Incident".to_owned(),
                slug: "incident".to_owned(),
                icon: "alert-circle".to_owned(),
                color: "#C9372C".to_owned(),
                hierarchy_level: 1,
                is_subtask: false,
            },
            BlueprintIssueType {
                name: "Service Request".to_owned(),
                slug: "service-request".to_owned(),
                icon: "headphones".to_owned(),
                color: "#0C66E4".to_owned(),
                hierarchy_level: 1,
                is_subtask: false,
            },
            BlueprintIssueType {
                name: "Change".to_owned(),
                slug: "change".to_owned(),
                icon: "git-pull-request".to_owned(),
                color: "#6554C0".to_owned(),
                hierarchy_level: 1,
                is_subtask: false,
            },
            it_subtask(),
        ],
        workflow: BlueprintWorkflow {
            name: "ITSM Service Desk Workflow".to_owned(),
            statuses,
            transitions,
        },
        board: BlueprintBoard {
            board_type: BoardType::Kanban,
            columns,
            quick_filters: default_quick_filters(),
        },
        custom_fields: vec![
            BlueprintCustomField {
                name: "Urgency".to_owned(),
                field_key: "urgency".to_owned(),
                field_type: CustomFieldType::SingleSelect,
                options: json!(["Critical", "High", "Normal", "Low"]),
                is_required: false,
            },
            BlueprintCustomField {
                name: "Affected Service".to_owned(),
                field_key: "affected_service".to_owned(),
                field_type: CustomFieldType::ShortText,
                options: json!([]),
                is_required: false,
            },
        ],
        automation_presets: vec![BlueprintAutomationPreset {
            name: "Auto-triage Incidents with High priority".to_owned(),
            description: "Automatically sets High priority on newly created Incident tickets.".to_owned(),
            trigger_type: "issue_created".to_owned(),
            trigger_config: json!({}),
            rule_tree: json!({
                "conditions": [
                    { "type": "issue_fields", "field": "issue_type", "operator": "eq", "value": "Incident" }
                ],
                "branches": [],
                "actions": [
                    { "type": "edit_issue", "fields": { "priority": "High" } }
                ]
            }),
            is_enabled: true,
        }],
        sample_data: BlueprintSampleData {
            sprints: Vec::new(),
            issues: vec![
                BlueprintSampleIssue {
                    summary: "VPN gateway latency spike in EU-West".to_owned(),
                    issue_type_slug: "incident".to_owned(),
                    status_slug: "triaged".to_owned(),
                    priority_slug: "high".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: None,
                    epic_index: None,
                },
                BlueprintSampleIssue {
                    summary: "Provision laptop & SSO access for new engineer".to_owned(),
                    issue_type_slug: "service-request".to_owned(),
                    status_slug: "new".to_owned(),
                    priority_slug: "medium".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: None,
                    epic_index: None,
                },
                BlueprintSampleIssue {
                    summary: "Collect traceroute diagnostics from affected nodes".to_owned(),
                    issue_type_slug: "sub-task".to_owned(),
                    status_slug: "in-progress".to_owned(),
                    priority_slug: "high".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: Some(0),
                    epic_index: None,
                },
            ],
        },
    }
}

fn marketing_campaign() -> ProjectTemplateBlueprint {
    let statuses = make_statuses(&[
        ("Ideation", "ideation", StatusCategory::ToDo),
        ("Content Creation", "content-creation", StatusCategory::InProgress),
        ("Legal/Brand Review", "legal-brand-review", StatusCategory::InProgress),
        ("Scheduled", "scheduled", StatusCategory::InProgress),
        ("Live", "live", StatusCategory::Done),
    ]);
    let transitions = global_transitions_for(&statuses);
    let columns = columns_from_statuses(&statuses, &[]);

    ProjectTemplateBlueprint {
        key: "marketing_campaign".to_owned(),
        category: BlueprintCategory::Marketing,
        extra_categories: Vec::new(),
        name_key: "templates.marketing_campaign.name".to_owned(),
        description_key: "templates.marketing_campaign.description".to_owned(),
        display_name: "Marketing Campaign".to_owned(),
        display_description: "Plan multi-channel campaigns from ideation and brand review through launch.".to_owned(),
        icon: "megaphone".to_owned(),
        color: "#CD519D".to_owned(),
        base_template: ProjectTemplate::Kanban,
        enabled_views: views(&["board", "issues", "reports"]),
        issue_types: vec![it_epic(), it_task(), it_subtask()],
        workflow: BlueprintWorkflow {
            name: "Marketing Campaign Workflow".to_owned(),
            statuses,
            transitions,
        },
        board: BlueprintBoard {
            board_type: BoardType::Kanban,
            columns,
            quick_filters: default_quick_filters(),
        },
        custom_fields: vec![
            BlueprintCustomField {
                name: "Channel".to_owned(),
                field_key: "channel".to_owned(),
                field_type: CustomFieldType::MultiSelect,
                options: json!(["Email", "Social", "Blog", "Ads"]),
                is_required: false,
            },
            BlueprintCustomField {
                name: "Launch Date".to_owned(),
                field_key: "launch_date".to_owned(),
                field_type: CustomFieldType::Date,
                options: json!([]),
                is_required: false,
            },
        ],
        automation_presets: vec![BlueprintAutomationPreset {
            name: "Comment launch checklist when Scheduled".to_owned(),
            description: "Adds a pre-flight checklist comment when a campaign moves to Scheduled.".to_owned(),
            trigger_type: "issue_transitioned".to_owned(),
            trigger_config: json!({ "to_status_slug": "scheduled" }),
            rule_tree: json!({
                "conditions": [],
                "branches": [],
                "actions": [
                    { "type": "add_comment", "body": "Launch Checklist for {{issue.key}}:\n- UTM tracking verified\n- Brand assets approved\n- Publish window confirmed" }
                ]
            }),
            is_enabled: true,
        }],
        sample_data: BlueprintSampleData {
            sprints: Vec::new(),
            issues: vec![
                BlueprintSampleIssue {
                    summary: "Product Launch Campaign".to_owned(),
                    issue_type_slug: "epic".to_owned(),
                    status_slug: "content-creation".to_owned(),
                    priority_slug: "high".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: None,
                    epic_index: None,
                },
                BlueprintSampleIssue {
                    summary: "Draft launch announcement blog post".to_owned(),
                    issue_type_slug: "task".to_owned(),
                    status_slug: "legal-brand-review".to_owned(),
                    priority_slug: "high".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: None,
                    epic_index: Some(0),
                },
                BlueprintSampleIssue {
                    summary: "Create social media banner variants".to_owned(),
                    issue_type_slug: "sub-task".to_owned(),
                    status_slug: "ideation".to_owned(),
                    priority_slug: "medium".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: Some(1),
                    epic_index: None,
                },
            ],
        },
    }
}

fn recruitment_onboarding() -> ProjectTemplateBlueprint {
    let statuses = make_statuses(&[
        ("Applied", "applied", StatusCategory::ToDo),
        ("Screening", "screening", StatusCategory::InProgress),
        ("Technical Interview", "technical-interview", StatusCategory::InProgress),
        ("Offer", "offer", StatusCategory::InProgress),
        ("Onboarding", "onboarding", StatusCategory::Done),
    ]);
    let transitions = global_transitions_for(&statuses);
    let columns = columns_from_statuses(&statuses, &[]);

    ProjectTemplateBlueprint {
        key: "recruitment_onboarding".to_owned(),
        category: BlueprintCategory::HumanResources,
        extra_categories: Vec::new(),
        name_key: "templates.recruitment_onboarding.name".to_owned(),
        description_key: "templates.recruitment_onboarding.description".to_owned(),
        display_name: "Recruitment & Onboarding".to_owned(),
        display_description: "Manage candidate pipelines from screening through offer and onboarding checklists."
            .to_owned(),
        icon: "user-plus".to_owned(),
        color: "#008DA6".to_owned(),
        base_template: ProjectTemplate::Kanban,
        enabled_views: views(&["board", "issues"]),
        issue_types: vec![it_task(), it_subtask()],
        workflow: BlueprintWorkflow {
            name: "Recruitment Pipeline Workflow".to_owned(),
            statuses,
            transitions,
        },
        board: BlueprintBoard {
            board_type: BoardType::Kanban,
            columns,
            quick_filters: default_quick_filters(),
        },
        custom_fields: vec![
            BlueprintCustomField {
                name: "Candidate Role".to_owned(),
                field_key: "candidate_role".to_owned(),
                field_type: CustomFieldType::ShortText,
                options: json!([]),
                is_required: false,
            },
            BlueprintCustomField {
                name: "Hiring Manager".to_owned(),
                field_key: "hiring_manager".to_owned(),
                field_type: CustomFieldType::UserPicker,
                options: json!([]),
                is_required: false,
            },
        ],
        automation_presets: vec![BlueprintAutomationPreset {
            name: "Create onboarding sub-task checklist on Offer".to_owned(),
            description: "Creates equipment and account setup sub-tasks when a candidate reaches Offer.".to_owned(),
            trigger_type: "issue_transitioned".to_owned(),
            trigger_config: json!({ "to_status_slug": "offer" }),
            rule_tree: json!({
                "conditions": [],
                "branches": [],
                "actions": [
                    {
                        "type": "create_subtasks",
                        "subtasks": [
                            { "summary": "Provision workstation and email for {{issue.summary}}" },
                            { "summary": "Schedule Day-1 onboarding orientation for {{issue.summary}}" }
                        ]
                    }
                ]
            }),
            is_enabled: true,
        }],
        sample_data: BlueprintSampleData {
            sprints: Vec::new(),
            issues: vec![
                BlueprintSampleIssue {
                    summary: "Senior Rust Systems Engineer".to_owned(),
                    issue_type_slug: "task".to_owned(),
                    status_slug: "technical-interview".to_owned(),
                    priority_slug: "high".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: None,
                    epic_index: None,
                },
                BlueprintSampleIssue {
                    summary: "Product Designer (Design Systems)".to_owned(),
                    issue_type_slug: "task".to_owned(),
                    status_slug: "applied".to_owned(),
                    priority_slug: "medium".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: None,
                    epic_index: None,
                },
                BlueprintSampleIssue {
                    summary: "Schedule architecture panel interview".to_owned(),
                    issue_type_slug: "sub-task".to_owned(),
                    status_slug: "screening".to_owned(),
                    priority_slug: "medium".to_owned(),
                    story_points: None,
                    sprint_index: None,
                    parent_index: Some(0),
                    epic_index: None,
                },
            ],
        },
    }
}

fn blank() -> ProjectTemplateBlueprint {
    let statuses = make_statuses(&[
        ("To Do", "to-do", StatusCategory::ToDo),
        ("In Progress", "in-progress", StatusCategory::InProgress),
        ("Done", "done", StatusCategory::Done),
    ]);
    let transitions = global_transitions_for(&statuses);
    let columns = columns_from_statuses(&statuses, &[]);

    ProjectTemplateBlueprint {
        key: "blank".to_owned(),
        category: BlueprintCategory::Custom,
        extra_categories: Vec::new(),
        name_key: "templates.blank.name".to_owned(),
        description_key: "templates.blank.description".to_owned(),
        display_name: "Blank Project".to_owned(),
        display_description: "Start clean with the default workflow, standard issue types, and an empty board."
            .to_owned(),
        icon: "folder-kanban".to_owned(),
        color: "#626F86".to_owned(),
        base_template: ProjectTemplate::Kanban,
        enabled_views: views(&["board", "issues", "releases", "components", "reports"]),
        issue_types: vec![it_epic(), it_story(), it_task(), it_bug(), it_subtask()],
        workflow: BlueprintWorkflow {
            name: "Software Simplified Workflow".to_owned(),
            statuses,
            transitions,
        },
        board: BlueprintBoard {
            board_type: BoardType::Kanban,
            columns,
            quick_filters: default_quick_filters(),
        },
        custom_fields: Vec::new(),
        automation_presets: Vec::new(),
        sample_data: BlueprintSampleData::default(),
    }
}
