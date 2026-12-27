//! Tools that map one to one onto a REST route. Each row says which route to call and which fields it
//! takes; the route itself keeps deciding permissions, validation and conflicts.

use reqwest::{Method, Url};
use serde_json::{Map, Value, json};

use crate::Result;
use crate::work_tools::{WorkToolRequest, validate_issue_key};

/// Where a tool is listed when a person chooses what their assistant may use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolGroup {
    Issues,
    Planning,
    Docs,
    Review,
    Goals,
    Admin,
}

impl ToolGroup {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Issues => "issues",
            Self::Planning => "planning",
            Self::Docs => "docs",
            Self::Review => "review",
            Self::Goals => "goals",
            Self::Admin => "admin",
        }
    }
}

pub struct RestTool {
    pub name: &'static str,
    /// Token scopes the route asks for, separated by spaces.
    pub scope: &'static str,
    pub group: ToolGroup,
    /// Offered until the person chooses their own set. Deleting, sharing, deciding approvals and
    /// administering projects start off.
    pub everyday: bool,
    method: Method,
    /// The route under `/api/v1/`.
    pub path: &'static str,
    description: &'static str,
    /// `name:type` pairs. `!` marks a required field, `?` one that null clears, and `name>wire`
    /// a field the API knows by another name.
    fields: &'static str,
}

const ON: bool = true;
const OFF: bool = false;

macro_rules! rest_tools {
    ($($name:literal $method:ident $path:literal, $scope:literal, $group:ident $everyday:ident, $description:literal, $fields:literal;)*) => {
        pub const REST_TOOLS: &[RestTool] = &[$(RestTool {
            name: $name,
            scope: $scope,
            group: ToolGroup::$group,
            everyday: $everyday,
            method: Method::$method,
            path: $path,
            description: $description,
            fields: $fields,
        }),*];
    };
}

rest_tools! {
    // Issues
    "issue_activity" GET "issues/{key}/activity", "read:issues", Issues ON, "Read an issue's history: field changes, comments, time logs and attachments", "key:key!";
    "edit_comment" PATCH "issues/{key}/comments/{comment_id}", "write:comments", Issues ON, "Replace the text of an issue comment", "key:key! comment_id:id! body>body_markdown:markdown!";
    "delete_comment" DELETE "issues/{key}/comments/{comment_id}", "write:comments", Issues OFF, "Delete an issue comment", "key:key! comment_id:id!";
    "resolve_comment" POST "issues/{key}/comments/{comment_id}/resolve", "write:comments", Issues ON, "Mark an issue comment thread as resolved", "key:key! comment_id:id!";
    "reopen_comment" DELETE "issues/{key}/comments/{comment_id}/resolve", "write:comments", Issues ON, "Reopen a resolved issue comment thread", "key:key! comment_id:id!";
    "delete_worklog" DELETE "issues/{key}/worklogs/{worklog_id}", "write:issues", Issues ON, "Remove a time log. To correct one, remove it and log the time again", "key:key! worklog_id:id!";
    "issue_checklist" GET "issues/{key}/checklists", "read:issues", Issues ON, "List an issue's checklist items", "key:key!";
    "add_checklist_item" POST "issues/{key}/checklists", "write:issues", Issues ON, "Add a checklist item to an issue", "key:key! title:text! assignee_id:id due_date:date";
    "update_checklist_item" PATCH "issues/{key}/checklists/{item_id}", "write:issues", Issues ON, "Tick, untick, rename, assign or schedule a checklist item", "key:key! item_id:id! title:text is_completed:bool assignee_id:id? due_date:date? position:int";
    "delete_checklist_item" DELETE "issues/{key}/checklists/{item_id}", "write:issues", Issues OFF, "Delete a checklist item", "key:key! item_id:id!";
    "convert_checklist_item" POST "issues/{key}/checklists/{item_id}/convert", "write:issues", Issues OFF, "Turn a checklist item into a subtask", "key:key! item_id:id! issue_type_id:id";
    "issue_web_links" GET "issues/{key}/web-links", "read:issues", Issues ON, "List web addresses attached to an issue", "key:key!";
    "add_web_link" POST "issues/{key}/web-links", "write:issues", Issues ON, "Attach a web address to an issue", "key:key! url:text! title:text";
    "delete_web_link" DELETE "issues/{key}/web-links/{link_id}", "write:issues", Issues OFF, "Remove a web address from an issue", "key:key! link_id:id!";
    "issue_attachments" GET "issues/{key}/attachments", "read:issues", Issues ON, "List files attached to an issue, without their contents", "key:key!";
    "delete_attachment" DELETE "issues/{key}/attachments/{attachment_id}", "write:issues", Issues OFF, "Move an issue attachment to the trash", "key:key! attachment_id:id!";
    "issue_watchers" GET "issues/{key}/watchers", "read:issues", Issues ON, "List people watching an issue", "key:key!";
    "watch_issue" POST "issues/{key}/watchers", "write:issues", Issues ON, "Watch an issue, or add another person as a watcher", "key:key! user_id:id";
    "unwatch_issue" DELETE "issues/{key}/watchers", "write:issues", Issues ON, "Stop watching an issue, or remove another watcher", "key:key! user_id:id";
    "flag_issue" POST "issues/{key}/flag", "write:issues", Issues ON, "Flag an issue as needing attention", "key:key!";
    "unflag_issue" DELETE "issues/{key}/flag", "write:issues", Issues ON, "Remove the flag from an issue", "key:key!";
    "clone_issue" POST "issues/{key}/clone", "write:issues", Issues ON, "Copy an issue, optionally with its subtasks and links", "key:key! summary:text include_subtasks:bool include_links:bool link_to_source:bool";
    "move_issue" POST "issues/{key}/move", "write:issues", Issues OFF, "Move an issue to another project, which changes its key", "key:key! target_project_id:id! issue_type_id:id";
    "archive_issue" POST "issues/{key}/archive", "write:issues", Issues OFF, "Archive an issue so it leaves boards and searches", "key:key!";
    "unarchive_issue" DELETE "issues/{key}/archive", "write:issues", Issues OFF, "Bring an archived issue back", "key:key!";
    "delete_issue" DELETE "issues/{key}", "write:issues", Issues OFF, "Move an issue to the trash", "key:key!";
    "saved_filters" GET "filters", "read:issues", Issues ON, "List saved issue filters and their JQL", "";
    "create_filter" POST "filters", "write:issues", Issues OFF, "Save a JQL search as a filter", "name:text! jql:text! description:text share_scope:private|project|group|user|team|organization share_target_id:id";
    "dashboards" GET "dashboards", "read:issues", Issues OFF, "List dashboards", "";
    "create_dashboard" POST "dashboards", "write:issues", Issues OFF, "Create an empty dashboard", "name:text! description:text share_scope:private|team|group|organization";

    // Planning
    "create_sprint" POST "projects/{project_id}/sprints", "write:sprints", Planning ON, "Create a sprint in a project", "project_id:id! name:text! goal:text start_date:time end_date:time";
    "update_sprint" PATCH "sprints/{sprint_id}", "write:sprints", Planning ON, "Change a sprint's name, goal or dates", "sprint_id:id! name:text goal:text? start_date:time? end_date:time? position:int";
    "start_sprint" POST "sprints/{sprint_id}/start", "write:sprints", Planning ON, "Start a planned sprint", "sprint_id:id! name:text goal:text start_date:time end_date:time";
    "complete_sprint" POST "sprints/{sprint_id}/complete", "write:sprints", Planning ON, "Complete an active sprint; unfinished issues go to target_sprint_id, or to the backlog", "sprint_id:id! target_sprint_id:id";
    "delete_sprint" DELETE "sprints/{sprint_id}", "write:sprints", Planning OFF, "Delete a sprint; its issues return to the backlog", "sprint_id:id!";
    "boards" GET "projects/{project_id}/boards", "read:projects", Planning ON, "List a project's boards", "project_id:id!";
    "board" GET "boards/{board_id}", "read:projects", Planning ON, "Read a board with its columns", "board_id:id!";
    "create_board" POST "projects/{project_id}/boards", "write:projects", Planning OFF, "Create a board in a project", "project_id:id! name:text! board_type:scrum|kanban column_axis:status|assignee|fix_version|priority|parent saved_filter_id:id filter_jql:text is_default:bool";
    "update_board" PATCH "projects/{project_id}/boards/{board_id}", "write:projects", Planning OFF, "Change a board's name, type or filter", "project_id:id! board_id:id! name:text board_type:scrum|kanban column_axis:status|assignee|fix_version|priority|parent saved_filter_id:id? filter_jql:text? is_default:bool";
    "delete_board" DELETE "projects/{project_id}/boards/{board_id}", "write:projects", Planning OFF, "Delete a board; its issues stay", "project_id:id! board_id:id!";
    "releases" GET "projects/{project_id}/releases", "read:projects", Planning ON, "List a project's releases (versions) with the ids for fix_version_ids", "project_id:id!";
    "create_release" POST "projects/{project_id}/releases", "write:projects", Planning OFF, "Create a release (version) in a project", "project_id:id! name:text! description:text start_date:date release_date:date lead_id:id";
    "update_release" PATCH "projects/{project_id}/releases/{release_id}", "write:projects", Planning OFF, "Change a release, or publish it with status released", "project_id:id! release_id:id! name:text description:text? release_notes:text? status:unreleased|released|archived start_date:date? release_date:date? lead_id:id?";
    "delete_release" DELETE "projects/{project_id}/releases/{release_id}", "write:projects", Planning OFF, "Delete a release; its issues stay", "project_id:id! release_id:id!";
    "components" GET "projects/{project_id}/components", "read:projects", Planning ON, "List a project's components with the ids for component_ids", "project_id:id!";
    "create_component" POST "projects/{project_id}/components", "write:projects", Planning OFF, "Create a component in a project", "project_id:id! name:text! description:text lead_id:id default_assignee_type:project_default|component_lead|project_lead|unassigned";
    "update_component" PATCH "projects/{project_id}/components/{component_id}", "write:projects", Planning OFF, "Change a component", "project_id:id! component_id:id! name:text description:text? lead_id:id? default_assignee_type:project_default|component_lead|project_lead|unassigned";
    "delete_component" DELETE "projects/{project_id}/components/{component_id}", "write:projects", Planning OFF, "Delete a component; its issues stay", "project_id:id! component_id:id!";
    "calendar" GET "projects/{project_id}/calendar", "read:projects", Planning OFF, "Read a project's calendar of issues, sprints and releases", "project_id:id! view:text date:date q:text assignee:text issue_type:text priority:text label:text epic:text status:text";
    "timeline" GET "projects/{project_id}/timeline", "read:projects", Planning OFF, "Read a project's timeline (Gantt) with its dependencies", "project_id:id!";
    "plans" GET "projects/{project_id}/plans", "read:projects", Planning OFF, "List a project's saved plans", "project_id:id!";
    "plan" GET "projects/{project_id}/plans/{plan_id}", "read:projects", Planning OFF, "Read a saved plan", "project_id:id! plan_id:id!";
    "baselines" GET "projects/{project_id}/baselines", "read:projects", Planning OFF, "List a project's schedule baselines", "project_id:id!";
    "save_baseline" POST "projects/{project_id}/baselines", "write:projects", Planning OFF, "Save the current schedule as baseline 0 to 10, replacing the one in that slot", "project_id:id! slot:int!";
    "capacity" GET "projects/{project_id}/capacity", "read:projects", Planning OFF, "Read a project's capacity and workload", "project_id:id!";

    // Docs
    "docs_labels" GET "docs/labels", "read:docs", Docs ON, "List labels used on Docs pages", "";
    "docs_page_labels" GET "docs/{page_id}/labels", "read:docs", Docs ON, "List the labels of a Docs page", "page_id:id!";
    "docs_add_label" POST "docs/{page_id}/labels", "write:docs", Docs ON, "Add a label to a Docs page, creating it when needed", "page_id:id! name:text page_label_id:id color:text";
    "docs_remove_label" DELETE "docs/{page_id}/labels/{label_id}", "write:docs", Docs ON, "Remove a label from a Docs page", "page_id:id! label_id:id!";
    "docs_links" GET "docs/{page_id}/links", "read:docs", Docs ON, "List pages and issues linked with a Docs page", "page_id:id!";
    "docs_move" POST "docs/{page_id}/move", "write:docs", Docs ON, "Move a Docs page under another page, or to another project; project_key GENERAL takes it out of any project", "page_id:id! parent_id:id before_page_id:id after_page_id:id project_id:id project_key:text";
    "docs_duplicate" POST "docs/{page_id}/duplicate", "write:docs", Docs ON, "Copy a Docs page", "page_id:id!";
    "docs_edit_comment" PATCH "docs/{page_id}/comments/{comment_id}", "write:docs", Docs ON, "Replace the text of a comment on a Docs page", "page_id:id! comment_id:id! body>body_text:text!";
    "docs_delete_comment" DELETE "docs/{page_id}/comments/{comment_id}", "write:docs", Docs OFF, "Delete a comment on a Docs page", "page_id:id! comment_id:id!";
    "docs_to_issue" POST "docs/{page_id}/convert-to-issue", "write:docs", Docs ON, "Create an issue from a Docs page", "page_id:id! project_id:id! summary:text! issue_type_id:id priority_id:id description:text assignee_id:id";
    "docs_version" GET "docs/{page_id}/versions/{version_id}", "read:docs", Docs ON, "Read one saved version of a Docs page; version_id is the id from docs_versions", "page_id:id! version_id:id!";
    "docs_save_version" POST "docs/{page_id}/versions", "write:docs", Docs ON, "Save the current content of a Docs page as a named version", "page_id:id! version_name:text version_note:text";
    "docs_restore_version" POST "docs/{page_id}/versions/{version_id}/restore", "write:docs", Docs OFF, "Replace a Docs page with one of its saved versions", "page_id:id! version_id:id!";
    "docs_watchers" GET "docs/{page_id}/watchers", "read:docs", Docs OFF, "List people watching a Docs page", "page_id:id!";
    "docs_watch" POST "docs/{page_id}/watchers", "write:docs", Docs OFF, "Watch a Docs page", "page_id:id!";
    "docs_unwatch" DELETE "docs/{page_id}/watchers", "write:docs", Docs OFF, "Stop watching a Docs page", "page_id:id!";
    "docs_lock" POST "docs/{page_id}/lock", "write:docs", Docs OFF, "Lock a Docs page against editing", "page_id:id!";
    "docs_unlock" DELETE "docs/{page_id}/lock", "write:docs", Docs OFF, "Unlock a Docs page", "page_id:id!";
    "docs_archive" POST "docs/{page_id}/archive", "write:docs", Docs OFF, "Archive a Docs page", "page_id:id!";
    "docs_restore" POST "docs/{page_id}/restore", "write:docs", Docs OFF, "Bring an archived Docs page back", "page_id:id!";
    "docs_delete" DELETE "docs/{page_id}", "write:docs", Docs OFF, "Move a Docs page to the trash", "page_id:id!";
    "docs_assets" GET "docs/{page_id}/assets", "read:docs", Docs OFF, "List files attached to a Docs page, without their contents", "page_id:id!";
    "docs_delete_asset" DELETE "docs/{page_id}/assets/{asset_id}", "write:docs", Docs OFF, "Delete a file attached to a Docs page", "page_id:id! asset_id:id!";
    "docs_templates" GET "docs/templates", "read:docs", Docs OFF, "List Docs templates", "project:text";
    "docs_template" GET "docs/templates/{template_id}", "read:docs", Docs OFF, "Read a Docs template", "template_id:id!";
    "docs_create_template" POST "docs/templates", "write:docs", Docs OFF, "Create a Docs template from Markdown", "name:text! content_markdown:text! description:text category:text project_id:id";
    "docs_save_as_template" POST "docs/{page_id}/save-as-template", "write:docs", Docs OFF, "Save a Docs page as a template", "page_id:id! name:text description:text category:text project_id:id";
    "docs_delete_template" DELETE "docs/templates/{template_id}", "write:docs", Docs OFF, "Delete a Docs template", "template_id:id!";
    "docs_project" GET "docs/projects/{project}", "read:docs", Docs ON, "Read the Docs settings of a project by its key, or of GENERAL", "project:key!";
    "docs_update_project" PATCH "docs/projects/{project}", "write:docs", Docs OFF, "Change the Docs settings of a project", "project:key! description:text? icon_emoji:text? home_page_id:id?";
    // Designs
    "design_guide" GET "design/guide", "read:docs", Docs ON, "Learn how to make designs: posters, flyers, slides, social posts, cards, reports. Read this before the first design_create or design_edit", "";
    "design_create" POST "design", "write:docs", Docs ON, "Make a design page of any paper size, filled in the same call through ops. width and height are in unit: A4 is 210 x 297 mm or 794 x 1123 px. Positions in ops are always pixels at 96 per inch. It belongs to no project unless project_id or project_key is given; issue_key also shows it on that issue. Read design_guide first", "title:text! project_id:id project_key:key issue_key:key width:number height:number unit:px|mm|cm|in ops:any";
    "design_list" GET "designs", "read:docs", Docs ON, "Find designs by title. project is a project key or ID, or GENERAL for designs outside any project", "q:text project:text archived:bool";
    "issue_designs" GET "issues/{issue_key}/designs", "read:issues read:docs", Docs ON, "List the designs shown on an issue", "issue_key:key!";
    "issue_add_design" POST "issues/{issue_key}/designs", "write:issues", Docs ON, "Show an existing design on an issue", "issue_key:key! design_id:id!";
    "issue_remove_design" DELETE "issues/{issue_key}/designs/{design_id}", "write:issues", Docs ON, "Take a design off an issue; the design itself stays", "issue_key:key! design_id:id!";
    "design_read" GET "docs/{page_id}/design", "read:docs", Docs ON, "Read a design as data. page picks pages by number, id or range, such as 2 or 1,3-5", "page_id:id! page:text";
    "design_edit" POST "docs/{page_id}/design", "write:docs", Docs ON, "Change a design with a list of operations that apply together or not at all. Everyone who has it open sees the change at once. Answers with the measured boxes and what still looks wrong", "page_id:id! ops:any!";
    "design_preview" GET "docs/{page_id}/design/preview", "read:docs", Docs ON, "Look at one page of a design as a picture. Do this after every larger change", "page_id:id! page:text width:int";
    "design_check" GET "docs/{page_id}/design/check", "read:docs", Docs ON, "List problems of a design: texts that overlap, run off the page or are hard to read, empty frames, missing fonts", "page_id:id!";
    "design_icons" GET "design/icons", "read:docs", Docs ON, "Search icons in English to use in a design as {type:svg, icon:name}", "q:text! style:line|solid|duotone limit:int";
    "design_photos" GET "design/photos", "read:docs", Docs ON, "Search free photos in English to use in a design as {type:image, url:...}", "q:text! page:int shape:tall|wide|square";
    "design_add_image" POST "docs/{page_id}/design/images", "write:docs", Docs ON, "Add a picture to a design page from a public address, from base64 data or from a logo of the brand kit; use the src it answers with", "page_id:id! url:text data:file logo_id:id name:text";
    "design_brand" GET "design/brand", "read:docs", Docs ON, "Read the colors, fonts, logos and guidance the organization uses in its designs", "";
    "design_versions" GET "docs/{page_id}/design/versions", "read:docs", Docs OFF, "List earlier states of a design", "page_id:id!";
    "design_save_version" POST "docs/{page_id}/design/versions", "write:docs", Docs OFF, "Keep the current state of a design under a name", "page_id:id! name:text!";
    "design_restore_version" POST "docs/{page_id}/design/versions/{version_id}/restore", "write:docs", Docs OFF, "Bring back an earlier state of a design; the current one is kept as a version", "page_id:id! version_id:id!";
    "docs_ask" POST "docs/ai/ask", "read:docs", Docs OFF, "Ask the workspace's own AI a question about visible Docs pages", "query:text! project_id:id include_archived:bool";
    "docs_summarize" POST "docs/{page_id}/ai/summarize", "read:docs", Docs OFF, "Have the workspace's own AI summarize a Docs page", "page_id:id!";

    // Review and sharing
    "approval_inbox" GET "approvals/inbox", "read:docs read:issues", Review ON, "List what waits for your approval, what you sent, or what is done", "tab:waiting|sent|done cursor:id";
    "docs_approvals" GET "docs/{page_id}/approvals", "read:docs", Review ON, "Read the approval requests of a Docs page", "page_id:id!";
    "docs_request_approval" POST "docs/{page_id}/approvals", "write:docs", Review OFF, "Send a Docs page for approval", "page_id:id! reviewer_ids:ids due_at:time note:text publish:object approver_choices:object";
    "docs_decide_approval" POST "docs/{page_id}/approvals/decide", "write:docs", Review OFF, "Approve a Docs page or ask for changes, in your name", "page_id:id! decision:approve|reject! comment:text approval_id:id";
    "docs_cancel_approval" DELETE "docs/{page_id}/approvals", "write:docs", Review OFF, "Withdraw the open approval request of a Docs page", "page_id:id!";
    "docs_change_requests" GET "docs/{page_id}/change-requests", "read:docs", Review ON, "List proposed changes to a Docs page", "page_id:id!";
    "docs_change_request" GET "docs/{page_id}/change-requests/{change_request_id}", "read:docs", Review ON, "Read one proposed change to a Docs page", "page_id:id! change_request_id:id!";
    "docs_approve_change_request" POST "docs/{page_id}/change-requests/{change_request_id}/approve", "write:docs", Review OFF, "Approve a proposed change to a Docs page, in your name", "page_id:id! change_request_id:id!";
    "docs_merge_change_request" POST "docs/{page_id}/change-requests/{change_request_id}/merge", "write:docs", Review OFF, "Apply a proposed change to a Docs page", "page_id:id! change_request_id:id!";
    "docs_close_change_request" POST "docs/{page_id}/change-requests/{change_request_id}/close", "write:docs", Review OFF, "Close a proposed change without applying it", "page_id:id! change_request_id:id!";
    "docs_verify" POST "docs/{page_id}/verify", "write:docs", Review OFF, "Mark a Docs page as verified, optionally for ttl_days", "page_id:id! ttl_days:int";
    "docs_unverify" DELETE "docs/{page_id}/verify", "write:docs", Review OFF, "Remove the verified mark from a Docs page", "page_id:id!";
    "docs_shares" GET "docs/{page_id}/shares", "read:docs", Review OFF, "List who a Docs page is shared with", "page_id:id!";
    "docs_share" POST "docs/{page_id}/shares", "write:docs", Review OFF, "Share a Docs page with a person or a group", "page_id:id! subject_type:user|group|project_role! subject_id:id! role:viewer|editor";
    "docs_unshare" DELETE "docs/{page_id}/shares/{share_id}", "write:docs", Review OFF, "Stop sharing a Docs page with someone", "page_id:id! share_id:id!";
    "docs_set_access" PATCH "docs/{page_id}/access", "write:docs", Review OFF, "Make a Docs page public inside the workspace, or private", "page_id:id! access:public|private!";
    "docs_public_links" GET "docs/{page_id}/public-links", "read:docs", Review OFF, "List the public web links of a Docs page", "page_id:id!";
    "docs_create_public_link" POST "docs/{page_id}/public-links", "write:docs", Review OFF, "Publish a Docs page to anyone with the link", "page_id:id! label:text include_subpages:bool expires_in_days:int allow_search_index:bool";
    "docs_delete_public_link" DELETE "docs/{page_id}/public-links/{public_link_id}", "write:docs", Review OFF, "Turn off a public web link of a Docs page", "page_id:id! public_link_id:id!";

    // Goals
    "goals" GET "goals", "read:goals", Goals ON, "List goals", "timeframe:text level:organization|portfolio|quarterly|project status:on_track|at_risk|behind|completed|paused project_id:id q:text";
    "goal" GET "goals/{goal_id}", "read:goals", Goals ON, "Read a goal with its key results", "goal_id:id!";
    "create_goal" POST "goals", "write:goals", Goals OFF, "Create a goal", "title:text! description:text timeframe:text level:organization|portfolio|quarterly|project status:on_track|at_risk|behind|completed|paused project_id:id parent_goal_id:id owner_id:id target_value:number current_value:number progress_percent:number auto_calculate:bool due_date:date";
    "update_goal" PATCH "goals/{goal_id}", "write:goals", Goals OFF, "Change a goal or its progress", "goal_id:id! title:text description:text? timeframe:text level:organization|portfolio|quarterly|project status:on_track|at_risk|behind|completed|paused project_id:id? parent_goal_id:id? owner_id:id target_value:number current_value:number progress_percent:number auto_calculate:bool due_date:date?";
    "delete_goal" DELETE "goals/{goal_id}", "write:goals", Goals OFF, "Delete a goal", "goal_id:id!";
    "recalculate_goal" POST "goals/{goal_id}/recalculate", "write:goals", Goals OFF, "Recalculate a goal's progress from its key results", "goal_id:id!";
    "create_key_result" POST "goals/{goal_id}/key-results", "write:goals", Goals OFF, "Add a key result to a goal", "goal_id:id! title:text! metric_type:percentage|number|currency|boolean start_value:number target_value:number current_value:number weight:number auto_calculate:bool owner_id:id position:int";
    "update_key_result" PATCH "goals/{goal_id}/key-results/{key_result_id}", "write:goals", Goals OFF, "Change a key result or its progress", "goal_id:id! key_result_id:id! title:text metric_type:percentage|number|currency|boolean start_value:number target_value:number current_value:number weight:number auto_calculate:bool owner_id:id position:int";
    "delete_key_result" DELETE "goals/{goal_id}/key-results/{key_result_id}", "write:goals", Goals OFF, "Delete a key result", "goal_id:id! key_result_id:id!";

    // Projects and forms
    "project" GET "projects/{project_id}", "read:projects", Admin ON, "Read a project", "project_id:id!";
    "create_project" POST "projects", "write:projects", Admin OFF, "Create a project. kind designs or documents makes one without boards or sprints, for design work or writing only", "key:text! name:text! description:text kind:software|designs|documents template:scrum|kanban lead_id:id default_assignee:unassigned|project_lead";
    "update_project" PATCH "projects/{project_id}", "write:projects", Admin OFF, "Change a project's name, description or lead", "project_id:id! name:text description:text? lead_id:id? default_assignee:unassigned|project_lead";
    "delete_project" DELETE "projects/{project_id}", "write:projects", Admin OFF, "Delete a project", "project_id:id!";
    "update_memory" PATCH "projects/{project_id}/memories/{memory_id}", "write:projects", Admin ON, "Change the text of a project memory entry; it returns to pending until someone approves it", "project_id:id! memory_id:id! content:text! expected_version:int";
    "delete_memory" DELETE "projects/{project_id}/memories/{memory_id}", "write:projects", Admin OFF, "Delete a project memory entry", "project_id:id! memory_id:id!";
    "approve_memory" POST "projects/{project_id}/memories/{memory_id}/approval", "write:projects", Admin OFF, "Approve a pending project memory entry at the version you read", "project_id:id! memory_id:id! expected_version:int!";
    "forms" GET "projects/{project_id}/forms", "read:projects", Admin OFF, "List a project's request forms", "project_id:id!";
    "create_form" POST "projects/{project_id}/forms", "write:projects", Admin OFF, "Create a request form; copy the shape of fields_config from an existing form", "project_id:id! title:text! issue_type_id:id! fields_config:any! description:text default_reporter_id:id allow_attachments:bool internal_enabled:bool public_enabled:bool route_to_inbox:bool is_active:bool confirmation_message:text";
    "update_form" PATCH "projects/{project_id}/forms/{form_id}", "write:projects", Admin OFF, "Change a request form", "project_id:id! form_id:id! title:text issue_type_id:id fields_config:any description:text? default_reporter_id:id? allow_attachments:bool internal_enabled:bool public_enabled:bool route_to_inbox:bool is_active:bool confirmation_message:text?";
    "delete_form" DELETE "projects/{project_id}/forms/{form_id}", "write:projects", Admin OFF, "Delete a request form", "project_id:id! form_id:id!";
    "webhooks" GET "webhooks", "read:projects", Admin OFF, "List outgoing webhooks", "";
    "delete_webhook" DELETE "webhooks/{webhook_id}", "write:projects", Admin OFF, "Delete an outgoing webhook", "webhook_id:id!";
}

struct Field {
    name: &'static str,
    wire: &'static str,
    kind: &'static str,
    required: bool,
    nullable: bool,
}

impl RestTool {
    fn fields(&self) -> impl Iterator<Item = Field> + use<> {
        self.fields.split_whitespace().map(|entry| {
            let (names, kind) = entry.split_once(':').expect("a field has a type");
            let (name, wire) = names.split_once('>').unwrap_or((names, names));
            Field {
                name,
                wire,
                kind: kind.trim_end_matches(['!', '?']),
                required: kind.ends_with('!'),
                nullable: kind.ends_with('?'),
            }
        })
    }

    fn definition(&self) -> Value {
        let mut properties = Map::new();
        let mut required = Vec::new();
        for field in self.fields() {
            if field.required {
                required.push(field.name);
            }
            properties.insert(field.name.to_owned(), schema(&field));
        }
        if self.method != Method::GET && self.method != Method::DELETE {
            properties.insert(
                "idempotency_key".to_owned(),
                json!({"type":"string","minLength":1,"maxLength":128}),
            );
        }
        properties.insert(
            "dry_run".to_owned(),
            json!({"type":"boolean","description":"Preview the request locally without contacting the server"}),
        );
        json!({
            "name": self.name,
            "description": format!("{} ({})", self.description, self.scope.replace(' ', " and ")),
            "inputSchema": {
                "type": "object",
                "properties": properties,
                "required": required,
                "additionalProperties": false
            }
        })
    }
}

fn schema(field: &Field) -> Value {
    let mut schema = match field.kind {
        "id" => json!({"type":"integer","minimum":1}),
        "int" => json!({"type":"integer","minimum":0}),
        "number" => json!({"type":"number"}),
        "bool" => json!({"type":"boolean"}),
        "key" => json!({"type":"string","minLength":1,"maxLength":64}),
        "text" => json!({"type":"string","minLength":1,"maxLength":65536}),
        "file" => json!({"type":"string","minLength":1,"maxLength":1_000_000,"description":"Base64"}),
        "markdown" => json!({"type":"string","minLength":1,"maxLength":65536,"description":"Markdown"}),
        "date" => json!({"type":"string","minLength":10,"maxLength":10,"description":"YYYY-MM-DD"}),
        "time" => {
            json!({"type":"string","minLength":20,"maxLength":40,"description":"Date and time with offset, for example 2026-01-31T09:00:00+07:00"})
        }
        "ids" => json!({"type":"array","items":{"type":"integer","minimum":1}}),
        "object" => json!({"type":"object"}),
        "any" => json!({"type":"array","items":{"type":"object"}}),
        choices => json!({"type":"string","enum":choices.split('|').collect::<Vec<_>>()}),
    };
    if field.nullable {
        schema["type"] = json!([schema["type"], "null"]);
    }
    schema
}

fn find(name: &str) -> Option<&'static RestTool> {
    REST_TOOLS
        .iter()
        .find(|tool| tool.name == name)
        .filter(|tool| cfg!(feature = "agent-runtime") || tool.method == Method::GET)
}

pub(crate) fn is_rest_tool(name: &str) -> bool {
    find(name).is_some()
}

pub(crate) fn tool_definitions() -> Vec<Value> {
    REST_TOOLS
        .iter()
        .filter(|tool| is_rest_tool(tool.name))
        .map(RestTool::definition)
        .collect()
}

pub(crate) fn build_request(name: &str, base: &Url, args: &mut Map<String, Value>) -> Result<WorkToolRequest> {
    let tool = find(name).ok_or("Unknown tool")?;
    let idempotency_key = args
        .remove("idempotency_key")
        .and_then(|value| value.as_str().map(ToOwned::to_owned));
    let mut path = tool.path.to_owned();
    let mut rest = Map::new();
    for field in tool.fields() {
        let Some(value) = args.remove(field.name) else {
            continue;
        };
        let slot = format!("{{{}}}", field.name);
        if path.contains(&slot) {
            let segment = match value.as_str() {
                Some(text) => validate_issue_key(text)?.to_owned(),
                None => value.to_string(),
            };
            path = path.replace(&slot, &segment);
        } else {
            rest.insert(field.wire.to_owned(), value);
        }
    }
    let mut url = base.clone();
    url.set_path(&format!("/api/v1/{path}"));
    let has_body = tool.method != Method::GET && tool.method != Method::DELETE;
    if !has_body && !rest.is_empty() {
        let mut query = url.query_pairs_mut();
        for (key, value) in &rest {
            match value.as_str() {
                Some(text) => query.append_pair(key, text),
                None => query.append_pair(key, &value.to_string()),
            };
        }
    }
    Ok(WorkToolRequest {
        method: tool.method.clone(),
        url,
        body: has_body.then_some(Value::Object(rest)),
        idempotency_key,
    })
}

#[cfg(all(test, feature = "agent-runtime"))]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_row_is_complete_and_unique() {
        let mut names = HashSet::new();
        for tool in crate::tools().as_array().unwrap() {
            let name = tool["name"].as_str().unwrap();
            assert!(names.insert(name.to_owned()), "{name} is listed twice");
        }
        for tool in REST_TOOLS {
            let required: Vec<_> = tool.fields().filter(|field| field.required).map(|f| f.name).collect();
            for slot in tool.path.split('/').filter_map(|part| part.strip_prefix('{')) {
                assert!(required.contains(&slot.trim_end_matches('}')), "{}: {slot}", tool.name);
            }
            assert_eq!(
                tool.method == Method::GET,
                tool.scope.starts_with("read:") && !tool.path.contains("/ai/")
            );
        }
    }

    #[test]
    fn arguments_go_to_the_path_the_query_or_the_body() {
        let base = Url::parse("https://example.org").unwrap();
        let call = |name: &str, args: Value| {
            let mut args = args.as_object().unwrap().clone();
            build_request(name, &base, &mut args)
        };
        let edited = call("edit_comment", json!({"key":"A-1","comment_id":4,"body":"**x**"})).unwrap();
        assert_eq!(edited.url.path(), "/api/v1/issues/A-1/comments/4");
        assert_eq!(edited.body, Some(json!({"body_markdown":"**x**"})));

        let unwatched = call("unwatch_issue", json!({"key":"A-1","user_id":7})).unwrap();
        assert_eq!(unwatched.url.query(), Some("user_id=7"));
        assert_eq!(unwatched.body, None);

        let cleared = call("update_sprint", json!({"sprint_id":3,"goal":null})).unwrap();
        assert_eq!(cleared.body, Some(json!({"goal":null})));

        assert!(call("delete_issue", json!({"key":"../projects/1"})).is_err());
    }
}
