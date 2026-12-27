//! Jira-style business, service management, and nonprofit templates expressed as compact specs.
//!
//! Statuses and issue types are looked up by slug from shared catalogs so every template that reuses a
//! slug materializes the same organization-wide status category and issue type hierarchy.

use serde_json::{Value, json};

use super::{
    BlueprintAutomationPreset, BlueprintBoard, BlueprintCategory, BlueprintCustomField, BlueprintIssueType,
    BlueprintSampleData, BlueprintSampleIssue, BlueprintWorkflow, BlueprintWorkflowStatus, ProjectTemplateBlueprint,
    columns_from_statuses, default_quick_filters, global_transitions_for, it_bug, it_epic, it_story, it_subtask,
    it_task, make_statuses, views,
};
use crate::models::{BoardType, CustomFieldType, ProjectTemplate, StatusCategory};

use BlueprintCategory as Cat;
use CustomFieldType as Field;

const BUSINESS_VIEWS: &[&str] = &["board", "issues", "reports"];
/// Work items stay out of sight until someone turns their tabs on.
const DESIGN_VIEWS: &[&str] = &["designs", "docs"];
const DOCUMENT_VIEWS: &[&str] = &["docs", "designs"];
const SERVICE_VIEWS: &[&str] = &["board", "issues", "components", "reports"];

struct TemplateSpec {
    key: &'static str,
    category: BlueprintCategory,
    extra_categories: &'static [BlueprintCategory],
    name: &'static str,
    description: &'static str,
    icon: &'static str,
    color: &'static str,
    views: &'static [&'static str],
    issue_types: &'static [&'static str],
    workflow: &'static str,
    statuses: &'static [&'static str],
    wip: &'static [(&'static str, Option<i32>, Option<i32>)],
    custom_fields: Vec<BlueprintCustomField>,
    automation: Vec<BlueprintAutomationPreset>,
    samples: Vec<BlueprintSampleIssue>,
}

impl TemplateSpec {
    fn build(self) -> ProjectTemplateBlueprint {
        let status_specs: Vec<(&str, &str, StatusCategory)> = self
            .statuses
            .iter()
            .map(|slug| {
                let (name, category) = catalog_status(slug);
                (name, *slug, category)
            })
            .collect();
        let statuses: Vec<BlueprintWorkflowStatus> = make_statuses(&status_specs);
        let transitions = global_transitions_for(&statuses);
        let columns = columns_from_statuses(&statuses, self.wip);

        ProjectTemplateBlueprint {
            key: self.key.to_owned(),
            category: self.category,
            extra_categories: self.extra_categories.to_vec(),
            name_key: format!("templates.{}.name", self.key),
            description_key: format!("templates.{}.description", self.key),
            display_name: self.name.to_owned(),
            display_description: self.description.to_owned(),
            icon: self.icon.to_owned(),
            color: self.color.to_owned(),
            base_template: ProjectTemplate::Kanban,
            enabled_views: views(self.views),
            issue_types: self.issue_types.iter().map(|slug| catalog_issue_type(slug)).collect(),
            workflow: BlueprintWorkflow {
                name: self.workflow.to_owned(),
                statuses,
                transitions,
            },
            board: BlueprintBoard {
                board_type: BoardType::Kanban,
                columns,
                quick_filters: default_quick_filters(),
            },
            custom_fields: self.custom_fields,
            automation_presets: self.automation,
            sample_data: BlueprintSampleData {
                sprints: Vec::new(),
                issues: self.samples,
            },
        }
    }
}

/// The single source of truth for status names and categories used by catalog templates.
pub(super) fn catalog_status(slug: &str) -> (&'static str, StatusCategory) {
    use StatusCategory::{Done, InProgress, ToDo};
    match slug {
        "to-do" => ("To Do", ToDo),
        "new" => ("New", ToDo),
        "idea" => ("Idea", ToDo),
        "later" => ("Later", ToDo),
        "next" => ("Next", ToDo),
        "opportunity" => ("Opportunity", ToDo),
        "proposal" => ("Proposal", ToDo),
        "ideating" => ("Ideating", ToDo),
        "rfp-creation" => ("RFP Creation", ToDo),
        "claim" => ("Claim", ToDo),
        "for-review" => ("For Review", ToDo),
        "preparing-application" => ("Preparing Application", ToDo),
        "research" => ("Research", ToDo),
        "co-design" => ("Co-design", ToDo),
        "applications" => ("Applications", ToDo),
        "in-progress" => ("In Progress", InProgress),
        "in-review" => ("In Review", InProgress),
        "now" => ("Now", InProgress),
        "triaged" => ("Triaged", InProgress),
        "waiting-for-customer" => ("Waiting for Customer", InProgress),
        "pending" => ("Pending", InProgress),
        "approval" => ("Approval", InProgress),
        "doing" => ("Doing", InProgress),
        "needs-approval" => ("Needs Approval", InProgress),
        "draft" => ("Draft", InProgress),
        "drafting" => ("Drafting", InProgress),
        "second-review" => ("Second Review", InProgress),
        "approved" => ("Approved", InProgress),
        "ready-for-launch" => ("Ready for Launch", InProgress),
        "follow-up" => ("Follow-up", InProgress),
        "contract-sent" => ("Contract Sent", InProgress),
        "negotiation" => ("Negotiation", InProgress),
        "contacted" => ("Contacted", InProgress),
        "in-negotiation" => ("In Negotiation", InProgress),
        "feedback" => ("Feedback", InProgress),
        "planning" => ("Planning", InProgress),
        "preparing" => ("Preparing", InProgress),
        "proposal-sent" => ("Proposal Sent", InProgress),
        "response-received" => ("Response Received", InProgress),
        "evaluating" => ("Evaluating", InProgress),
        "content-development" => ("Content Development", InProgress),
        "qa" => ("QA", InProgress),
        "testing" => ("Testing", InProgress),
        "legal-review" => ("Legal Review", InProgress),
        "recommendation" => ("Recommendation", InProgress),
        "peer-review" => ("Peer Review", InProgress),
        "manager-review" => ("Manager Review", InProgress),
        "decision" => ("Decision", InProgress),
        "application-submitted" => ("Application Submitted", InProgress),
        "funds-received" => ("Funds Received", InProgress),
        "reporting" => ("Reporting", InProgress),
        "design" => ("Design", InProgress),
        "planned" => ("Planned", InProgress),
        "delivery" => ("Delivery", InProgress),
        "evaluation-learning" => ("Evaluation & Learning", InProgress),
        "engaged" => ("Engaged", InProgress),
        "budgeting" => ("Budgeting", InProgress),
        "budget-review" => ("Budget Review", InProgress),
        "screening" => ("Screening", InProgress),
        "interviewing" => ("Interviewing", InProgress),
        "interview-debrief" => ("Interview Debrief", InProgress),
        "offer-discussions" => ("Offer Discussions", InProgress),
        "done" => ("Done", Done),
        "resolved" => ("Resolved", Done),
        "closed" => ("Closed", Done),
        "completed" => ("Completed", Done),
        "cancelled" => ("Cancelled", Done),
        "rejected" => ("Rejected", Done),
        "published" => ("Published", Done),
        "launched" => ("Launched", Done),
        "closed-won" => ("Closed Won", Done),
        "closed-lost" => ("Closed Lost", Done),
        "won" => ("Won", Done),
        "lost" => ("Lost", Done),
        "done-approved" => ("Done - Approved", Done),
        "done-not-approved" => ("Done - Not Approved", Done),
        "purchased" => ("Purchased", Done),
        "created" => ("Created", Done),
        "decided" => ("Decided", Done),
        "delivered" => ("Delivered", Done),
        "unsuccessful" => ("Unsuccessful", Done),
        "not-doing" => ("Not Doing", Done),
        "funded" => ("Funded", Done),
        "no-go" => ("No Go", Done),
        "accepted" => ("Accepted", Done),
        other => panic!("unknown catalog status `{other}`"),
    }
}

/// The single source of truth for issue type look and hierarchy used by catalog templates.
pub(super) fn catalog_issue_type(slug: &str) -> BlueprintIssueType {
    let (name, icon, color, hierarchy_level) = match slug {
        "epic" => return it_epic(),
        "story" => return it_story(),
        "task" => return it_task(),
        "bug" => return it_bug(),
        "sub-task" => return it_subtask(),
        "workstream" => ("Workstream", "layers", "#904EE2", 2),
        "launch" => ("Launch", "rocket", "#E56910", 2),
        "document" => ("Document", "file-text", "#0C66E4", 2),
        "allocation" => ("Allocation", "wallet", "#1F845A", 2),
        "order" => ("Order", "shopping-cart", "#B65C02", 2),
        "asset" => ("Asset", "image", "#CD519D", 2),
        "policy" => ("Policy", "scroll-text", "#6E5DC6", 2),
        "campaign" => ("Campaign", "megaphone", "#943D73", 2),
        "vendor" => ("Vendor", "building", "#0055CC", 2),
        "claim" => ("Claim", "scale", "#C9372C", 2),
        "employee" => ("Employee", "user-round", "#22A06B", 2),
        "grant" => ("Grant", "piggy-bank", "#1F845A", 2),
        "program" => ("Program", "heart-handshake", "#E56910", 2),
        "role" => ("Role", "briefcase", "#0C66E4", 2),
        "budget-request" => ("Budget Request", "receipt", "#B65C02", 2),
        "lead" => ("Lead", "target", "#1F845A", 1),
        "customer" => ("Customer", "handshake", "#0C66E4", 1),
        "candidate" => ("Candidate", "user", "#22A06B", 1),
        "beneficiary" => ("Beneficiary", "users", "#E56910", 1),
        "idea" => ("Idea", "lightbulb", "#E2B203", 1),
        "improvement" => ("Improvement", "trending-up", "#1F845A", 1),
        "new-feature" => ("New Feature", "sparkles", "#22A06B", 1),
        "question" => ("Ask a Question", "message-circle-question-mark", "#0C66E4", 1),
        "emailed-request" => ("Emailed Request", "mail", "#626F86", 1),
        "service-request" => ("Service Request", "headphones", "#0C66E4", 1),
        "incident" => ("Incident", "alert-circle", "#C9372C", 1),
        "bug-report" => ("Bug Report", "bug", "#C9372C", 1),
        "feature-request" => ("Feature Request", "sparkles", "#22A06B", 1),
        "tech-support" => ("Technical Support", "life-buoy", "#0C66E4", 1),
        "system-problem" => ("System Problem", "server-crash", "#E56910", 1),
        "hardware-request" => ("Hardware Request", "monitor", "#0C66E4", 1),
        "software-request" => ("Software Request", "app-window", "#6554C0", 1),
        "asset-issue" => ("Asset Issue", "wrench", "#E56910", 1),
        "onboarding" => ("Employee Onboarding", "user-plus", "#22A06B", 1),
        "offboarding" => ("Employee Offboarding", "user-minus", "#626F86", 1),
        "hr-question" => ("HR Question", "message-circle-question-mark", "#6554C0", 1),
        "personal-details" => ("Update Personal Details", "id-card", "#0055CC", 1),
        "expense" => ("Expense Reimbursement", "receipt", "#1F845A", 1),
        "purchase-request" => ("Purchase Request", "shopping-cart", "#B65C02", 1),
        "invoice-query" => ("Invoice Query", "file-text", "#0C66E4", 1),
        "maintenance" => ("Maintenance Request", "wrench", "#E56910", 1),
        "office-move" => ("Office Move", "truck", "#6554C0", 1),
        "event-request" => ("Event Request", "calendar", "#0C66E4", 1),
        "safety-incident" => ("Safety Incident", "hard-hat", "#C9372C", 1),
        "contract-review" => ("Contract Review", "file-pen", "#0C66E4", 1),
        "compliance-concern" => ("Compliance Concern", "shield-x", "#E56910", 1),
        "data-breach" => ("Privacy or Data Breach", "lock", "#C9372C", 1),
        other => panic!("unknown catalog issue type `{other}`"),
    };
    BlueprintIssueType {
        name: name.to_owned(),
        slug: slug.to_owned(),
        icon: icon.to_owned(),
        color: color.to_owned(),
        hierarchy_level,
        is_subtask: false,
    }
}

fn field(name: &str, field_key: &str, field_type: CustomFieldType, options: &[&str]) -> BlueprintCustomField {
    BlueprintCustomField {
        name: name.to_owned(),
        field_key: field_key.to_owned(),
        field_type,
        options: json!(options),
        is_required: false,
    }
}

fn issue(summary: &str, issue_type_slug: &str, status_slug: &str, priority_slug: &str) -> BlueprintSampleIssue {
    BlueprintSampleIssue {
        summary: summary.to_owned(),
        issue_type_slug: issue_type_slug.to_owned(),
        status_slug: status_slug.to_owned(),
        priority_slug: priority_slug.to_owned(),
        story_points: None,
        sprint_index: None,
        parent_index: None,
        epic_index: None,
    }
}

impl BlueprintSampleIssue {
    fn in_epic(mut self, index: usize) -> Self {
        self.epic_index = Some(index);
        self
    }

    fn sub_of(mut self, index: usize) -> Self {
        self.parent_index = Some(index);
        self
    }
}

fn rule(
    name: &str,
    description: &str,
    trigger_type: &str,
    trigger_config: Value,
    rule_tree: Value,
) -> BlueprintAutomationPreset {
    BlueprintAutomationPreset {
        name: name.to_owned(),
        description: description.to_owned(),
        trigger_type: trigger_type.to_owned(),
        trigger_config,
        rule_tree,
        is_enabled: true,
    }
}

fn when_entering(
    name: &str,
    description: &str,
    status_slug: &str,
    conditions: Value,
    actions: Value,
) -> BlueprintAutomationPreset {
    rule(
        name,
        description,
        "issue_transitioned",
        json!({ "to_status_slug": status_slug }),
        json!({ "conditions": conditions, "branches": [], "actions": actions }),
    )
}

fn when_created(name: &str, description: &str, conditions: Value, actions: Value) -> BlueprintAutomationPreset {
    rule(
        name,
        description,
        "issue_created",
        json!({}),
        json!({ "conditions": conditions, "branches": [], "actions": actions }),
    )
}

fn comment(body: &str) -> Value {
    json!({ "type": "add_comment", "body": body })
}

fn type_is(name: &str) -> Value {
    json!({ "type": "issue_fields", "field": "issue_type", "operator": "eq", "value": name })
}

fn unassigned() -> Value {
    json!({ "type": "user_condition", "user_field": "assignee", "check": "is_empty" })
}

fn balanced_assign() -> Value {
    json!({ "type": "assign", "mode": "balanced_workload" })
}

fn add_labels(labels: &[&str]) -> Value {
    json!({ "type": "edit_issue", "fields": { "labels": labels } })
}

fn set_priority(priority: &str) -> Value {
    json!({ "type": "edit_issue", "fields": { "priority": priority } })
}

fn subtasks(summaries: &[&str]) -> Value {
    let items: Vec<Value> = summaries.iter().map(|s| json!({ "summary": s })).collect();
    json!({ "type": "create_subtasks", "subtasks": items })
}

// --- Software & product ---------------------------------------------------------------------------

pub(super) fn dev_requests() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "dev_requests",
        category: Cat::Software,
        extra_categories: &[Cat::ServiceManagement],
        name: "Development Requests",
        description: "Collect bug reports, feature requests, and support questions for engineering in one queue.",
        icon: "inbox",
        color: "#0C66E4",
        views: SERVICE_VIEWS,
        issue_types: &[
            "bug-report",
            "feature-request",
            "tech-support",
            "system-problem",
            "sub-task",
        ],
        workflow: "Development Request Workflow",
        statuses: &["new", "triaged", "in-progress", "waiting-for-customer", "resolved"],
        wip: &[("in-progress", None, Some(5))],
        custom_fields: vec![
            field(
                "Urgency",
                "urgency",
                Field::SingleSelect,
                &["Critical", "High", "Normal", "Low"],
            ),
            field("Affected Service", "affected_service", Field::ShortText, &[]),
        ],
        automation: vec![when_created(
            "Escalate system problems",
            "Raises priority and urgency when someone reports a system problem.",
            json!([type_is("System Problem")]),
            json!([{ "type": "edit_issue", "fields": { "priority": "High", "custom_fields": { "urgency": "High" } } }]),
        )],
        samples: vec![
            issue(
                "Checkout API returns 502 during peak traffic",
                "system-problem",
                "triaged",
                "highest",
            ),
            issue(
                "Export board as CSV with custom fields",
                "feature-request",
                "new",
                "medium",
            ),
            issue(
                "Password reset email lands in spam",
                "bug-report",
                "in-progress",
                "high",
            ),
            issue("Check SPF and DKIM records", "sub-task", "in-progress", "medium").sub_of(2),
        ],
    }
    .build()
}

pub(super) fn product_roadmap() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "product_roadmap",
        category: Cat::ProductManagement,
        extra_categories: &[Cat::Software],
        name: "Product Roadmap",
        description: "Plan epics by quarter, track delivery progress, and share a clear roadmap with stakeholders.",
        icon: "map",
        color: "#6E5DC6",
        views: &["board", "issues", "releases", "reports"],
        issue_types: &["epic", "story", "task", "sub-task"],
        workflow: "Product Roadmap Workflow",
        statuses: &["to-do", "in-progress", "in-review", "done"],
        wip: &[],
        custom_fields: vec![
            field("Target Quarter", "target_quarter", Field::ShortText, &[]),
            field("Impact Score", "impact_score", Field::Number, &[]),
        ],
        automation: vec![when_entering(
            "Assign work when it starts",
            "Assigns unassigned roadmap items using balanced workload when they move to In Progress.",
            "in-progress",
            json!([unassigned()]),
            json!([balanced_assign()]),
        )],
        samples: vec![
            issue("Self-serve onboarding", "epic", "in-progress", "high"),
            issue("Guided setup checklist", "story", "in-progress", "high").in_epic(0),
            issue("Usage analytics for admins", "story", "to-do", "medium").in_epic(0),
            issue("Write onboarding copy", "sub-task", "in-review", "medium").sub_of(1),
        ],
    }
    .build()
}

pub(super) fn prioritization() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "prioritization",
        category: Cat::ProductManagement,
        extra_categories: &[],
        name: "Prioritization",
        description: "Score ideas by impact and effort, then sort them into Now, Next, and Later.",
        icon: "list-ordered",
        color: "#E2B203",
        views: BUSINESS_VIEWS,
        issue_types: &["idea", "task", "sub-task"],
        workflow: "Now Next Later Workflow",
        statuses: &["later", "next", "now", "done"],
        wip: &[("now", None, Some(5))],
        custom_fields: vec![
            field("Impact Score", "impact_score", Field::Number, &[]),
            field("Effort Score", "effort_score", Field::Number, &[]),
            field(
                "Confidence",
                "confidence",
                Field::SingleSelect,
                &["Low", "Medium", "High"],
            ),
        ],
        automation: vec![when_entering(
            "Label committed ideas",
            "Adds the 'committed' label when an idea moves to Now.",
            "now",
            json!([]),
            json!([add_labels(&["committed"])]),
        )],
        samples: vec![
            issue("Offline mode for mobile", "idea", "next", "medium"),
            issue("Bulk edit from the issue list", "idea", "now", "high"),
            issue("Dark mode for email digests", "idea", "later", "low"),
            issue("Validate demand with 5 customers", "task", "now", "medium"),
        ],
    }
    .build()
}

// --- Service management ---------------------------------------------------------------------------

pub(super) fn general_service() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "general_service",
        category: Cat::ServiceManagement,
        extra_categories: &[Cat::Operations],
        name: "General Service Management",
        description: "Receive questions and requests from any team, triage them, and resolve them on one board.",
        icon: "headphones",
        color: "#1F845A",
        views: SERVICE_VIEWS,
        issue_types: &["question", "emailed-request", "service-request", "sub-task"],
        workflow: "General Service Workflow",
        statuses: &["to-do", "pending", "in-progress", "done"],
        wip: &[],
        custom_fields: vec![
            field(
                "Urgency",
                "urgency",
                Field::SingleSelect,
                &["Critical", "High", "Normal", "Low"],
            ),
            field("Requester Email", "requester_email", Field::ShortText, &[]),
        ],
        automation: vec![when_created(
            "Route new requests",
            "Assigns every new unassigned request using balanced workload.",
            json!([unassigned()]),
            json!([balanced_assign()]),
        )],
        samples: vec![
            issue(
                "How do I request access to the finance dashboard?",
                "question",
                "to-do",
                "medium",
            ),
            issue(
                "Desk booking system shows the wrong floor",
                "service-request",
                "in-progress",
                "high",
            ),
            issue(
                "Fwd: Badge not working at the main entrance",
                "emailed-request",
                "pending",
                "medium",
            ),
        ],
    }
    .build()
}

pub(super) fn it_asset_management() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "it_asset_management",
        category: Cat::It,
        extra_categories: &[Cat::ServiceManagement],
        name: "IT Asset Management",
        description: "Track hardware and software requests, approvals, and asset issues across their lifecycle.",
        icon: "monitor",
        color: "#0055CC",
        views: SERVICE_VIEWS,
        issue_types: &["hardware-request", "software-request", "asset-issue", "sub-task"],
        workflow: "IT Asset Workflow",
        statuses: &["new", "approval", "in-progress", "resolved"],
        wip: &[],
        custom_fields: vec![
            field("Asset Tag", "asset_tag", Field::ShortText, &[]),
            field(
                "Asset Type",
                "asset_type",
                Field::SingleSelect,
                &["Laptop", "Monitor", "Phone", "Software license"],
            ),
        ],
        automation: vec![when_entering(
            "Remind to update the asset register",
            "Adds a reminder to record the asset tag when a request is resolved.",
            "resolved",
            json!([]),
            json!([comment(
                "{{issue.key}} is resolved. Record the asset tag and owner in the asset register."
            )]),
        )],
        samples: vec![
            issue(
                "New laptop for incoming designer",
                "hardware-request",
                "approval",
                "high",
            ),
            issue("Figma seat for marketing team", "software-request", "new", "medium"),
            issue(
                "Docking station drops external monitor",
                "asset-issue",
                "in-progress",
                "medium",
            ),
            issue("Swap faulty docking station", "sub-task", "in-progress", "medium").sub_of(2),
        ],
    }
    .build()
}

pub(super) fn hr_service() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "hr_service",
        category: Cat::HumanResources,
        extra_categories: &[Cat::ServiceManagement],
        name: "HR Service Management",
        description: "Handle onboarding, offboarding, and employee questions with consistent checklists.",
        icon: "user-round-cog",
        color: "#22A06B",
        views: SERVICE_VIEWS,
        issue_types: &[
            "onboarding",
            "offboarding",
            "hr-question",
            "personal-details",
            "sub-task",
        ],
        workflow: "HR Service Workflow",
        statuses: &["new", "in-progress", "waiting-for-customer", "resolved"],
        wip: &[],
        custom_fields: vec![
            field(
                "Department",
                "department",
                Field::SingleSelect,
                &["Engineering", "Operations", "Finance", "People"],
            ),
            field("Employment Date", "employment_date", Field::Date, &[]),
        ],
        automation: vec![when_created(
            "Onboarding checklist",
            "Creates the standard onboarding sub-tasks for every new onboarding request.",
            json!([type_is("Employee Onboarding")]),
            json!([subtasks(&[
                "Prepare equipment for {{issue.summary}}",
                "Create accounts for {{issue.summary}}",
                "Schedule first-day orientation for {{issue.summary}}",
            ])]),
        )],
        samples: vec![
            issue(
                "Onboard Minh Tran (Backend Engineer)",
                "onboarding",
                "in-progress",
                "high",
            ),
            issue(
                "How many parental leave days do I have?",
                "hr-question",
                "new",
                "medium",
            ),
            issue(
                "Update bank account details",
                "personal-details",
                "waiting-for-customer",
                "low",
            ),
            issue("Order laptop and badge", "sub-task", "in-progress", "medium").sub_of(0),
        ],
    }
    .build()
}

pub(super) fn finance_service() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "finance_service",
        category: Cat::Finance,
        extra_categories: &[Cat::ServiceManagement],
        name: "Finance Service Management",
        description: "Process reimbursements, purchase requests, and invoice questions with approval steps.",
        icon: "landmark",
        color: "#1F845A",
        views: SERVICE_VIEWS,
        issue_types: &["expense", "purchase-request", "invoice-query", "sub-task"],
        workflow: "Finance Service Workflow",
        statuses: &["new", "approval", "in-progress", "resolved"],
        wip: &[],
        custom_fields: vec![
            field("Amount", "amount", Field::Number, &[]),
            field("Cost Center", "cost_center", Field::ShortText, &[]),
        ],
        automation: vec![when_created(
            "Flag large amounts",
            "Labels requests above 5,000 so they get a second approval.",
            json!([{ "type": "issue_fields", "field_key": "amount", "operator": "gt", "value": 5000 }]),
            json!([add_labels(&["needs-second-approval"])]),
        )],
        samples: vec![
            issue(
                "Reimburse conference travel to Singapore",
                "expense",
                "approval",
                "medium",
            ),
            issue("Purchase 10 standing desks", "purchase-request", "new", "medium"),
            issue("Invoice INV-2041 charged twice", "invoice-query", "in-progress", "high"),
        ],
    }
    .build()
}

pub(super) fn facilities_service() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "facilities_service",
        category: Cat::Facilities,
        extra_categories: &[Cat::ServiceManagement],
        name: "Facilities Service Management",
        description: "Manage maintenance, office moves, event space, and workplace safety incidents.",
        icon: "building",
        color: "#B65C02",
        views: SERVICE_VIEWS,
        issue_types: &[
            "maintenance",
            "office-move",
            "event-request",
            "safety-incident",
            "sub-task",
        ],
        workflow: "Facilities Workflow",
        statuses: &["new", "triaged", "in-progress", "resolved"],
        wip: &[],
        custom_fields: vec![
            field("Location", "location", Field::ShortText, &[]),
            field(
                "Urgency",
                "urgency",
                Field::SingleSelect,
                &["Critical", "High", "Normal", "Low"],
            ),
        ],
        automation: vec![when_created(
            "Prioritize safety incidents",
            "Sets the highest priority on every new workplace safety incident.",
            json!([type_is("Safety Incident")]),
            json!([set_priority("Highest")]),
        )],
        samples: vec![
            issue(
                "Air conditioning broken in meeting room 3B",
                "maintenance",
                "triaged",
                "high",
            ),
            issue("Move design team to the 5th floor", "office-move", "new", "medium"),
            issue(
                "Wet floor near the pantry without a sign",
                "safety-incident",
                "in-progress",
                "highest",
            ),
        ],
    }
    .build()
}

pub(super) fn legal_service() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "legal_service",
        category: Cat::Legal,
        extra_categories: &[Cat::ServiceManagement],
        name: "Legal Service Management",
        description: "Take in contract reviews, compliance concerns, and privacy incidents with clear ownership.",
        icon: "scale",
        color: "#6E5DC6",
        views: SERVICE_VIEWS,
        issue_types: &["contract-review", "compliance-concern", "data-breach", "sub-task"],
        workflow: "Legal Service Workflow",
        statuses: &["new", "legal-review", "in-progress", "resolved"],
        wip: &[],
        custom_fields: vec![
            field("Counterparty", "counterparty", Field::ShortText, &[]),
            field("Urgency", "urgency", Field::SingleSelect, &["Critical", "High", "Normal", "Low"]),
        ],
        automation: vec![when_created(
            "Escalate privacy incidents",
            "Sets the highest priority and adds a response checklist to privacy or data breach reports.",
            json!([type_is("Privacy or Data Breach")]),
            json!([
                set_priority("Highest"),
                comment("Breach response for {{issue.key}}:\n- Contain the exposure\n- Assess affected data\n- Decide on regulator notification within 72 hours"),
            ]),
        )],
        samples: vec![
            issue("Review MSA with Northwind Logistics", "contract-review", "legal-review", "high"),
            issue("Marketing emails missing unsubscribe link", "compliance-concern", "new", "medium"),
            issue("Customer export shared to the wrong workspace", "data-breach", "in-progress", "highest"),
        ],
    }
    .build()
}

// --- Work management ------------------------------------------------------------------------------

pub(super) fn personal_task_planner() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "personal_task_planner",
        category: Cat::Personal,
        extra_categories: &[],
        name: "Personal Task Planner",
        description: "Organize your own to-dos, focus on what matters today, and keep track of what is done.",
        icon: "list-checks",
        color: "#00B8D9",
        views: &["board", "issues"],
        issue_types: &["task", "sub-task"],
        workflow: "Personal Planner Workflow",
        statuses: &["to-do", "in-progress", "done"],
        wip: &[("in-progress", None, Some(3))],
        custom_fields: vec![field(
            "Effort Size",
            "effort_size",
            Field::SingleSelect,
            &["S", "M", "L"],
        )],
        automation: vec![when_created(
            "Mark urgent tasks as focus",
            "Adds the 'focus' label to tasks created with the highest priority.",
            json!([{ "type": "issue_fields", "field": "priority", "operator": "eq", "value": "Highest" }]),
            json!([add_labels(&["focus"])]),
        )],
        samples: vec![
            issue("Renew passport", "task", "to-do", "high"),
            issue("Plan weekend trip", "task", "in-progress", "medium"),
            issue("Book hotel", "sub-task", "done", "medium").sub_of(1),
        ],
    }
    .build()
}

pub(super) fn project_approvals() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "project_approvals",
        category: Cat::WorkManagement,
        extra_categories: &[Cat::Marketing],
        name: "Project Approvals",
        description: "Route work through an explicit approval step so nothing ships without sign-off.",
        icon: "badge-check",
        color: "#0052CC",
        views: BUSINESS_VIEWS,
        issue_types: &["workstream", "task", "sub-task"],
        workflow: "Approval Workflow",
        statuses: &["to-do", "doing", "needs-approval", "done", "not-doing"],
        wip: &[],
        custom_fields: vec![
            field("Approval Owner", "approval_owner", Field::UserPicker, &[]),
            field("Approval Deadline", "approval_deadline", Field::Date, &[]),
        ],
        automation: vec![when_entering(
            "Request approval",
            "Asks the approver to review when work moves to Needs Approval.",
            "needs-approval",
            json!([]),
            json!([comment(
                "{{issue.key}} is waiting for approval. Approve it by moving it to Done."
            )]),
        )],
        samples: vec![
            issue("Website refresh", "workstream", "doing", "high"),
            issue("Homepage hero copy", "task", "needs-approval", "high").in_epic(0),
            issue("Pricing page layout", "task", "to-do", "medium").in_epic(0),
            issue("Collect legal comments", "sub-task", "doing", "medium").sub_of(1),
        ],
    }
    .build()
}

// --- Marketing & design ---------------------------------------------------------------------------

pub(super) fn go_to_market() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "go_to_market",
        category: Cat::Marketing,
        extra_categories: &[Cat::ProductManagement],
        name: "Go-to-Market",
        description: "Coordinate launch readiness across product, marketing, and sales from plan to launch day.",
        icon: "rocket",
        color: "#E56910",
        views: BUSINESS_VIEWS,
        issue_types: &["launch", "task", "sub-task"],
        workflow: "Go-to-Market Workflow",
        statuses: &["to-do", "in-progress", "ready-for-launch", "launched"],
        wip: &[],
        custom_fields: vec![
            field("Launch Date", "launch_date", Field::Date, &[]),
            field("Launch Tier", "launch_tier", Field::SingleSelect, &["Tier 1", "Tier 2", "Tier 3"]),
        ],
        automation: vec![when_entering(
            "Launch readiness checklist",
            "Adds a go/no-go checklist when an item is ready for launch.",
            "ready-for-launch",
            json!([]),
            json!([comment("Go/no-go for {{issue.key}}:\n- Release notes published\n- Sales enablement done\n- Support team briefed")]),
        )],
        samples: vec![
            issue("Launch: AI meeting notes", "launch", "in-progress", "high"),
            issue("Write launch blog post", "task", "ready-for-launch", "high").in_epic(0),
            issue("Sales enablement deck", "task", "in-progress", "medium").in_epic(0),
            issue("Record demo video", "sub-task", "to-do", "medium").sub_of(2),
        ],
    }
    .build()
}

pub(super) fn content_management() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "content_management",
        category: Cat::Marketing,
        extra_categories: &[],
        name: "Content Management",
        description: "Move articles, videos, and social posts from draft through review to publication.",
        icon: "newspaper",
        color: "#CD519D",
        views: BUSINESS_VIEWS,
        issue_types: &["asset", "task", "sub-task"],
        workflow: "Content Workflow",
        statuses: &["to-do", "draft", "in-review", "approved", "published"],
        wip: &[("in-review", None, Some(4))],
        custom_fields: vec![
            field(
                "Channel",
                "channel",
                Field::MultiSelect,
                &["Email", "Social", "Blog", "Ads"],
            ),
            field("Publish Date", "publish_date", Field::Date, &[]),
        ],
        automation: vec![when_entering(
            "Promote published content",
            "Reminds the team to share content once it is published.",
            "published",
            json!([]),
            json!([comment(
                "{{issue.key}} is live. Share it on social channels and add it to the newsletter."
            )]),
        )],
        samples: vec![
            issue("Customer story: Acme Logistics", "asset", "draft", "high"),
            issue("Interview the customer champion", "task", "approved", "medium").in_epic(0),
            issue("Draft the case study", "task", "in-review", "medium").in_epic(0),
            issue("Pick header photo", "sub-task", "to-do", "low").sub_of(2),
        ],
    }
    .build()
}

pub(super) fn email_campaign() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "email_campaign",
        category: Cat::Marketing,
        extra_categories: &[],
        name: "Email Marketing Campaign",
        description: "Plan, write, test, and send email campaigns with QA and approval before launch.",
        icon: "mail",
        color: "#943D73",
        views: BUSINESS_VIEWS,
        issue_types: &["campaign", "task", "sub-task"],
        workflow: "Email Campaign Workflow",
        statuses: &["ideating", "content-development", "qa", "in-review", "testing", "approved", "launched"],
        wip: &[],
        custom_fields: vec![
            field("Audience Segment", "audience_segment", Field::ShortText, &[]),
            field("Send Date", "send_date", Field::Date, &[]),
        ],
        automation: vec![when_entering(
            "Email QA checklist",
            "Adds a QA checklist when an email moves to QA.",
            "qa",
            json!([]),
            json!([comment("Email QA for {{issue.key}}:\n- Links and UTM tags work\n- Renders on mobile and dark mode\n- Unsubscribe link present")]),
        )],
        samples: vec![
            issue("Spring product newsletter", "campaign", "content-development", "high"),
            issue("Write subject line variants", "task", "qa", "medium").in_epic(0),
            issue("Build email template", "task", "testing", "medium").in_epic(0),
            issue("Send test to seed list", "sub-task", "ideating", "low").sub_of(2),
        ],
    }
    .build()
}

pub(super) fn event_planning() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "event_planning",
        category: Cat::Marketing,
        extra_categories: &[Cat::WorkManagement],
        name: "Event Planning",
        description: "Organize venues, speakers, promotion, and logistics for events of any size.",
        icon: "calendar-days",
        color: "#0C66E4",
        views: BUSINESS_VIEWS,
        issue_types: &["workstream", "task", "sub-task"],
        workflow: "Event Planning Workflow",
        statuses: &["ideating", "planning", "in-review", "done"],
        wip: &[],
        custom_fields: vec![
            field("Event Date", "event_date", Field::Date, &[]),
            field("Venue", "venue", Field::ShortText, &[]),
            field("Expected Attendees", "expected_attendees", Field::Number, &[]),
        ],
        automation: vec![when_entering(
            "Logistics sub-tasks",
            "Creates logistics sub-tasks when a task moves into Planning.",
            "planning",
            json!([type_is("Task")]),
            json!([subtasks(&[
                "Confirm budget for {{issue.summary}}",
                "Assign an owner for {{issue.summary}}"
            ])]),
        )],
        samples: vec![
            issue("Customer summit 2027", "workstream", "planning", "high"),
            issue("Book the venue", "task", "in-review", "high").in_epic(0),
            issue("Confirm keynote speakers", "task", "ideating", "medium").in_epic(0),
            issue("Compare three venue quotes", "sub-task", "planning", "medium").sub_of(1),
        ],
    }
    .build()
}

pub(super) fn marketing_asset_creation() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "marketing_asset_creation",
        category: Cat::Design,
        extra_categories: &[Cat::Marketing],
        name: "Marketing Asset Creation",
        description: "Request, draft, review, and approve banners, videos, and copy for every channel.",
        icon: "image",
        color: "#CD519D",
        views: BUSINESS_VIEWS,
        issue_types: &["asset", "task", "sub-task"],
        workflow: "Asset Creation Workflow",
        statuses: &["to-do", "drafting", "in-review", "approved", "created"],
        wip: &[("in-review", None, Some(4))],
        custom_fields: vec![
            field(
                "Asset Format",
                "asset_format",
                Field::SingleSelect,
                &["Image", "Video", "Copy", "Deck"],
            ),
            field("Figma URL", "figma_url", Field::Url, &[]),
        ],
        automation: vec![when_entering(
            "Export checklist on approval",
            "Adds an export checklist when an asset is approved.",
            "approved",
            json!([]),
            json!([comment(
                "{{issue.key}} is approved. Export final files in every size and attach them before closing."
            )]),
        )],
        samples: vec![
            issue("Q3 paid social kit", "asset", "drafting", "high"),
            issue("LinkedIn carousel", "task", "in-review", "medium").in_epic(0),
            issue("Instagram story set", "task", "to-do", "medium").in_epic(0),
            issue("Resize for 9:16", "sub-task", "drafting", "low").sub_of(1),
        ],
    }
    .build()
}

// --- Sales ----------------------------------------------------------------------------------------

pub(super) fn sales_pipeline() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "sales_pipeline",
        category: Cat::Sales,
        extra_categories: &[],
        name: "Sales Pipeline",
        description: "Track deals from first contact to contract, and see what is won or lost at a glance.",
        icon: "handshake",
        color: "#1F845A",
        views: BUSINESS_VIEWS,
        issue_types: &["lead", "customer"],
        workflow: "Sales Pipeline Workflow",
        statuses: &[
            "new",
            "follow-up",
            "contract-sent",
            "negotiation",
            "closed-won",
            "closed-lost",
        ],
        wip: &[],
        custom_fields: vec![
            field("Deal Value", "deal_value", Field::Number, &[]),
            field("Expected Close Date", "expected_close_date", Field::Date, &[]),
            field("Company", "company", Field::ShortText, &[]),
        ],
        automation: vec![when_entering(
            "Celebrate won deals",
            "Labels won deals and reminds the owner to hand them over to customer success.",
            "closed-won",
            json!([]),
            json!([
                add_labels(&["won"]),
                comment("{{issue.key}} is won. Hand the account over to customer success."),
            ]),
        )],
        samples: vec![
            issue("Globex: 200-seat rollout", "lead", "negotiation", "high"),
            issue("Initech: pilot for support team", "lead", "follow-up", "medium"),
            issue("Umbrella Corp renewal", "customer", "contract-sent", "high"),
        ],
    }
    .build()
}

pub(super) fn sales_lead_tracking() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "sales_lead_tracking",
        category: Cat::Sales,
        extra_categories: &[],
        name: "Sales Lead Tracking",
        description: "Capture leads, log outreach, and follow every opportunity until it is won or lost.",
        icon: "target",
        color: "#22A06B",
        views: BUSINESS_VIEWS,
        issue_types: &["lead", "task", "sub-task"],
        workflow: "Lead Tracking Workflow",
        statuses: &[
            "opportunity",
            "contacted",
            "in-progress",
            "in-negotiation",
            "won",
            "lost",
        ],
        wip: &[],
        custom_fields: vec![
            field(
                "Lead Source",
                "lead_source",
                Field::SingleSelect,
                &["Website", "Referral", "Event", "Outbound"],
            ),
            field("Deal Value", "deal_value", Field::Number, &[]),
        ],
        automation: vec![when_created(
            "Assign new leads",
            "Assigns every new unassigned lead using balanced workload.",
            json!([unassigned(), type_is("Lead")]),
            json!([balanced_assign()]),
        )],
        samples: vec![
            issue("Hooli: inbound demo request", "lead", "contacted", "high"),
            issue("Pied Piper: referral from partner", "lead", "opportunity", "medium"),
            issue("Send pricing proposal", "sub-task", "in-progress", "high").sub_of(0),
        ],
    }
    .build()
}

// --- Human resources ------------------------------------------------------------------------------

pub(super) fn recruitment_tracking() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "recruitment_tracking",
        category: Cat::HumanResources,
        extra_categories: &[],
        name: "Recruitment Tracking",
        description: "Group candidates under each open role and move them from application to offer.",
        icon: "user-search",
        color: "#008DA6",
        views: BUSINESS_VIEWS,
        issue_types: &["role", "candidate", "sub-task"],
        workflow: "Recruitment Workflow",
        statuses: &[
            "applications",
            "screening",
            "interviewing",
            "interview-debrief",
            "offer-discussions",
            "accepted",
            "rejected",
        ],
        wip: &[],
        custom_fields: vec![
            field("Hiring Manager", "hiring_manager", Field::UserPicker, &[]),
            field(
                "Candidate Source",
                "candidate_source",
                Field::SingleSelect,
                &["Referral", "Job board", "LinkedIn", "Agency"],
            ),
        ],
        automation: vec![when_entering(
            "Prepare the offer",
            "Creates offer preparation sub-tasks when a candidate reaches Offer Discussions.",
            "offer-discussions",
            json!([type_is("Candidate")]),
            json!([subtasks(&[
                "Check references for {{issue.summary}}",
                "Draft offer letter for {{issue.summary}}"
            ])]),
        )],
        samples: vec![
            issue("Senior Product Designer", "role", "interviewing", "high"),
            issue("Linh Nguyen", "candidate", "interview-debrief", "high").in_epic(0),
            issue("Alex Morgan", "candidate", "screening", "medium").in_epic(0),
            issue("Collect panel feedback", "sub-task", "interview-debrief", "medium").sub_of(1),
        ],
    }
    .build()
}

pub(super) fn employee_review() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "employee_review",
        category: Cat::HumanResources,
        extra_categories: &[],
        name: "Employee Review",
        description: "Run review cycles with self, peer, and manager reviews before delivering feedback.",
        icon: "clipboard-check",
        color: "#22A06B",
        views: BUSINESS_VIEWS,
        issue_types: &["employee", "task", "sub-task"],
        workflow: "Employee Review Workflow",
        statuses: &["for-review", "peer-review", "manager-review", "decision", "delivered"],
        wip: &[],
        custom_fields: vec![
            field("Review Period", "review_period", Field::ShortText, &[]),
            field(
                "Performance Rating",
                "performance_rating",
                Field::SingleSelect,
                &["Exceeds", "Meets", "Below"],
            ),
        ],
        automation: vec![when_entering(
            "Manager review reminder",
            "Reminds the manager to complete their review.",
            "manager-review",
            json!([]),
            json!([comment(
                "Peer feedback for {{issue.key}} is in. Please complete the manager review and rating."
            )]),
        )],
        samples: vec![
            issue("Jordan Lee: H2 review", "employee", "peer-review", "medium"),
            issue("Collect peer feedback", "task", "peer-review", "medium").in_epic(0),
            issue("Self-assessment", "task", "for-review", "medium").in_epic(0),
            issue("Remind two peers", "sub-task", "for-review", "low").sub_of(1),
        ],
    }
    .build()
}

pub(super) fn policy_management() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "policy_management",
        category: Cat::HumanResources,
        extra_categories: &[Cat::Legal],
        name: "Policy Management",
        description: "Draft, review, approve, and publish company policies with clear owners and review dates.",
        icon: "scroll-text",
        color: "#6E5DC6",
        views: BUSINESS_VIEWS,
        issue_types: &["policy", "task", "sub-task"],
        workflow: "Policy Workflow",
        statuses: &["proposal", "drafting", "in-review", "approved", "published"],
        wip: &[],
        custom_fields: vec![
            field("Policy Owner", "policy_owner", Field::UserPicker, &[]),
            field("Effective Date", "effective_date", Field::Date, &[]),
            field(
                "Review Cycle",
                "review_cycle",
                Field::SingleSelect,
                &["Quarterly", "Biannual", "Annual"],
            ),
        ],
        automation: vec![when_entering(
            "Announce published policies",
            "Reminds the owner to announce the policy and collect acknowledgements.",
            "published",
            json!([]),
            json!([comment(
                "{{issue.key}} is published. Announce it to employees and track acknowledgements."
            )]),
        )],
        samples: vec![
            issue("Remote work policy", "policy", "drafting", "high"),
            issue("Benchmark peer companies", "task", "approved", "medium").in_epic(0),
            issue("Draft eligibility section", "task", "in-review", "medium").in_epic(0),
            issue("Legal wording check", "sub-task", "drafting", "medium").sub_of(2),
        ],
    }
    .build()
}

// --- Finance & operations -------------------------------------------------------------------------

pub(super) fn budget_planning() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "budget_planning",
        category: Cat::Finance,
        extra_categories: &[],
        name: "Budget Planning",
        description: "Collect budget allocations, gather feedback, and record which ones are approved.",
        icon: "wallet",
        color: "#1F845A",
        views: BUSINESS_VIEWS,
        issue_types: &["allocation", "task", "sub-task"],
        workflow: "Budget Planning Workflow",
        statuses: &[
            "to-do",
            "in-progress",
            "feedback",
            "approval",
            "done-approved",
            "done-not-approved",
        ],
        wip: &[],
        custom_fields: vec![
            field("Budget Amount", "budget_amount", Field::Number, &[]),
            field("Cost Center", "cost_center", Field::ShortText, &[]),
            field("Fiscal Period", "fiscal_period", Field::ShortText, &[]),
        ],
        automation: vec![when_entering(
            "Label approved budgets",
            "Adds the 'approved-budget' label when an allocation is approved.",
            "done-approved",
            json!([]),
            json!([add_labels(&["approved-budget"])]),
        )],
        samples: vec![
            issue("FY27 Engineering budget", "allocation", "feedback", "high"),
            issue("Cloud infrastructure forecast", "task", "in-progress", "high").in_epic(0),
            issue("Headcount plan", "task", "approval", "medium").in_epic(0),
            issue("Compare reserved instance pricing", "sub-task", "to-do", "medium").sub_of(1),
        ],
    }
    .build()
}

pub(super) fn budget_approvals() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "budget_approvals",
        category: Cat::Finance,
        extra_categories: &[Cat::WorkManagement],
        name: "Budget Approval Management",
        description: "Review budget requests and decide which ones are funded and which are a no-go.",
        icon: "receipt",
        color: "#B65C02",
        views: BUSINESS_VIEWS,
        issue_types: &["budget-request", "task", "sub-task"],
        workflow: "Budget Approval Workflow",
        statuses: &["to-do", "budgeting", "budget-review", "funded", "no-go"],
        wip: &[],
        custom_fields: vec![
            field("Budget Amount", "budget_amount", Field::Number, &[]),
            field("Cost Center", "cost_center", Field::ShortText, &[]),
        ],
        automation: vec![when_entering(
            "Budget review reminder",
            "Asks finance to review a request when it reaches Budget Review.",
            "budget-review",
            json!([]),
            json!([comment(
                "{{issue.key}} is ready for budget review. Decide whether it is Funded or a No Go."
            )]),
        )],
        samples: vec![
            issue("New analytics tooling", "budget-request", "budget-review", "high"),
            issue("Collect vendor quotes", "task", "budgeting", "medium").in_epic(0),
            issue("Team offsite in Da Nang", "budget-request", "to-do", "medium"),
        ],
    }
    .build()
}

pub(super) fn financial_close() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "financial_close",
        category: Cat::Finance,
        extra_categories: &[],
        name: "Financial Close",
        description: "Run month-end and quarter-end close with reconciliations and reviewer sign-off.",
        icon: "calculator",
        color: "#0055CC",
        views: BUSINESS_VIEWS,
        issue_types: &["allocation", "task", "sub-task"],
        workflow: "Financial Close Workflow",
        statuses: &["to-do", "in-progress", "in-review", "done"],
        wip: &[],
        custom_fields: vec![
            field("Close Period", "close_period", Field::ShortText, &[]),
            field("Reviewer", "reviewer", Field::UserPicker, &[]),
        ],
        automation: vec![when_entering(
            "Review sub-tasks",
            "Creates reconciliation and sign-off sub-tasks when a close task moves to review.",
            "in-review",
            json!([type_is("Task")]),
            json!([subtasks(&[
                "Reconcile balances for {{issue.summary}}",
                "Reviewer sign-off for {{issue.summary}}"
            ])]),
        )],
        samples: vec![
            issue("November month-end close", "allocation", "in-progress", "high"),
            issue("Bank reconciliation", "task", "in-review", "high").in_epic(0),
            issue("Accrue unpaid invoices", "task", "to-do", "medium").in_epic(0),
            issue("Match card transactions", "sub-task", "in-progress", "medium").sub_of(1),
        ],
    }
    .build()
}

pub(super) fn procurement() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "procurement",
        category: Cat::Operations,
        extra_categories: &[Cat::Finance],
        name: "Procurement",
        description: "Draft, approve, and purchase orders while tracking vendors, totals, and delivery dates.",
        icon: "shopping-cart",
        color: "#B65C02",
        views: BUSINESS_VIEWS,
        issue_types: &["order", "task", "sub-task"],
        workflow: "Procurement Workflow",
        statuses: &["to-do", "draft", "approved", "in-progress", "purchased", "rejected"],
        wip: &[],
        custom_fields: vec![
            field("Vendor Name", "vendor_name", Field::ShortText, &[]),
            field("Order Total", "order_total", Field::Number, &[]),
            field("Needed By", "needed_by", Field::Date, &[]),
        ],
        automation: vec![when_entering(
            "Purchasing steps",
            "Creates purchase order and delivery sub-tasks when an order is approved.",
            "approved",
            json!([type_is("Order")]),
            json!([subtasks(&[
                "Issue purchase order for {{issue.summary}}",
                "Confirm delivery date for {{issue.summary}}"
            ])]),
        )],
        samples: vec![
            issue("Office chairs for the new floor", "order", "approved", "high"),
            issue("Collect three supplier quotes", "task", "draft", "medium").in_epic(0),
            issue("Annual SaaS renewal: design tools", "order", "to-do", "medium"),
        ],
    }
    .build()
}

pub(super) fn rfp_process() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "rfp_process",
        category: Cat::Finance,
        extra_categories: &[Cat::Operations],
        name: "RFP Process",
        description: "Write the RFP, send it to vendors, compare responses, and record the decision.",
        icon: "file-search",
        color: "#0055CC",
        views: BUSINESS_VIEWS,
        issue_types: &["vendor", "task", "sub-task"],
        workflow: "RFP Workflow",
        statuses: &[
            "rfp-creation",
            "preparing",
            "proposal-sent",
            "response-received",
            "evaluating",
            "decided",
        ],
        wip: &[],
        custom_fields: vec![
            field("Vendor Name", "vendor_name", Field::ShortText, &[]),
            field("Proposal Due", "proposal_due", Field::Date, &[]),
            field("Evaluation Score", "evaluation_score", Field::Number, &[]),
        ],
        automation: vec![when_entering(
            "Scoring reminder",
            "Asks evaluators to fill in the Evaluation Score when a response is being evaluated.",
            "evaluating",
            json!([]),
            json!([comment(
                "Score {{issue.key}} on price, security, and support, then record the Evaluation Score."
            )]),
        )],
        samples: vec![
            issue("Payroll provider RFP", "vendor", "proposal-sent", "high"),
            issue("Define evaluation criteria", "task", "preparing", "high").in_epic(0),
            issue("Answer vendor questions", "task", "response-received", "medium").in_epic(0),
        ],
    }
    .build()
}

// --- Legal ----------------------------------------------------------------------------------------

pub(super) fn document_management() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "document_management",
        category: Cat::Legal,
        extra_categories: &[Cat::WorkManagement],
        name: "Document Management",
        description: "Draft and review documents in two rounds before approval, with owners and due dates.",
        icon: "file-text",
        color: "#0C66E4",
        views: BUSINESS_VIEWS,
        issue_types: &["document", "task", "sub-task"],
        workflow: "Document Review Workflow",
        statuses: &["to-do", "draft", "in-review", "second-review", "approved", "done"],
        wip: &[],
        custom_fields: vec![
            field("Document Owner", "document_owner", Field::UserPicker, &[]),
            field("Review Due Date", "review_due_date", Field::Date, &[]),
            field("Document URL", "document_url", Field::Url, &[]),
        ],
        automation: vec![when_entering(
            "Second review hand-off",
            "Notes that the first review is complete when a document moves to Second Review.",
            "second-review",
            json!([]),
            json!([comment(
                "First review of {{issue.key}} is complete. Second reviewer, please take over."
            )]),
        )],
        samples: vec![
            issue("Employee handbook 2027", "document", "in-review", "high"),
            issue("Update travel section", "task", "draft", "medium").in_epic(0),
            issue("Update security section", "task", "second-review", "medium").in_epic(0),
            issue("Check links to policies", "sub-task", "to-do", "low").sub_of(1),
        ],
    }
    .build()
}

pub(super) fn ip_infringement() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "ip_infringement",
        category: Cat::Legal,
        extra_categories: &[],
        name: "IP Infringement",
        description: "Log intellectual property claims, run legal review, and record the resolution.",
        icon: "shield-x",
        color: "#C9372C",
        views: BUSINESS_VIEWS,
        issue_types: &["claim", "task", "sub-task"],
        workflow: "IP Claim Workflow",
        statuses: &["claim", "legal-review", "recommendation", "resolved"],
        wip: &[],
        custom_fields: vec![
            field(
                "Claim Type",
                "claim_type",
                Field::SingleSelect,
                &["Trademark", "Copyright", "Patent", "Trade secret"],
            ),
            field("Jurisdiction", "jurisdiction", Field::ShortText, &[]),
        ],
        automation: vec![when_created(
            "Prioritize new claims",
            "Sets High priority on every new claim so legal reviews it quickly.",
            json!([type_is("Claim")]),
            json!([set_priority("High")]),
        )],
        samples: vec![
            issue(
                "Look-alike logo on a marketplace listing",
                "claim",
                "legal-review",
                "high",
            ),
            issue("Collect evidence screenshots", "task", "recommendation", "medium").in_epic(0),
            issue("Draft takedown notice", "sub-task", "legal-review", "medium").sub_of(1),
        ],
    }
    .build()
}

// --- Nonprofit ------------------------------------------------------------------------------------

pub(super) fn grant_tracking() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "grant_tracking",
        category: Cat::Nonprofit,
        extra_categories: &[Cat::Finance],
        name: "Grant Application Tracker",
        description: "Track grant applications from preparation to award, reporting, and close-out.",
        icon: "piggy-bank",
        color: "#1F845A",
        views: BUSINESS_VIEWS,
        issue_types: &["grant", "task", "sub-task"],
        workflow: "Grant Workflow",
        statuses: &[
            "preparing-application",
            "application-submitted",
            "funds-received",
            "reporting",
            "closed",
            "unsuccessful",
        ],
        wip: &[],
        custom_fields: vec![
            field("Funder", "funder", Field::ShortText, &[]),
            field("Grant Amount", "grant_amount", Field::Number, &[]),
            field("Application Deadline", "application_deadline", Field::Date, &[]),
        ],
        automation: vec![when_entering(
            "Reporting reminder",
            "Reminds the team about reporting duties once funds are received.",
            "funds-received",
            json!([]),
            json!([comment(
                "Funds for {{issue.key}} have arrived. Add the reporting schedule required by the funder."
            )]),
        )],
        samples: vec![
            issue("Community Arts Fund 2027", "grant", "preparing-application", "high"),
            issue("Write project narrative", "task", "preparing-application", "high").in_epic(0),
            issue("Prepare budget table", "task", "application-submitted", "medium").in_epic(0),
            issue("Collect partner letters", "sub-task", "preparing-application", "medium").sub_of(1),
        ],
    }
    .build()
}

pub(super) fn nonprofit_programs() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "nonprofit_programs",
        category: Cat::Nonprofit,
        extra_categories: &[],
        name: "Nonprofit Management",
        description: "Design and deliver programs, track the people you serve, and capture what you learn.",
        icon: "heart-handshake",
        color: "#E56910",
        views: BUSINESS_VIEWS,
        issue_types: &["program", "beneficiary", "sub-task"],
        workflow: "Program Delivery Workflow",
        statuses: &[
            "research",
            "design",
            "planned",
            "delivery",
            "evaluation-learning",
            "completed",
            "cancelled",
        ],
        wip: &[],
        custom_fields: vec![
            field(
                "Program Area",
                "program_area",
                Field::SingleSelect,
                &["Education", "Health", "Community", "Environment"],
            ),
            field("Beneficiaries Count", "beneficiaries_count", Field::Number, &[]),
        ],
        automation: vec![when_entering(
            "Capture learnings",
            "Asks the team to record outcomes when a program moves to Evaluation & Learning.",
            "evaluation-learning",
            json!([]),
            json!([comment(
                "Record outcomes, beneficiary feedback, and lessons learned for {{issue.key}}."
            )]),
        )],
        samples: vec![
            issue("After-school coding club", "program", "delivery", "high"),
            issue("Riverside Primary School", "beneficiary", "delivery", "medium").in_epic(0),
            issue("Hilltop Community Center", "beneficiary", "planned", "medium").in_epic(0),
            issue("Ship donated laptops", "sub-task", "delivery", "medium").sub_of(1),
        ],
    }
    .build()
}

pub(super) fn community_management() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "community_management",
        category: Cat::Nonprofit,
        extra_categories: &[],
        name: "Community Management",
        description: "Co-design initiatives with your community, engage partners, and evaluate impact.",
        icon: "users",
        color: "#6E5DC6",
        views: BUSINESS_VIEWS,
        issue_types: &["program", "beneficiary", "sub-task"],
        workflow: "Community Workflow",
        statuses: &[
            "co-design",
            "planning",
            "engaged",
            "delivery",
            "evaluation-learning",
            "completed",
            "cancelled",
        ],
        wip: &[],
        custom_fields: vec![
            field(
                "Program Area",
                "program_area",
                Field::SingleSelect,
                &["Education", "Health", "Community", "Environment"],
            ),
            field("Partner Organization", "partner_organization", Field::ShortText, &[]),
        ],
        automation: vec![when_entering(
            "Welcome engaged partners",
            "Adds a kickoff checklist when a community member or partner becomes engaged.",
            "engaged",
            json!([]),
            json!([comment(
                "{{issue.key}} is engaged. Schedule a kickoff and agree on shared goals."
            )]),
        )],
        samples: vec![
            issue("Neighborhood clean-up series", "program", "engaged", "medium"),
            issue("Green Streets volunteers", "beneficiary", "engaged", "medium").in_epic(0),
            issue("City parks department", "beneficiary", "co-design", "medium").in_epic(0),
            issue("Agree on the first event date", "sub-task", "planning", "low").sub_of(1),
        ],
    }
    .build()
}

pub(super) fn designs() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "designs",
        category: Cat::Design,
        extra_categories: &[Cat::Marketing],
        name: "Designs",
        description: "Make posters, flyers, slides, and social posts together. No boards or sprints.",
        icon: "palette",
        color: "#AE4787",
        views: DESIGN_VIEWS,
        issue_types: &["task", "sub-task"],
        workflow: "Designs Workflow",
        statuses: &["to-do", "in-progress", "in-review", "done"],
        wip: &[],
        custom_fields: Vec::new(),
        automation: vec![when_entering(
            "Ask for a review",
            "Asks for feedback when work moves to In Review.",
            "in-review",
            json!([]),
            json!([comment("{{issue.key}} is ready for review.")]),
        )],
        samples: vec![
            issue("Poster for the next event", "task", "in-progress", "medium"),
            issue("Choose the photos", "sub-task", "to-do", "medium").sub_of(0),
        ],
    }
    .build()
}

pub(super) fn documents() -> ProjectTemplateBlueprint {
    TemplateSpec {
        key: "documents",
        category: Cat::WorkManagement,
        extra_categories: &[],
        name: "Documents",
        description: "Write guides, policies, and notes together in one place. No boards or sprints.",
        icon: "file-text",
        color: "#0055CC",
        views: DOCUMENT_VIEWS,
        issue_types: &["task", "sub-task"],
        workflow: "Documents Workflow",
        statuses: &["to-do", "in-progress", "in-review", "done"],
        wip: &[],
        custom_fields: Vec::new(),
        automation: vec![when_entering(
            "Ask for a review",
            "Asks for feedback when work moves to In Review.",
            "in-review",
            json!([]),
            json!([comment("{{issue.key}} is ready for review.")]),
        )],
        samples: vec![
            issue("Team handbook", "task", "in-progress", "medium"),
            issue("Write the first chapter", "sub-task", "to-do", "medium").sub_of(0),
        ],
    }
    .build()
}
