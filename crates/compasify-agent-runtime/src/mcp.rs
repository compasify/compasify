//! A small, typed, transport-neutral catalog. Host applications still enforce
//! authentication, tenant policy, scopes, and the issue/lease fence.
use crate::CommandInput;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};

pub const PROTOCOL_VERSION: &str = "2025-06-18";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Start,
    Status,
    Doc,
    Memory,
    Command,
    Continuations,
    ClaimContinuation,
    DocsSearch,
    DocsTree,
    DocsRead,
    DocsComments,
    DocsVersions,
    DocsDiff,
    DocsCreate,
    DocsUpdateSection,
    DocsComment,
    DocsProposeChangeRequest,
    ProjectWorkflows,
    IssueDevLinks,
    ProjectAppTools,
    InvokeAppTool,
    ScheduleEvm,
}

impl Kind {
    const ALL: [Self; 22] = [
        Self::Start,
        Self::Status,
        Self::Doc,
        Self::Memory,
        Self::Command,
        Self::Continuations,
        Self::ClaimContinuation,
        Self::DocsSearch,
        Self::DocsTree,
        Self::DocsRead,
        Self::DocsComments,
        Self::DocsVersions,
        Self::DocsDiff,
        Self::DocsCreate,
        Self::DocsUpdateSection,
        Self::DocsComment,
        Self::DocsProposeChangeRequest,
        Self::ProjectWorkflows,
        Self::IssueDevLinks,
        Self::ProjectAppTools,
        Self::InvokeAppTool,
        Self::ScheduleEvm,
    ];

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Start => "agent_run_start",
            Self::Status => "agent_run_status",
            Self::Doc => "agent_run_doc",
            Self::Memory => "agent_run_memory",
            Self::Command => "agent_run_command",
            Self::Continuations => "agent_run_continuations",
            Self::ClaimContinuation => "agent_run_claim_continuation",
            Self::DocsSearch => "docs_search",
            Self::DocsTree => "docs_tree",
            Self::DocsRead => "docs_read",
            Self::DocsComments => "docs_comments",
            Self::DocsVersions => "docs_versions",
            Self::DocsDiff => "docs_diff",
            Self::DocsCreate => "docs_create",
            Self::DocsUpdateSection => "docs_update_section",
            Self::DocsComment => "docs_comment",
            Self::DocsProposeChangeRequest => "docs_propose_change_request",
            Self::ProjectWorkflows => "project_workflows",
            Self::IssueDevLinks => "issue_dev_links",
            Self::ProjectAppTools => "project_app_tools",
            Self::InvokeAppTool => "invoke_app_tool",
            Self::ScheduleEvm => "schedule_evm",
        }
    }

    pub const fn writes(self) -> bool {
        matches!(
            self,
            Self::Start
                | Self::Command
                | Self::ClaimContinuation
                | Self::DocsCreate
                | Self::DocsUpdateSection
                | Self::DocsComment
                | Self::DocsProposeChangeRequest
                | Self::InvokeAppTool
        )
    }

    pub fn visible(self, scopes: &[String]) -> bool {
        let has = |required| scopes.iter().any(|scope| scope == required);
        has("work:runs")
            && has("read:issues")
            && match self {
                Self::Doc => has("read:projects") && has("read:docs"),
                Self::Memory
                | Self::ProjectWorkflows
                | Self::ProjectAppTools
                | Self::InvokeAppTool
                | Self::ScheduleEvm => has("read:projects"),
                Self::Command => has("write:issues"),
                Self::DocsSearch
                | Self::DocsTree
                | Self::DocsRead
                | Self::DocsComments
                | Self::DocsVersions
                | Self::DocsDiff => has("read:docs"),
                Self::DocsCreate | Self::DocsUpdateSection | Self::DocsComment | Self::DocsProposeChangeRequest => {
                    has("write:docs")
                }
                _ => true,
            }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartInput {
    pub issue_id: i64,
    pub lease_id: i64,
    pub delivery: Option<DeliveryInput>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeliveryInput {
    pub id: i64,
    pub receipt: String,
}

impl DeliveryInput {
    pub fn valid(&self) -> bool {
        self.id > 0 && valid_receipt(&self.receipt)
    }
}

pub fn valid_receipt(s: &str) -> bool {
    s.strip_prefix("jcr_")
        .is_some_and(|body| body.len() == 48 && body.bytes().all(|b| b.is_ascii_alphanumeric()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaimContinuation {
    pub lease_id: i64,
    pub observed_claims: i32,
}

impl ClaimContinuation {
    pub fn valid(&self) -> bool {
        self.lease_id > 0 && (0..=5).contains(&self.observed_claims)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocsSearchInput {
    pub q: Option<String>,
    pub cql: Option<String>,
    pub project: Option<String>,
    pub project_id: Option<i64>,
    pub label: Option<String>,
    pub status: Option<String>,
    pub verified: Option<bool>,
    pub limit: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocsTreeInput {
    pub project_id: Option<i64>,
    pub project: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocsReadInput {
    pub page_id: i64,
    pub format: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocsDiffInput {
    pub page_id: i64,
    pub from_version: i64,
    pub to_version: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocsCreateInput {
    pub project_id: Option<i64>,
    pub project_key: Option<String>,
    pub parent_id: Option<i64>,
    pub title: String,
    pub content_markdown: String,
    pub agent_run_id: Option<i64>,
    pub correlation_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocsUpdateSectionInput {
    pub page_id: i64,
    pub heading: String,
    pub content_markdown: String,
    pub create_if_missing: Option<bool>,
    pub agent_run_id: Option<i64>,
    pub correlation_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocsCommentInput {
    pub page_id: i64,
    pub body_markdown: String,
    pub parent_comment_id: Option<i64>,
    pub anchor_id: Option<String>,
    pub agent_run_id: Option<i64>,
    pub correlation_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocsProposeChangeRequestInput {
    pub page_id: i64,
    pub title: String,
    pub description: Option<String>,
    pub content_markdown: Option<String>,
    pub heading: Option<String>,
    pub section_markdown: Option<String>,
    pub agent_run_id: Option<i64>,
    pub correlation_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunId {
    run_id: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunDoc {
    run_id: i64,
    doc_id: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunMemory {
    run_id: i64,
    memory_id: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunCommand {
    run_id: i64,
    input: CommandInput,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunClaim {
    run_id: i64,
    input: ClaimContinuation,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PageIdArg {
    page_id: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectIdArg {
    project_id: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IssueKeyArg {
    key: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvokeAppToolInput {
    pub project_id: i64,
    pub app_id: String,
    pub tool_name: String,
    pub arguments: Option<Value>,
    pub issue_id: Option<i64>,
    pub preview: Option<bool>,
}

pub enum Call {
    Start(StartInput),
    Status(i64),
    Doc(i64, i64),
    Memory(i64, i64),
    Command(i64, CommandInput),
    Continuations,
    ClaimContinuation(i64, ClaimContinuation),
    DocsSearch(DocsSearchInput),
    DocsTree(DocsTreeInput),
    DocsRead(DocsReadInput),
    DocsComments(i64),
    DocsVersions(i64),
    DocsDiff(DocsDiffInput),
    DocsCreate(DocsCreateInput),
    DocsUpdateSection(DocsUpdateSectionInput),
    DocsComment(DocsCommentInput),
    DocsProposeChangeRequest(DocsProposeChangeRequestInput),
    ProjectWorkflows(i64),
    IssueDevLinks(String),
    ProjectAppTools(i64),
    InvokeAppTool(InvokeAppToolInput),
    ScheduleEvm(i64),
}

fn decode<T: DeserializeOwned>(v: Value) -> Result<T, &'static str> {
    serde_json::from_value(v).map_err(|_| "Invalid or unexpected arguments")
}

fn positive(ids: &[i64]) -> Result<(), &'static str> {
    if ids.iter().all(|id| *id > 0) {
        Ok(())
    } else {
        Err("Invalid identifier")
    }
}

fn valid_non_empty(raw: &str, max_len: usize) -> bool {
    !raw.trim().is_empty() && raw.len() <= max_len
}

fn valid_opt_non_empty(raw: Option<&str>, max_len: usize) -> bool {
    raw.is_none_or(|s| valid_non_empty(s, max_len))
}

fn valid_path_segment(raw: &str, max_len: usize) -> bool {
    let trimmed = raw.trim();
    !trimmed.is_empty()
        && trimmed.len() <= max_len
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn valid_correlation_id(raw: Option<&str>) -> bool {
    raw.is_none_or(|s| {
        let trimmed = s.trim();
        !trimmed.is_empty()
            && trimmed.len() <= 128
            && trimmed
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
    })
}

impl Call {
    pub fn parse(kind: Kind, args: Value) -> Result<Self, &'static str> {
        match kind {
            Kind::Start => {
                let v: StartInput = decode(args)?;
                positive(&[v.issue_id, v.lease_id])?;
                if v.delivery.as_ref().is_some_and(|d| !d.valid()) {
                    return Err("Invalid delivery claim");
                }
                Ok(Self::Start(v))
            }
            Kind::Status => {
                let v: RunId = decode(args)?;
                positive(&[v.run_id])?;
                Ok(Self::Status(v.run_id))
            }
            Kind::Doc => {
                let v: RunDoc = decode(args)?;
                positive(&[v.run_id, v.doc_id])?;
                Ok(Self::Doc(v.run_id, v.doc_id))
            }
            Kind::Memory => {
                let v: RunMemory = decode(args)?;
                positive(&[v.run_id, v.memory_id])?;
                Ok(Self::Memory(v.run_id, v.memory_id))
            }
            Kind::Command => {
                let mut v: RunCommand = decode(args)?;
                positive(&[v.run_id])?;
                if !v.input.normalize_and_validate() {
                    return Err("Invalid command");
                }
                Ok(Self::Command(v.run_id, v.input))
            }
            Kind::Continuations => {
                decode::<Empty>(args)?;
                Ok(Self::Continuations)
            }
            Kind::ClaimContinuation => {
                let v: RunClaim = decode(args)?;
                positive(&[v.run_id])?;
                if !v.input.valid() {
                    return Err("Invalid continuation claim");
                }
                Ok(Self::ClaimContinuation(v.run_id, v.input))
            }
            Kind::DocsSearch => {
                let v: DocsSearchInput = decode(args)?;
                if let Some(pid) = v.project_id {
                    positive(&[pid])?;
                }
                if v.limit.is_some_and(|l| !(1..=50).contains(&l)) {
                    return Err("Invalid search limit");
                }
                if !valid_opt_non_empty(v.q.as_deref(), 500)
                    || !valid_opt_non_empty(v.cql.as_deref(), 2000)
                    || !valid_opt_non_empty(v.project.as_deref(), 64)
                    || !valid_opt_non_empty(v.label.as_deref(), 80)
                    || !valid_opt_non_empty(v.status.as_deref(), 32)
                {
                    return Err("Invalid search filter");
                }
                Ok(Self::DocsSearch(v))
            }
            Kind::DocsTree => {
                let v: DocsTreeInput = decode(args)?;
                if v.project_id.is_none() && v.project.is_none() {
                    return Err("Provide project_id or project");
                }
                if let Some(pid) = v.project_id {
                    positive(&[pid])?;
                }
                if let Some(ref sp) = v.project
                    && !valid_path_segment(sp, 64)
                {
                    return Err("Invalid project");
                }
                Ok(Self::DocsTree(v))
            }
            Kind::DocsRead => {
                let v: DocsReadInput = decode(args)?;
                positive(&[v.page_id])?;
                if v.format.as_deref().is_some_and(|f| !matches!(f, "json" | "markdown")) {
                    return Err("Invalid read format");
                }
                Ok(Self::DocsRead(v))
            }
            Kind::DocsComments => {
                let v: PageIdArg = decode(args)?;
                positive(&[v.page_id])?;
                Ok(Self::DocsComments(v.page_id))
            }
            Kind::DocsVersions => {
                let v: PageIdArg = decode(args)?;
                positive(&[v.page_id])?;
                Ok(Self::DocsVersions(v.page_id))
            }
            Kind::DocsDiff => {
                let v: DocsDiffInput = decode(args)?;
                positive(&[v.page_id, v.from_version, v.to_version])?;
                Ok(Self::DocsDiff(v))
            }
            Kind::DocsCreate => {
                let v: DocsCreateInput = decode(args)?;
                if v.project_id.is_none() && v.project_key.is_none() {
                    return Err("Provide project_id or project_key");
                }
                if let Some(pid) = v.project_id {
                    positive(&[pid])?;
                }
                if let Some(ref sk) = v.project_key
                    && !valid_path_segment(sk, 64)
                {
                    return Err("Invalid project_key");
                }
                if let Some(parent_id) = v.parent_id {
                    positive(&[parent_id])?;
                }
                if let Some(run_id) = v.agent_run_id {
                    positive(&[run_id])?;
                }
                if !valid_non_empty(&v.title, 500)
                    || v.content_markdown.len() > 262_144
                    || !valid_correlation_id(v.correlation_id.as_deref())
                {
                    return Err("Invalid document arguments");
                }
                Ok(Self::DocsCreate(v))
            }
            Kind::DocsUpdateSection => {
                let v: DocsUpdateSectionInput = decode(args)?;
                positive(&[v.page_id])?;
                if let Some(run_id) = v.agent_run_id {
                    positive(&[run_id])?;
                }
                if !valid_non_empty(&v.heading, 500)
                    || v.content_markdown.len() > 262_144
                    || !valid_correlation_id(v.correlation_id.as_deref())
                {
                    return Err("Invalid section patch arguments");
                }
                Ok(Self::DocsUpdateSection(v))
            }
            Kind::DocsComment => {
                let v: DocsCommentInput = decode(args)?;
                positive(&[v.page_id])?;
                if let Some(parent_id) = v.parent_comment_id {
                    positive(&[parent_id])?;
                }
                if let Some(run_id) = v.agent_run_id {
                    positive(&[run_id])?;
                }
                if !valid_non_empty(&v.body_markdown, 10_000)
                    || !valid_opt_non_empty(v.anchor_id.as_deref(), 120)
                    || !valid_correlation_id(v.correlation_id.as_deref())
                {
                    return Err("Invalid comment arguments");
                }
                Ok(Self::DocsComment(v))
            }
            Kind::DocsProposeChangeRequest => {
                let v: DocsProposeChangeRequestInput = decode(args)?;
                positive(&[v.page_id])?;
                if let Some(run_id) = v.agent_run_id {
                    positive(&[run_id])?;
                }
                if !valid_non_empty(&v.title, 240)
                    || v.description.as_deref().is_some_and(|d| d.len() > 5000)
                    || v.content_markdown.as_deref().is_some_and(|c| c.len() > 262_144)
                    || v.section_markdown.as_deref().is_some_and(|s| s.len() > 262_144)
                    || !valid_opt_non_empty(v.heading.as_deref(), 500)
                    || (v.heading.is_some() != v.section_markdown.is_some())
                    || (v.content_markdown.is_some() && v.heading.is_some())
                    || !valid_correlation_id(v.correlation_id.as_deref())
                {
                    return Err("Invalid change request arguments");
                }
                Ok(Self::DocsProposeChangeRequest(v))
            }
            Kind::ProjectWorkflows => {
                let v: ProjectIdArg = decode(args)?;
                positive(&[v.project_id])?;
                Ok(Self::ProjectWorkflows(v.project_id))
            }
            Kind::IssueDevLinks => {
                let v: IssueKeyArg = decode(args)?;
                let key = v.key.trim();
                if key.is_empty()
                    || key.len() > 64
                    || !key
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                {
                    return Err("Invalid issue key");
                }
                Ok(Self::IssueDevLinks(key.to_owned()))
            }
            Kind::ProjectAppTools => {
                let v: ProjectIdArg = decode(args)?;
                positive(&[v.project_id])?;
                Ok(Self::ProjectAppTools(v.project_id))
            }
            Kind::InvokeAppTool => {
                let v: InvokeAppToolInput = decode(args)?;
                positive(&[v.project_id])?;
                if let Some(issue_id) = v.issue_id {
                    positive(&[issue_id])?;
                }
                if !valid_non_empty(&v.app_id, 128) || !valid_non_empty(&v.tool_name, 128) {
                    return Err("Invalid app tool target");
                }
                if v.arguments.as_ref().is_some_and(|arg| !arg.is_object()) {
                    return Err("Tool arguments must be a JSON object");
                }
                Ok(Self::InvokeAppTool(v))
            }
            Kind::ScheduleEvm => {
                let v: ProjectIdArg = decode(args)?;
                positive(&[v.project_id])?;
                Ok(Self::ScheduleEvm(v.project_id))
            }
        }
    }

    /// Canonical legacy REST adapter for CLI and stdio. HTTP dispatch uses the
    /// same typed Call and calls host actions directly, never this list of URLs.
    pub fn rest(&self) -> (String, Option<Value>) {
        match self {
            Self::Start(v) => {
                let mut body = json!({"issue_id":v.issue_id,"lease_id":v.lease_id});
                if let Some(d) = &v.delivery {
                    body["delivery"] = json!({"id":d.id,"receipt":d.receipt});
                }
                ("agent-runs".to_owned(), Some(body))
            }
            Self::Status(id) => (format!("agent-runs/{id}"), None),
            Self::Doc(id, doc) => (format!("agent-runs/{id}/docs/{doc}"), None),
            Self::Memory(id, memory) => (format!("agent-runs/{id}/memories/{memory}"), None),
            Self::Command(id, input) => (
                format!("agent-runs/{id}/commands"),
                Some(json!({
                    "operation_key":input.operation_key,"expected_revision":input.expected_revision,"action":input.action,
                })),
            ),
            Self::Continuations => ("agent-runs/continuations".to_owned(), None),
            Self::ClaimContinuation(id, input) => (
                format!("agent-runs/{id}/continuation"),
                Some(json!({
                    "lease_id":input.lease_id,"observed_claims":input.observed_claims,
                })),
            ),
            Self::DocsSearch(_) => ("docs/search".to_owned(), None),
            Self::DocsTree(v) => match v.project_id {
                Some(pid) => (format!("projects/{pid}/docs/tree"), None),
                None => (
                    format!("docs/projects/{}/tree", v.project.as_deref().unwrap_or_default().trim()),
                    None,
                ),
            },
            Self::DocsRead(v) => (format!("docs/{}", v.page_id), None),
            Self::DocsComments(page_id) => (format!("docs/{page_id}/comments"), None),
            Self::DocsVersions(page_id) => (format!("docs/{page_id}/versions"), None),
            Self::DocsDiff(v) => (format!("docs/{}/versions/diff", v.page_id), None),
            Self::DocsCreate(v) => {
                let path = match v.project_id {
                    Some(pid) => format!("projects/{pid}/docs"),
                    None => "docs/pages".to_owned(),
                };
                let mut body = json!({
                    "title": v.title,
                    "content_markdown": v.content_markdown,
                });
                if v.project_id.is_none()
                    && let Some(sk) = &v.project_key
                {
                    body["project_key"] = json!(sk);
                }
                if let Some(parent_id) = v.parent_id {
                    body["parent_id"] = json!(parent_id);
                }
                (path, Some(body))
            }
            Self::DocsUpdateSection(v) => {
                let mut body = json!({
                    "heading": v.heading,
                    "content_markdown": v.content_markdown,
                });
                if let Some(create_if_missing) = v.create_if_missing {
                    body["create_if_missing"] = json!(create_if_missing);
                }
                (format!("docs/{}/sections", v.page_id), Some(body))
            }
            Self::DocsComment(v) => {
                let mut body = json!({
                    "body_markdown": v.body_markdown,
                });
                if let Some(parent_id) = v.parent_comment_id {
                    body["parent_comment_id"] = json!(parent_id);
                }
                if let Some(anchor_id) = &v.anchor_id {
                    body["anchor_id"] = json!(anchor_id);
                }
                (format!("docs/{}/comments", v.page_id), Some(body))
            }
            Self::DocsProposeChangeRequest(v) => {
                let mut body = json!({ "title": v.title });
                if let Some(desc) = &v.description {
                    body["description"] = json!(desc);
                }
                if let Some(md) = &v.content_markdown {
                    body["content_markdown"] = json!(md);
                }
                if let Some(heading) = &v.heading {
                    body["heading"] = json!(heading);
                }
                if let Some(sec_md) = &v.section_markdown {
                    body["section_markdown"] = json!(sec_md);
                }
                (format!("docs/{}/change-requests", v.page_id), Some(body))
            }
            Self::ProjectWorkflows(id) => (format!("projects/{id}/workflows"), None),
            Self::IssueDevLinks(key) => (format!("issues/{key}/dev-links"), None),
            Self::ProjectAppTools(id) => (format!("projects/{id}/apps/tools"), None),
            Self::InvokeAppTool(v) => {
                let mut body = json!({
                    "app_id": v.app_id,
                    "tool_name": v.tool_name,
                    "arguments": v.arguments.clone().unwrap_or_else(|| json!({})),
                    "dry_run": v.preview.unwrap_or(false),
                });
                if let Some(issue_id) = v.issue_id {
                    body["issue_id"] = json!(issue_id);
                }
                (format!("projects/{}/apps/tools/invoke", v.project_id), Some(body))
            }
            Self::ScheduleEvm(id) => (format!("projects/{id}/schedule/evm"), None),
        }
    }
}

pub fn tools(scopes: Option<&[String]>, local_preview: bool) -> Vec<Value> {
    Kind::ALL.into_iter().filter(|kind| scopes.is_none_or(|s| kind.visible(s))).map(|kind| {
        let id = json!({"type":"integer","minimum":1});
        let (description, required, mut props) = match kind {
            Kind::Start => ("Start a run using a current work lease", json!(["issue_id","lease_id"]), json!({
                "issue_id":id,"lease_id":id,"delivery":{"type":"object","required":["id","receipt"],"additionalProperties":false,
                    "properties":{"id":id,"receipt":{"type":"string","writeOnly":true,"minLength":52,"maxLength":52}}}
            })),
            Kind::Status => ("Read the current agent run ledger",json!(["run_id"]),json!({"run_id":id})),
            Kind::Doc => ("Read a visible project document and record its reference",json!(["run_id","doc_id"]),json!({"run_id":id,"doc_id":id})),
            Kind::Memory => ("Read an approved project memory and record its reference",json!(["run_id","memory_id"]),json!({"run_id":id,"memory_id":id})),
            Kind::Command => ("Preview or submit a bounded action for review",json!(["run_id","input"]),json!({
                "run_id":id,
                "input":{"type":"object","required":["operation_key","expected_revision","action"],"additionalProperties":false,"properties":{
                    "operation_key":{"type":"string","pattern":"^[a-zA-Z0-9._-]{1,96}$"},
                    "expected_revision":{"type":"string","pattern":"^[0-9a-f]{64}$"},
                    "action":{"oneOf":[
                        {"type":"object","required":["kind","summary"],"additionalProperties":false,"properties":{"kind":{"const":"summary"},"summary":{"type":"string","maxLength":255}}},
                        {"type":"object","required":["kind","body"],"additionalProperties":false,"properties":{"kind":{"const":"comment"},"body":{"type":"string","maxLength":8000}}},
                        {"type":"object","required":["kind","transition_id"],"additionalProperties":false,"properties":{"kind":{"const":"transition"},"transition_id":id}}
                    ]}
                }}
            })),
            Kind::Continuations => ("List available continuations without claiming them",json!([]),json!({})),
            Kind::ClaimContinuation => ("Claim a continuation using a fresh work lease before executing an approved command",json!(["run_id","input"]),json!({
                "run_id":id,"input":{"type":"object","additionalProperties":false,"required":["lease_id","observed_claims"],
                    "properties":{"lease_id":id,"observed_claims":{"type":"integer","minimum":0,"maximum":5}}}
            })),
            Kind::DocsSearch => ("Search visible Docs pages using text or CQL queries (read:docs)", json!([]), json!({
                "q":{"type":"string","minLength":1,"maxLength":500},
                "cql":{"type":"string","minLength":1,"maxLength":2000},
                "project":{"type":"string","minLength":1,"maxLength":64},
                "project_id":id,
                "label":{"type":"string","minLength":1,"maxLength":80},
                "status":{"type":"string","minLength":1,"maxLength":32},
                "verified":{"type":"boolean"},
                "limit":{"type":"integer","minimum":1,"maximum":50}
            })),
            Kind::DocsTree => ("List the visible Docs hierarchy tree for a project (read:docs)", json!([]), json!({
                "project_id":id,
                "project":{"type":"string","minLength":1,"maxLength":64}
            })),
            Kind::DocsRead => ("Read a visible Docs page as JSON or Markdown (read:docs)", json!(["page_id"]), json!({
                "page_id":id,
                "format":{"type":"string","enum":["json","markdown"]}
            })),
            Kind::DocsComments => ("List comments on a visible Docs page (read:docs)", json!(["page_id"]), json!({
                "page_id":id
            })),
            Kind::DocsVersions => ("List version snapshots for a visible Docs page (read:docs)", json!(["page_id"]), json!({
                "page_id":id
            })),
            Kind::DocsDiff => ("Compare two versions of a visible Docs page (read:docs)", json!(["page_id","from_version","to_version"]), json!({
                "page_id":id,
                "from_version":id,
                "to_version":id
            })),
            Kind::DocsCreate => ("Create a new Docs page from Markdown (write:docs)", json!(["title","content_markdown"]), json!({
                "project_id":id,
                "project_key":{"type":"string","minLength":1,"maxLength":64},
                "parent_id":id,
                "title":{"type":"string","minLength":1,"maxLength":500},
                "content_markdown":{"type":"string","minLength":0,"maxLength":262144},
                "agent_run_id":id,
                "correlation_id":{"type":"string","minLength":1,"maxLength":128}
            })),
            Kind::DocsUpdateSection => ("Update or create a heading section of a Docs page from Markdown; routes to a Change Request when HITL approval is required (write:docs)", json!(["page_id","heading","content_markdown"]), json!({
                "page_id":id,
                "heading":{"type":"string","minLength":1,"maxLength":500},
                "content_markdown":{"type":"string","minLength":0,"maxLength":262144},
                "create_if_missing":{"type":"boolean"},
                "agent_run_id":id,
                "correlation_id":{"type":"string","minLength":1,"maxLength":128}
            })),
            Kind::DocsComment => ("Post a Markdown comment on a Docs page (write:docs)", json!(["page_id","body_markdown"]), json!({
                "page_id":id,
                "body_markdown":{"type":"string","minLength":1,"maxLength":10000},
                "parent_comment_id":id,
                "anchor_id":{"type":"string","minLength":1,"maxLength":120},
                "agent_run_id":id,
                "correlation_id":{"type":"string","minLength":1,"maxLength":128}
            })),
            Kind::DocsProposeChangeRequest => ("Propose a Change Request for a Docs page (write:docs)", json!(["page_id","title"]), json!({
                "page_id":id,
                "title":{"type":"string","minLength":1,"maxLength":240},
                "description":{"type":"string","minLength":0,"maxLength":5000},
                "content_markdown":{"type":"string","minLength":0,"maxLength":262144},
                "heading":{"type":"string","minLength":1,"maxLength":500},
                "section_markdown":{"type":"string","minLength":0,"maxLength":262144},
                "agent_run_id":id,
                "correlation_id":{"type":"string","minLength":1,"maxLength":128}
            })),
            Kind::ProjectWorkflows => (
                "Inspect a project's issue types and priorities (ids for create_issue and update_issue), active workflows, statuses, transitions, and handoff schemas",
                json!(["project_id"]),
                json!({"project_id":id}),
            ),
            Kind::IssueDevLinks => (
                "Inspect verified Git branches/PRs/commits, CI pipelines/deployments, Confluence links, GitLab sync links, and visible linked Native Docs for an issue",
                json!(["key"]),
                json!({"key":{"type":"string","minLength":1,"maxLength":64}}),
            ),
            Kind::ProjectAppTools => (
                "Discover active managed apps, slots, capabilities, contracts, and integration plugins installed in a project",
                json!(["project_id"]),
                json!({"project_id":id}),
            ),
            Kind::InvokeAppTool => (
                "Invoke a declared tool from an active Managed App or Remote Companion App in a project",
                json!(["project_id", "app_id", "tool_name"]),
                json!({
                    "project_id": id,
                    "app_id": {"type": "string", "minLength": 1, "maxLength": 128},
                    "tool_name": {"type": "string", "minLength": 1, "maxLength": 128},
                    "arguments": {"type": "object"},
                    "issue_id": id,
                    "preview": {"type": "boolean"}
                }),
            ),
            Kind::ScheduleEvm => (
                "Compute project ANSI/EIA-748 Earned Value Management metrics (PV, EV, AC, SPI, CPI, EAC, VAC)",
                json!(["project_id"]),
                json!({"project_id":id}),
            ),
        };
        if local_preview { props["dry_run"]=json!({"type":"boolean","description":"Show a local request preview without sending it"}); }
        json!({"name":kind.name(),"description":description,
            "inputSchema":{"type":"object","additionalProperties":false,"properties":props,"required":required}})
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_filters_scope_and_never_advertises_local_dry_run() {
        let scopes = ["work:runs", "read:issues"].map(str::to_owned);
        let visible = tools(Some(&scopes), false);
        assert!(visible.iter().any(|t| t["name"] == "agent_run_status"));
        for denied in [
            "agent_run_doc",
            "agent_run_memory",
            "agent_run_command",
            "docs_search",
            "docs_read",
            "docs_update_section",
        ] {
            assert!(!visible.iter().any(|t| t["name"] == denied));
        }
        assert!(
            visible
                .iter()
                .all(|t| t["inputSchema"]["properties"].get("dry_run").is_none())
        );
        assert!(
            tools(None, true)
                .iter()
                .all(|t| t["inputSchema"]["properties"].get("dry_run").is_some())
        );

        let docs_read_scopes = ["work:runs", "read:issues", "read:docs"].map(str::to_owned);
        let read_visible = tools(Some(&docs_read_scopes), false);
        assert!(read_visible.iter().any(|t| t["name"] == "docs_search"));
        assert!(read_visible.iter().any(|t| t["name"] == "docs_read"));
        assert!(!read_visible.iter().any(|t| t["name"] == "docs_update_section"));

        let docs_write_scopes = ["work:runs", "read:issues", "read:docs", "write:docs"].map(str::to_owned);
        let write_visible = tools(Some(&docs_write_scopes), false);
        assert!(write_visible.iter().any(|t| t["name"] == "docs_update_section"));
        assert!(write_visible.iter().any(|t| t["name"] == "docs_propose_change_request"));
    }

    #[test]
    fn typed_call_cannot_select_a_host_or_smuggle_fields() {
        assert!(Call::parse(Kind::Status, json!({"run_id":1,"url":"http://not-a-target.invalid"})).is_err());
        assert!(
            Call::parse(
                Kind::Start,
                json!({"issue_id":1,"lease_id":1,"delivery":{"id":1,"receipt":"bad"}})
            )
            .is_err()
        );
        let c = Call::parse(Kind::Status, json!({"run_id":48})).unwrap();
        assert_eq!(c.rest(), ("agent-runs/48".to_owned(), None));
        let c = Call::parse(
            Kind::ClaimContinuation,
            json!({"run_id":48,"input":{"lease_id":5,"observed_claims":1}}),
        )
        .unwrap();
        assert_eq!(c.rest().0, "agent-runs/48/continuation");

        assert!(Call::parse(Kind::DocsTree, json!({})).is_err());
        assert!(Call::parse(Kind::DocsTree, json!({"project":"../etc"})).is_err());
        assert!(Call::parse(Kind::DocsRead, json!({"page_id":1,"format":"html"})).is_err());
        assert!(
            Call::parse(
                Kind::DocsProposeChangeRequest,
                json!({"page_id":1,"title":"CR","content_markdown":"x","heading":"H","section_markdown":"y"})
            )
            .is_err()
        );
        let c = Call::parse(
            Kind::DocsUpdateSection,
            json!({"page_id":9,"heading":"API","content_markdown":"Updated","create_if_missing":true}),
        )
        .unwrap();
        assert_eq!(c.rest().0, "docs/9/sections");
    }
}
