use std::collections::HashMap;

use jiff::{Span, Timestamp, ToSpan, civil::Date, tz::TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::ast::{
    ComparisonOp, Expr, FieldRef, HistoryPredicate, JqlError, JqlQuery, Literal, OrderClause, OrderDirection, Value,
    WasTarget,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomFieldType {
    ShortText,
    Paragraph,
    Number,
    Date,
    Datetime,
    SingleSelect,
    MultiSelect,
    Checkbox,
    Radio,
    UserPicker,
    MultiUserPicker,
    Url,
    Labels,
    Formula,
    Rollup,
    Currency,
    IssueRelation,
    CascadingSelect,
    KeyValueList,
    ProgressBar,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomFieldMeta {
    pub id: u64,
    pub name: String,
    pub field_key: String,
    pub field_type: CustomFieldType,
}

/// Resolution context supplied by the caller for compiling a JQL AST into parameterized SQL.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JqlContext {
    pub organization_id: u64,
    pub current_user_id: u64,
    /// Restrict every user operand, including history and nested comparisons,
    /// before consulting the directory or generating a SQL name/email lookup.
    #[serde(default)]
    pub restrict_user_operands: bool,
    /// Agent responses omit custom fields and project rich text to safe prose.
    /// Neither the raw text columns nor their search vectors have that projection.
    #[serde(default)]
    pub restrict_redacted_fields: bool,
    pub now: Timestamp,
    pub groups: HashMap<String, Vec<u64>>,
    pub open_sprint_ids: Vec<u64>,
    pub future_sprint_ids: Vec<u64>,
    pub closed_sprint_ids: Vec<u64>,
    #[serde(default)]
    pub current_sprint_ids: Vec<u64>,
    #[serde(default)]
    pub next_sprint_ids: Vec<u64>,
    #[serde(default)]
    pub previous_sprint_ids: Vec<u64>,
    pub statuses: HashMap<String, u64>,
    pub priorities: HashMap<String, u64>,
    pub issue_types: HashMap<String, u64>,
    pub resolutions: HashMap<String, u64>,
    pub projects: HashMap<String, u64>,
    pub users: HashMap<String, u64>,
    pub teams: HashMap<String, u64>,
    pub labels: HashMap<String, u64>,
    pub components: HashMap<String, u64>,
    pub versions: HashMap<String, u64>,
    pub custom_fields: HashMap<String, CustomFieldMeta>,
    #[serde(default)]
    pub status_categories: HashMap<String, Vec<u64>>,
    #[serde(default)]
    pub priority_ranks: HashMap<u64, i32>,
}

impl Default for JqlContext {
    fn default() -> Self {
        Self {
            organization_id: 0,
            current_user_id: 0,
            restrict_user_operands: false,
            restrict_redacted_fields: false,
            now: Timestamp::UNIX_EPOCH,
            groups: HashMap::new(),
            open_sprint_ids: Vec::new(),
            future_sprint_ids: Vec::new(),
            closed_sprint_ids: Vec::new(),
            current_sprint_ids: Vec::new(),
            next_sprint_ids: Vec::new(),
            previous_sprint_ids: Vec::new(),
            statuses: HashMap::new(),
            priorities: HashMap::new(),
            issue_types: HashMap::new(),
            resolutions: HashMap::new(),
            projects: HashMap::new(),
            users: HashMap::new(),
            teams: HashMap::new(),
            labels: HashMap::new(),
            components: HashMap::new(),
            versions: HashMap::new(),
            custom_fields: HashMap::new(),
            status_categories: HashMap::new(),
            priority_ranks: HashMap::new(),
        }
    }
}

/// Parameter values bound sequentially as `$1`, `$2`, ...
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum JqlParam {
    Bool(bool),
    I64(i64),
    U64(u64),
    F64(f64),
    Str(String),
    Timestamp(Timestamp),
    Date(Date),
    Json(serde_json::Value),
}

/// Parameterized PostgreSQL fragments compiled from a JQL query.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompiledJql {
    pub where_sql: String,
    pub order_by_sql: String,
    pub params: Vec<JqlParam>,
}

/// Convenience helper: parse and compile a JQL string starting at `$1`.
pub fn compile(input: &str, ctx: &JqlContext) -> Result<CompiledJql, JqlError> {
    let query = crate::parser::parse_jql(input)?;
    compile_jql(&query, ctx)
}

/// Convenience helper: parse and compile a JQL string starting at `$start_index`.
pub fn compile_with_offset(input: &str, ctx: &JqlContext, start_index: usize) -> Result<CompiledJql, JqlError> {
    let query = crate::parser::parse_jql(input)?;
    compile_jql_with_offset(&query, ctx, start_index)
}

/// Compile a parsed `JqlQuery` into parameterized SQL starting at `$1`.
pub fn compile_jql(query: &JqlQuery, ctx: &JqlContext) -> Result<CompiledJql, JqlError> {
    compile_jql_with_offset(query, ctx, 1)
}

/// Compile a parsed `JqlQuery` into parameterized SQL starting at `$start_index`
/// so callers can prepend mandatory tenant/permission/security `$1..$k` predicates.
pub fn compile_jql_with_offset(
    query: &JqlQuery,
    ctx: &JqlContext,
    start_index: usize,
) -> Result<CompiledJql, JqlError> {
    let mut compiler = Compiler {
        ctx,
        params: Vec::new(),
        next_index: start_index.max(1),
    };

    let where_sql = match &query.filter {
        Some(expr) => compiler.compile_expr(expr)?,
        None => "TRUE".to_string(),
    };

    let order_by_sql = compiler.compile_order_by(&query.order_by)?;

    Ok(CompiledJql {
        where_sql,
        order_by_sql,
        params: compiler.params,
    })
}

#[derive(Debug, Clone)]
enum ResolvedField {
    Project,
    Status,
    StatusCategory,
    Priority,
    IssueType,
    Resolution,
    Assignee,
    Reporter,
    Watcher,
    Voter,
    Team,
    Sprint,
    Epic,
    Parent,
    Key,
    Id,
    Summary,
    Description,
    Text,
    Labels,
    Component,
    FixVersion,
    AffectedVersion,
    Created,
    Updated,
    Resolved,
    DueDate,
    StartDate,
    StoryPoints,
    OriginalEstimate,
    RemainingEstimate,
    TimeSpent,
    Rank,
    Custom(u64, Option<CustomFieldMeta>),
}

impl ResolvedField {
    fn history_field_name(&self) -> Option<String> {
        match self {
            Self::Status => Some("status_id".into()),
            Self::Assignee => Some("assignee_id".into()),
            Self::Priority => Some("priority_id".into()),
            Self::Resolution => Some("resolution_id".into()),
            Self::IssueType => Some("issue_type_id".into()),
            Self::Sprint => Some("sprint_id".into()),
            Self::Epic => Some("epic_id".into()),
            Self::StoryPoints => Some("story_points".into()),
            Self::Summary => Some("summary".into()),
            Self::Custom(cf_id, _) => Some(format!("cf_{cf_id}")),
            _ => None,
        }
    }
}

enum LookupTarget {
    Id(u64),
    Ids(Vec<u64>),
    Name(String),
    Null,
}

enum DateOrTimestamp {
    Date(Date),
    Timestamp(Timestamp),
}

struct Compiler<'a> {
    ctx: &'a JqlContext,
    params: Vec<JqlParam>,
    next_index: usize,
}

impl<'a> Compiler<'a> {
    fn bind(&mut self, param: JqlParam) -> String {
        let idx = self.next_index;
        self.next_index += 1;
        self.params.push(param);
        format!("${idx}")
    }

    fn resolve_field(&self, field: &FieldRef) -> Result<ResolvedField, JqlError> {
        let resolved = self.lookup_field(field)?;
        // Apply after alias/custom-name resolution, before any predicate or sort is compiled.
        if self.ctx.restrict_redacted_fields
            && matches!(
                resolved,
                ResolvedField::Description | ResolvedField::Text | ResolvedField::Custom(..)
            )
        {
            return Err(JqlError::InvalidValue {
                field: field.display_name(),
                message: "Field unavailable for agent searches; use summary for visible text".into(),
            });
        }
        Ok(resolved)
    }

    fn lookup_field(&self, field: &FieldRef) -> Result<ResolvedField, JqlError> {
        match field {
            FieldRef::CustomField(id) => {
                let meta = self.find_custom_field_by_id(*id);
                Ok(ResolvedField::Custom(*id, meta))
            }
            FieldRef::Standard(name) => {
                let lower = name.trim().to_ascii_lowercase();
                let resolved = match lower.as_str() {
                    "project" => ResolvedField::Project,
                    "status" => ResolvedField::Status,
                    "statuscategory" | "status category" => ResolvedField::StatusCategory,
                    "priority" => ResolvedField::Priority,
                    "issuetype" | "issue_type" | "issue type" | "type" => ResolvedField::IssueType,
                    "resolution" => ResolvedField::Resolution,
                    "assignee" => ResolvedField::Assignee,
                    "reporter" => ResolvedField::Reporter,
                    "watcher" | "watchers" => ResolvedField::Watcher,
                    "voter" | "voters" => ResolvedField::Voter,
                    "team" => ResolvedField::Team,
                    "sprint" => ResolvedField::Sprint,
                    "epic" | "epic link" | "epic_link" => ResolvedField::Epic,
                    "parent" => ResolvedField::Parent,
                    "key" | "issue" | "issuekey" | "issue_key" => ResolvedField::Key,
                    "id" | "issueid" => ResolvedField::Id,
                    "summary" => ResolvedField::Summary,
                    "description" => ResolvedField::Description,
                    "text" => ResolvedField::Text,
                    "labels" | "label" => ResolvedField::Labels,
                    "component" | "components" => ResolvedField::Component,
                    "fixversion" | "fixversions" | "fix version" | "fix_version" => ResolvedField::FixVersion,
                    "affectedversion" | "affectedversions" | "affectsversion" | "affectsversions"
                    | "affected version" | "affects version" | "versions" => ResolvedField::AffectedVersion,
                    "created" | "createddate" | "created_at" => ResolvedField::Created,
                    "updated" | "updateddate" | "updated_at" => ResolvedField::Updated,
                    "resolved" | "resolutiondate" | "resolved_at" => ResolvedField::Resolved,
                    "duedate" | "due" | "due_date" => ResolvedField::DueDate,
                    "startdate" | "start_date" => ResolvedField::StartDate,
                    "storypoints" | "story points" | "story_points" => ResolvedField::StoryPoints,
                    "originalestimate" | "timeoriginalestimate" | "original_estimate" => {
                        ResolvedField::OriginalEstimate
                    }
                    "remainingestimate" | "timeestimate" | "remaining_estimate" => ResolvedField::RemainingEstimate,
                    "timespent" | "time_spent" => ResolvedField::TimeSpent,
                    "rank" => ResolvedField::Rank,
                    _ => {
                        if let Some(meta) = self.find_custom_field_by_name(name) {
                            return Ok(ResolvedField::Custom(meta.id, Some(meta)));
                        }
                        return Err(JqlError::UnknownField {
                            field: name.clone(),
                            line: 1,
                            column: 1,
                        });
                    }
                };
                Ok(resolved)
            }
        }
    }

    fn find_custom_field_by_id(&self, id: u64) -> Option<CustomFieldMeta> {
        let cf_bracket = format!("cf[{id}]");
        let cf_under = format!("cf_{id}");
        if let Some(m) = self.ctx.custom_fields.get(&cf_bracket) {
            return Some(m.clone());
        }
        if let Some(m) = self.ctx.custom_fields.get(&cf_under) {
            return Some(m.clone());
        }
        self.ctx.custom_fields.values().find(|m| m.id == id).cloned()
    }

    fn find_custom_field_by_name(&self, name: &str) -> Option<CustomFieldMeta> {
        if let Some(m) = self.ctx.custom_fields.get(name) {
            return Some(m.clone());
        }
        let target = name.trim();
        self.ctx
            .custom_fields
            .iter()
            .find(|(k, m)| {
                k.eq_ignore_ascii_case(target)
                    || m.name.eq_ignore_ascii_case(target)
                    || m.field_key.eq_ignore_ascii_case(target)
            })
            .map(|(_, m)| m.clone())
    }

    fn compile_expr(&mut self, expr: &Expr) -> Result<String, JqlError> {
        match expr {
            Expr::And(l, r) => {
                let ls = self.compile_expr(l)?;
                let rs = self.compile_expr(r)?;
                Ok(format!("({ls} AND {rs})"))
            }
            Expr::Or(l, r) => {
                let ls = self.compile_expr(l)?;
                let rs = self.compile_expr(r)?;
                Ok(format!("({ls} OR {rs})"))
            }
            Expr::Not(inner) => {
                let s = self.compile_expr(inner)?;
                Ok(format!("(NOT ({s}))"))
            }
            Expr::IsEmpty { field, negated } => {
                let rf = self.resolve_field(field)?;
                self.compile_is_empty(&rf, *negated, &field.display_name())
            }
            Expr::Comparison { field, op, value } => {
                let rf = self.resolve_field(field)?;
                if matches!(value, Value::Literal(Literal::Empty)) {
                    return match op {
                        ComparisonOp::Eq => self.compile_is_empty(&rf, false, &field.display_name()),
                        ComparisonOp::Ne => self.compile_is_empty(&rf, true, &field.display_name()),
                        _ => Err(JqlError::UnsupportedOperator {
                            field: field.display_name(),
                            operator: op.as_str().into(),
                        }),
                    };
                }
                self.compile_comparison(&rf, *op, value, &field.display_name())
            }
            Expr::InList { field, negated, values } => {
                let rf = self.resolve_field(field)?;
                self.compile_in_list(&rf, *negated, values, &field.display_name())
            }
            Expr::Was {
                field,
                negated,
                target,
                predicates,
            } => {
                let rf = self.resolve_field(field)?;
                self.compile_was(&rf, *negated, target, predicates, &field.display_name())
            }
            Expr::Changed { field, predicates } => {
                let rf = self.resolve_field(field)?;
                self.compile_changed(&rf, predicates, &field.display_name())
            }
        }
    }

    fn compile_is_empty(&mut self, field: &ResolvedField, negated: bool, display: &str) -> Result<String, JqlError> {
        let null_cond = if negated { "IS NOT NULL" } else { "IS NULL" };
        match field {
            ResolvedField::Project => Ok(format!("i.project_id {null_cond}")),
            ResolvedField::Status => Ok(format!("i.status_id {null_cond}")),
            ResolvedField::Priority => Ok(format!("i.priority_id {null_cond}")),
            ResolvedField::IssueType => Ok(format!("i.issue_type_id {null_cond}")),
            ResolvedField::Resolution => Ok(format!("i.resolution_id {null_cond}")),
            ResolvedField::Assignee => Ok(format!("i.assignee_id {null_cond}")),
            ResolvedField::Reporter => Ok(format!("i.reporter_id {null_cond}")),
            ResolvedField::Team => Ok(format!("i.team_id {null_cond}")),
            ResolvedField::Sprint => Ok(format!("i.sprint_id {null_cond}")),
            ResolvedField::Epic => Ok(format!("i.epic_id {null_cond}")),
            ResolvedField::Parent => Ok(format!("i.parent_id {null_cond}")),
            ResolvedField::Created => Ok(format!("i.created_at {null_cond}")),
            ResolvedField::Updated => Ok(format!("i.updated_at {null_cond}")),
            ResolvedField::Resolved => Ok(format!("i.resolved_at {null_cond}")),
            ResolvedField::DueDate => Ok(format!("i.due_date {null_cond}")),
            ResolvedField::StartDate => Ok(format!("i.start_date {null_cond}")),
            ResolvedField::StoryPoints => Ok(format!("i.story_points {null_cond}")),
            ResolvedField::OriginalEstimate => Ok(format!("i.original_estimate_minutes {null_cond}")),
            ResolvedField::RemainingEstimate => Ok(format!("i.remaining_estimate_minutes {null_cond}")),
            ResolvedField::TimeSpent => Ok(format!("i.time_spent_minutes {null_cond}")),
            ResolvedField::Summary => {
                if negated {
                    Ok("(i.summary IS NOT NULL AND i.summary <> '')".into())
                } else {
                    Ok("(i.summary IS NULL OR i.summary = '')".into())
                }
            }
            ResolvedField::Description => {
                if negated {
                    Ok("(i.description_text IS NOT NULL AND i.description_text <> '')".into())
                } else {
                    Ok("(i.description_text IS NULL OR i.description_text = '')".into())
                }
            }
            ResolvedField::Labels => {
                let prefix = if negated { "EXISTS" } else { "NOT EXISTS" };
                Ok(format!(
                    "{prefix} (SELECT 1 FROM issue_labels il WHERE il.issue_id = i.id)"
                ))
            }
            ResolvedField::Component => {
                let prefix = if negated { "EXISTS" } else { "NOT EXISTS" };
                Ok(format!(
                    "{prefix} (SELECT 1 FROM issue_components ic WHERE ic.issue_id = i.id)"
                ))
            }
            ResolvedField::FixVersion => {
                let prefix = if negated { "EXISTS" } else { "NOT EXISTS" };
                Ok(format!(
                    "{prefix} (SELECT 1 FROM issue_fix_versions ifv WHERE ifv.issue_id = i.id)"
                ))
            }
            ResolvedField::AffectedVersion => {
                let prefix = if negated { "EXISTS" } else { "NOT EXISTS" };
                Ok(format!(
                    "{prefix} (SELECT 1 FROM issue_affects_versions iav WHERE iav.issue_id = i.id)"
                ))
            }
            ResolvedField::Watcher => {
                let prefix = if negated { "EXISTS" } else { "NOT EXISTS" };
                Ok(format!(
                    "{prefix} (SELECT 1 FROM issue_watchers iw WHERE iw.issue_id = i.id)"
                ))
            }
            ResolvedField::Voter => {
                let prefix = if negated { "EXISTS" } else { "NOT EXISTS" };
                Ok(format!(
                    "{prefix} (SELECT 1 FROM issue_votes iv WHERE iv.issue_id = i.id)"
                ))
            }
            ResolvedField::Custom(cf_id, _) => {
                let p = self.bind(JqlParam::U64(*cf_id));
                let prefix = if negated { "EXISTS" } else { "NOT EXISTS" };
                Ok(format!(
                    "{prefix} (SELECT 1 FROM issue_custom_field_values cfv WHERE cfv.issue_id = i.id AND cfv.custom_field_id = {p} AND cfv.value_json IS NOT NULL AND cfv.value_json <> 'null'::jsonb)"
                ))
            }
            _ => Err(JqlError::UnsupportedOperator {
                field: display.into(),
                operator: if negated { "IS NOT EMPTY" } else { "IS EMPTY" }.into(),
            }),
        }
    }

    fn compile_comparison(
        &mut self,
        field: &ResolvedField,
        op: ComparisonOp,
        value: &Value,
        display: &str,
    ) -> Result<String, JqlError> {
        match field {
            ResolvedField::Project => {
                self.compile_fk_eq("i.project_id", "projects", &self.ctx.projects, true, op, value, display)
            }
            ResolvedField::Status => {
                self.compile_fk_eq("i.status_id", "statuses", &self.ctx.statuses, false, op, value, display)
            }
            ResolvedField::StatusCategory => {
                let s = self.eval_string_value(value, display)?;
                if !self.ctx.status_categories.is_empty() {
                    let norm = s.trim().to_ascii_lowercase();
                    let ids = self.ctx.status_categories.get(&norm).cloned().unwrap_or_default();
                    return self.compile_id_list_predicate("i.status_id", &ids, op == ComparisonOp::Ne);
                }
                let p = self.bind(JqlParam::Str(s));
                match op {
                    ComparisonOp::Eq => Ok(format!(
                        "EXISTS (SELECT 1 FROM statuses s WHERE s.id = i.status_id AND LOWER(s.category) = LOWER({p}))"
                    )),
                    ComparisonOp::Ne => Ok(format!(
                        "NOT EXISTS (SELECT 1 FROM statuses s WHERE s.id = i.status_id AND LOWER(s.category) = LOWER({p}))"
                    )),
                    _ => Err(JqlError::UnsupportedOperator {
                        field: display.into(),
                        operator: op.as_str().into(),
                    }),
                }
            }
            ResolvedField::Priority => {
                if matches!(
                    op,
                    ComparisonOp::Gt | ComparisonOp::Gte | ComparisonOp::Lt | ComparisonOp::Lte
                ) {
                    let target = self.resolve_lookup_value(value, &self.ctx.priorities, display)?;
                    let sql_op = op.as_str();
                    return match target {
                        LookupTarget::Id(id) => {
                            let p = self.bind(JqlParam::U64(id));
                            Ok(format!(
                                "EXISTS (SELECT 1 FROM priorities p1 JOIN priorities p2 ON p2.id = {p} WHERE p1.id = i.priority_id AND p1.rank {sql_op} p2.rank)"
                            ))
                        }
                        LookupTarget::Name(name) => {
                            let p = self.bind(JqlParam::Str(name));
                            Ok(format!(
                                "EXISTS (SELECT 1 FROM priorities p1 JOIN priorities p2 ON (LOWER(p2.name) = LOWER({p}) OR LOWER(p2.slug) = LOWER({p})) WHERE p1.id = i.priority_id AND p1.rank {sql_op} p2.rank)"
                            ))
                        }
                        _ => Err(JqlError::InvalidValue {
                            field: display.into(),
                            message: "Expected single priority value for comparison".into(),
                        }),
                    };
                }
                self.compile_fk_eq(
                    "i.priority_id",
                    "priorities",
                    &self.ctx.priorities,
                    false,
                    op,
                    value,
                    display,
                )
            }
            ResolvedField::IssueType => self.compile_fk_eq(
                "i.issue_type_id",
                "issue_types",
                &self.ctx.issue_types,
                false,
                op,
                value,
                display,
            ),
            ResolvedField::Resolution => {
                if let Value::Literal(Literal::String(s)) = value
                    && s.eq_ignore_ascii_case("unresolved")
                    && lookup_ci(&self.ctx.resolutions, s).is_none()
                {
                    return match op {
                        ComparisonOp::Eq => Ok("i.resolution_id IS NULL".into()),
                        ComparisonOp::Ne => Ok("i.resolution_id IS NOT NULL".into()),
                        _ => Err(JqlError::UnsupportedOperator {
                            field: display.into(),
                            operator: op.as_str().into(),
                        }),
                    };
                }
                self.compile_fk_eq(
                    "i.resolution_id",
                    "resolutions",
                    &self.ctx.resolutions,
                    false,
                    op,
                    value,
                    display,
                )
            }
            ResolvedField::Assignee => self.compile_user_comparison("i.assignee_id", op, value, display),
            ResolvedField::Reporter => self.compile_user_comparison("i.reporter_id", op, value, display),
            ResolvedField::Watcher => self.compile_user_junction_comparison("issue_watchers", "iw", op, value, display),
            ResolvedField::Voter => self.compile_user_junction_comparison("issue_votes", "iv", op, value, display),
            ResolvedField::Team => self.compile_fk_eq("i.team_id", "teams", &self.ctx.teams, false, op, value, display),
            ResolvedField::Sprint => self.compile_sprint_comparison(op, value, display),
            ResolvedField::Epic => self.compile_issue_ref_comparison("i.epic_id", op, value, display),
            ResolvedField::Parent => self.compile_issue_ref_comparison("i.parent_id", op, value, display),
            ResolvedField::Key => self.compile_key_comparison(op, value, display),
            ResolvedField::Id => {
                let id = self.eval_u64_value(value, display)?;
                let p = self.bind(JqlParam::U64(id));
                let sql_op = numeric_sql_op(op, display)?;
                Ok(format!("i.id {sql_op} {p}"))
            }
            ResolvedField::Summary => self.compile_text_col("i.summary", false, op, value, display),
            ResolvedField::Description => self.compile_text_col("i.description_text", true, op, value, display),
            ResolvedField::Text => self.compile_fts_text(op, value, display),
            ResolvedField::Labels => self.compile_junction_comparison(
                "issue_labels",
                "il",
                "label_id",
                "labels",
                &self.ctx.labels,
                op,
                value,
                display,
            ),
            ResolvedField::Component => self.compile_junction_comparison(
                "issue_components",
                "ic",
                "component_id",
                "components",
                &self.ctx.components,
                op,
                value,
                display,
            ),
            ResolvedField::FixVersion => self.compile_junction_comparison(
                "issue_fix_versions",
                "ifv",
                "version_id",
                "versions",
                &self.ctx.versions,
                op,
                value,
                display,
            ),
            ResolvedField::AffectedVersion => self.compile_junction_comparison(
                "issue_affects_versions",
                "iav",
                "version_id",
                "versions",
                &self.ctx.versions,
                op,
                value,
                display,
            ),
            ResolvedField::Created => self.compile_timestamp_col("i.created_at", op, value, display),
            ResolvedField::Updated => self.compile_timestamp_col("i.updated_at", op, value, display),
            ResolvedField::Resolved => self.compile_timestamp_col("i.resolved_at", op, value, display),
            ResolvedField::DueDate => self.compile_date_col("i.due_date", op, value, display),
            ResolvedField::StartDate => self.compile_date_col("i.start_date", op, value, display),
            ResolvedField::StoryPoints => {
                let n = self.eval_f64_value(value, display)?;
                let p = self.bind(JqlParam::F64(n));
                let sql_op = numeric_sql_op(op, display)?;
                Ok(format!("i.story_points {sql_op} {p}"))
            }
            ResolvedField::OriginalEstimate => {
                self.compile_minutes_col("i.original_estimate_minutes", op, value, display)
            }
            ResolvedField::RemainingEstimate => {
                self.compile_minutes_col("i.remaining_estimate_minutes", op, value, display)
            }
            ResolvedField::TimeSpent => self.compile_minutes_col("i.time_spent_minutes", op, value, display),
            ResolvedField::Rank => self.compile_text_col("i.rank", false, op, value, display),
            ResolvedField::Custom(cf_id, meta) => {
                self.compile_custom_comparison(*cf_id, meta.as_ref(), op, value, display)
            }
        }
    }

    fn compile_in_list(
        &mut self,
        field: &ResolvedField,
        negated: bool,
        values: &[Value],
        display: &str,
    ) -> Result<String, JqlError> {
        let mut parts = Vec::with_capacity(values.len());
        for val in values {
            if matches!(val, Value::Literal(Literal::Empty)) {
                parts.push(self.compile_is_empty(field, false, display)?);
            } else {
                parts.push(self.compile_comparison(field, ComparisonOp::Eq, val, display)?);
            }
        }

        let joined = if parts.len() == 1 {
            parts.into_iter().next().unwrap()
        } else {
            format!("({})", parts.join(" OR "))
        };

        if negated {
            Ok(format!("(NOT ({joined}))"))
        } else {
            Ok(joined)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn compile_fk_eq(
        &mut self,
        col: &str,
        table: &str,
        map: &HashMap<String, u64>,
        has_key_col: bool,
        op: ComparisonOp,
        value: &Value,
        display: &str,
    ) -> Result<String, JqlError> {
        if !matches!(op, ComparisonOp::Eq | ComparisonOp::Ne) {
            return Err(JqlError::UnsupportedOperator {
                field: display.into(),
                operator: op.as_str().into(),
            });
        }
        let target = self.resolve_lookup_value(value, map, display)?;
        match target {
            LookupTarget::Null => {
                if op == ComparisonOp::Eq {
                    Ok(format!("{col} IS NULL"))
                } else {
                    Ok(format!("{col} IS NOT NULL"))
                }
            }
            LookupTarget::Id(id) => {
                let p = self.bind(JqlParam::U64(id));
                let sql_op = if op == ComparisonOp::Eq { "=" } else { "<>" };
                Ok(format!("{col} {sql_op} {p}"))
            }
            LookupTarget::Ids(ids) => self.compile_id_list_predicate(col, &ids, op == ComparisonOp::Ne),
            LookupTarget::Name(name) => {
                let p = self.bind(JqlParam::Str(name));
                let exists = if has_key_col {
                    format!(
                        "EXISTS (SELECT 1 FROM {table} r WHERE r.id = {col} AND (UPPER(r.key) = UPPER({p}) OR LOWER(r.name) = LOWER({p})))"
                    )
                } else {
                    format!(
                        "EXISTS (SELECT 1 FROM {table} r WHERE r.id = {col} AND (LOWER(r.name) = LOWER({p}) OR LOWER(r.slug) = LOWER({p})))"
                    )
                };
                if op == ComparisonOp::Ne {
                    Ok(format!("NOT {exists}"))
                } else {
                    Ok(exists)
                }
            }
        }
    }

    fn compile_user_comparison(
        &mut self,
        col: &str,
        op: ComparisonOp,
        value: &Value,
        display: &str,
    ) -> Result<String, JqlError> {
        if !matches!(op, ComparisonOp::Eq | ComparisonOp::Ne) {
            return Err(JqlError::UnsupportedOperator {
                field: display.into(),
                operator: op.as_str().into(),
            });
        }
        let target = self.resolve_user_target(value, display)?;
        match target {
            LookupTarget::Null => {
                if op == ComparisonOp::Eq {
                    Ok(format!("{col} IS NULL"))
                } else {
                    Ok(format!("{col} IS NOT NULL"))
                }
            }
            LookupTarget::Id(id) => {
                let p = self.bind(JqlParam::U64(id));
                let sql_op = if op == ComparisonOp::Eq { "=" } else { "<>" };
                Ok(format!("{col} {sql_op} {p}"))
            }
            LookupTarget::Ids(ids) => self.compile_id_list_predicate(col, &ids, op == ComparisonOp::Ne),
            LookupTarget::Name(name) => {
                let p = self.bind(JqlParam::Str(name));
                let exists = format!(
                    "EXISTS (SELECT 1 FROM users u WHERE u.id = {col} AND (LOWER(u.email) = LOWER({p}) OR LOWER(u.name) = LOWER({p})))"
                );
                if op == ComparisonOp::Ne {
                    Ok(format!("NOT {exists}"))
                } else {
                    Ok(exists)
                }
            }
        }
    }

    fn compile_user_junction_comparison(
        &mut self,
        table: &str,
        alias: &str,
        op: ComparisonOp,
        value: &Value,
        display: &str,
    ) -> Result<String, JqlError> {
        if !matches!(op, ComparisonOp::Eq | ComparisonOp::Ne) {
            return Err(JqlError::UnsupportedOperator {
                field: display.into(),
                operator: op.as_str().into(),
            });
        }
        let target = self.resolve_user_target(value, display)?;
        let prefix = if op == ComparisonOp::Ne { "NOT EXISTS" } else { "EXISTS" };
        match target {
            LookupTarget::Id(id) => {
                let p = self.bind(JqlParam::U64(id));
                Ok(format!(
                    "{prefix} (SELECT 1 FROM {table} {alias} WHERE {alias}.issue_id = i.id AND {alias}.user_id = {p})"
                ))
            }
            LookupTarget::Ids(ids) => {
                if ids.is_empty() {
                    return Ok(if op == ComparisonOp::Ne { "TRUE" } else { "FALSE" }.into());
                }
                let mut placeholders = Vec::with_capacity(ids.len());
                for id in ids {
                    placeholders.push(self.bind(JqlParam::U64(id)));
                }
                Ok(format!(
                    "{prefix} (SELECT 1 FROM {table} {alias} WHERE {alias}.issue_id = i.id AND {alias}.user_id IN ({}))",
                    placeholders.join(", ")
                ))
            }
            LookupTarget::Name(name) => {
                let p = self.bind(JqlParam::Str(name));
                Ok(format!(
                    "{prefix} (SELECT 1 FROM {table} {alias} JOIN users u ON u.id = {alias}.user_id WHERE {alias}.issue_id = i.id AND (LOWER(u.email) = LOWER({p}) OR LOWER(u.name) = LOWER({p})))"
                ))
            }
            LookupTarget::Null => Err(JqlError::InvalidValue {
                field: display.into(),
                message: "Unexpected EMPTY value".into(),
            }),
        }
    }

    fn compile_sprint_comparison(
        &mut self,
        op: ComparisonOp,
        value: &Value,
        display: &str,
    ) -> Result<String, JqlError> {
        if !matches!(op, ComparisonOp::Eq | ComparisonOp::Ne) {
            return Err(JqlError::UnsupportedOperator {
                field: display.into(),
                operator: op.as_str().into(),
            });
        }
        match value {
            Value::FunctionCall(name, args) => {
                let ids = self.eval_sprint_function(name, args)?;
                self.compile_id_list_predicate("i.sprint_id", &ids, op == ComparisonOp::Ne)
            }
            Value::Literal(Literal::Int(n)) if *n >= 0 => {
                let p = self.bind(JqlParam::U64(*n as u64));
                let sql_op = if op == ComparisonOp::Eq { "=" } else { "<>" };
                Ok(format!("i.sprint_id {sql_op} {p}"))
            }
            Value::Literal(Literal::String(s)) => {
                let lower = s.trim().to_ascii_lowercase();
                if lower == "@current" {
                    let ids = if !self.ctx.current_sprint_ids.is_empty() {
                        self.ctx.current_sprint_ids.clone()
                    } else {
                        self.ctx.open_sprint_ids.clone()
                    };
                    return self.compile_id_list_predicate("i.sprint_id", &ids, op == ComparisonOp::Ne);
                }
                if lower == "@next" {
                    let ids = if !self.ctx.next_sprint_ids.is_empty() {
                        self.ctx.next_sprint_ids.clone()
                    } else {
                        self.ctx.future_sprint_ids.first().copied().into_iter().collect()
                    };
                    return self.compile_id_list_predicate("i.sprint_id", &ids, op == ComparisonOp::Ne);
                }
                if lower == "@previous" {
                    let ids = if !self.ctx.previous_sprint_ids.is_empty() {
                        self.ctx.previous_sprint_ids.clone()
                    } else {
                        self.ctx.closed_sprint_ids.first().copied().into_iter().collect()
                    };
                    return self.compile_id_list_predicate("i.sprint_id", &ids, op == ComparisonOp::Ne);
                }
                if let Ok(id) = s.parse::<u64>() {
                    let p = self.bind(JqlParam::U64(id));
                    let sql_op = if op == ComparisonOp::Eq { "=" } else { "<>" };
                    Ok(format!("i.sprint_id {sql_op} {p}"))
                } else {
                    let p = self.bind(JqlParam::Str(s.clone()));
                    let exists = format!(
                        "EXISTS (SELECT 1 FROM sprints sp WHERE sp.id = i.sprint_id AND LOWER(sp.name) = LOWER({p}))"
                    );
                    if op == ComparisonOp::Ne {
                        Ok(format!("NOT {exists}"))
                    } else {
                        Ok(exists)
                    }
                }
            }
            Value::Literal(Literal::Empty) => {
                if op == ComparisonOp::Eq {
                    Ok("i.sprint_id IS NULL".into())
                } else {
                    Ok("i.sprint_id IS NOT NULL".into())
                }
            }
            _ => Err(JqlError::InvalidValue {
                field: display.into(),
                message: "Expected sprint name, ID, or sprint function (openSprints, futureSprints, closedSprints)"
                    .into(),
            }),
        }
    }

    fn compile_issue_ref_comparison(
        &mut self,
        col: &str,
        op: ComparisonOp,
        value: &Value,
        display: &str,
    ) -> Result<String, JqlError> {
        if !matches!(op, ComparisonOp::Eq | ComparisonOp::Ne) {
            return Err(JqlError::UnsupportedOperator {
                field: display.into(),
                operator: op.as_str().into(),
            });
        }
        match value {
            Value::Literal(Literal::Int(n)) if *n >= 0 => {
                let p = self.bind(JqlParam::U64(*n as u64));
                let sql_op = if op == ComparisonOp::Eq { "=" } else { "<>" };
                Ok(format!("{col} {sql_op} {p}"))
            }
            Value::Literal(Literal::String(s)) => {
                if let Ok(id) = s.parse::<u64>() {
                    let p = self.bind(JqlParam::U64(id));
                    let sql_op = if op == ComparisonOp::Eq { "=" } else { "<>" };
                    Ok(format!("{col} {sql_op} {p}"))
                } else {
                    let p_key = self.bind(JqlParam::Str(s.to_ascii_uppercase()));
                    let p_org = self.bind(JqlParam::U64(self.ctx.organization_id));
                    let exists = format!(
                        "EXISTS (SELECT 1 FROM issues ref_i WHERE ref_i.id = {col} AND ref_i.organization_id = {p_org} AND UPPER(ref_i.key) = {p_key})"
                    );
                    if op == ComparisonOp::Ne {
                        Ok(format!("NOT {exists}"))
                    } else {
                        Ok(exists)
                    }
                }
            }
            _ => Err(JqlError::InvalidValue {
                field: display.into(),
                message: "Expected issue key or ID".into(),
            }),
        }
    }

    fn compile_key_comparison(&mut self, op: ComparisonOp, value: &Value, display: &str) -> Result<String, JqlError> {
        if let Value::FunctionCall(name, args) = value {
            if !matches!(op, ComparisonOp::Eq | ComparisonOp::Ne) {
                return Err(JqlError::UnsupportedOperator {
                    field: display.into(),
                    operator: op.as_str().into(),
                });
            }
            let lower = name.to_ascii_lowercase();
            let expr = match lower.as_str() {
                "linkedissues" => {
                    if args.is_empty() || args.len() > 2 {
                        return Err(JqlError::InvalidFunction {
                            name: name.clone(),
                            message: "linkedIssues expects 1 or 2 arguments: linkedIssues(issueKey[, linkType])".into(),
                        });
                    }
                    let target_key = args[0].trim();
                    let p_org = self.bind(JqlParam::U64(self.ctx.organization_id));
                    let p_key = self.bind(JqlParam::Str(target_key.to_ascii_uppercase()));
                    if let Some(link_type_arg) = args.get(1) {
                        let normalized_lt = link_type_arg.trim().to_ascii_lowercase().replace([' ', '-'], "_");
                        let p_lt = self.bind(JqlParam::Str(normalized_lt));
                        format!(
                            "EXISTS (SELECT 1 FROM issue_links il JOIN issues ref_i ON ref_i.organization_id = {p_org} AND UPPER(ref_i.key) = {p_key} WHERE LOWER(il.link_type) = {p_lt} AND ((il.source_issue_id = ref_i.id AND il.target_issue_id = i.id) OR (il.target_issue_id = ref_i.id AND il.source_issue_id = i.id)))"
                        )
                    } else {
                        format!(
                            "EXISTS (SELECT 1 FROM issue_links il JOIN issues ref_i ON ref_i.organization_id = {p_org} AND UPPER(ref_i.key) = {p_key} WHERE (il.source_issue_id = ref_i.id AND il.target_issue_id = i.id) OR (il.target_issue_id = ref_i.id AND il.source_issue_id = i.id))"
                        )
                    }
                }
                "childissuesof" => {
                    if args.len() != 1 {
                        return Err(JqlError::InvalidFunction {
                            name: name.clone(),
                            message: "childIssuesOf expects 1 argument: childIssuesOf(issueKey)".into(),
                        });
                    }
                    let root_key = args[0].trim();
                    let p_org = self.bind(JqlParam::U64(self.ctx.organization_id));
                    let p_key = self.bind(JqlParam::Str(root_key.to_ascii_uppercase()));
                    format!(
                        "i.id IN (WITH RECURSIVE tree AS (SELECT c.id, ARRAY[c.id] AS visited, 1 AS depth FROM issues c JOIN issues root ON (root.id = c.parent_id OR root.id = c.epic_id) WHERE root.organization_id = {p_org} AND UPPER(root.key) = {p_key} AND c.organization_id = {p_org} AND c.deleted_at IS NULL UNION ALL SELECT nxt.id, tree.visited || nxt.id, tree.depth + 1 FROM issues nxt JOIN tree ON nxt.parent_id = tree.id WHERE nxt.organization_id = {p_org} AND nxt.deleted_at IS NULL AND tree.depth < 8 AND NOT (nxt.id = ANY(tree.visited))) SELECT id FROM tree)"
                    )
                }
                _ => {
                    return Err(JqlError::InvalidFunction {
                        name: name.clone(),
                        message: "Expected linkedIssues(issueKey[, linkType]) or childIssuesOf(issueKey)".into(),
                    });
                }
            };
            return Ok(if op == ComparisonOp::Ne {
                format!("NOT ({expr})")
            } else {
                expr
            });
        }

        let s = self.eval_string_value(value, display)?;
        match op {
            ComparisonOp::Eq => {
                let p = self.bind(JqlParam::Str(s.to_ascii_uppercase()));
                Ok(format!("UPPER(i.key) = {p}"))
            }
            ComparisonOp::Ne => {
                let p = self.bind(JqlParam::Str(s.to_ascii_uppercase()));
                Ok(format!("UPPER(i.key) <> {p}"))
            }
            ComparisonOp::Contains => {
                let p = self.bind(JqlParam::Str(wrap_ilike_pattern(&s)));
                Ok(format!("i.key ILIKE {p} ESCAPE '\\'"))
            }
            ComparisonOp::NotContains => {
                let p = self.bind(JqlParam::Str(wrap_ilike_pattern(&s)));
                Ok(format!("i.key NOT ILIKE {p} ESCAPE '\\'"))
            }
            ComparisonOp::Gt | ComparisonOp::Gte | ComparisonOp::Lt | ComparisonOp::Lte => {
                let p = self.bind(JqlParam::Str(s.to_ascii_uppercase()));
                let sql_op = op.as_str();
                Ok(format!("UPPER(i.key) {sql_op} {p}"))
            }
        }
    }

    fn compile_text_col(
        &mut self,
        col: &str,
        nullable: bool,
        op: ComparisonOp,
        value: &Value,
        display: &str,
    ) -> Result<String, JqlError> {
        let s = self.eval_string_value(value, display)?;
        match op {
            ComparisonOp::Eq => {
                let p = self.bind(JqlParam::Str(s));
                Ok(format!("{col} = {p}"))
            }
            ComparisonOp::Ne => {
                let p = self.bind(JqlParam::Str(s));
                if nullable {
                    Ok(format!("({col} IS NULL OR {col} <> {p})"))
                } else {
                    Ok(format!("{col} <> {p}"))
                }
            }
            ComparisonOp::Contains => {
                let p = self.bind(JqlParam::Str(wrap_ilike_pattern(&s)));
                Ok(format!("{col} ILIKE {p} ESCAPE '\\'"))
            }
            ComparisonOp::NotContains => {
                let p = self.bind(JqlParam::Str(wrap_ilike_pattern(&s)));
                if nullable {
                    Ok(format!("({col} IS NULL OR {col} NOT ILIKE {p} ESCAPE '\\')"))
                } else {
                    Ok(format!("{col} NOT ILIKE {p} ESCAPE '\\'"))
                }
            }
            ComparisonOp::Gt | ComparisonOp::Gte | ComparisonOp::Lt | ComparisonOp::Lte => {
                let p = self.bind(JqlParam::Str(s));
                let sql_op = op.as_str();
                Ok(format!("{col} {sql_op} {p}"))
            }
        }
    }

    fn compile_fts_text(&mut self, op: ComparisonOp, value: &Value, display: &str) -> Result<String, JqlError> {
        let s = self.eval_string_value(value, display)?;
        match op {
            ComparisonOp::Contains | ComparisonOp::Eq => {
                let p_fts = self.bind(JqlParam::Str(s.clone()));
                let p_like = self.bind(JqlParam::Str(wrap_ilike_pattern(&s)));
                Ok(format!(
                    "(i.fts_vector @@ websearch_to_tsquery('english', {p_fts}) OR i.summary ILIKE {p_like} ESCAPE '\\' OR i.key ILIKE {p_like} ESCAPE '\\')"
                ))
            }
            ComparisonOp::NotContains | ComparisonOp::Ne => {
                let p_fts = self.bind(JqlParam::Str(s.clone()));
                let p_like = self.bind(JqlParam::Str(wrap_ilike_pattern(&s)));
                Ok(format!(
                    "NOT (i.fts_vector @@ websearch_to_tsquery('english', {p_fts}) OR i.summary ILIKE {p_like} ESCAPE '\\' OR i.key ILIKE {p_like} ESCAPE '\\')"
                ))
            }
            _ => Err(JqlError::UnsupportedOperator {
                field: display.into(),
                operator: op.as_str().into(),
            }),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn compile_junction_comparison(
        &mut self,
        junction_table: &str,
        alias: &str,
        fk_col: &str,
        ref_table: &str,
        map: &HashMap<String, u64>,
        op: ComparisonOp,
        value: &Value,
        display: &str,
    ) -> Result<String, JqlError> {
        if !matches!(op, ComparisonOp::Eq | ComparisonOp::Ne) {
            return Err(JqlError::UnsupportedOperator {
                field: display.into(),
                operator: op.as_str().into(),
            });
        }
        let target = self.resolve_lookup_value(value, map, display)?;
        let prefix = if op == ComparisonOp::Ne { "NOT EXISTS" } else { "EXISTS" };
        match target {
            LookupTarget::Id(id) => {
                let p = self.bind(JqlParam::U64(id));
                Ok(format!(
                    "{prefix} (SELECT 1 FROM {junction_table} {alias} WHERE {alias}.issue_id = i.id AND {alias}.{fk_col} = {p})"
                ))
            }
            LookupTarget::Name(name) => {
                let p = self.bind(JqlParam::Str(name));
                Ok(format!(
                    "{prefix} (SELECT 1 FROM {junction_table} {alias} JOIN {ref_table} r ON r.id = {alias}.{fk_col} WHERE {alias}.issue_id = i.id AND LOWER(r.name) = LOWER({p}))"
                ))
            }
            _ => Err(JqlError::InvalidValue {
                field: display.into(),
                message: "Expected single value".into(),
            }),
        }
    }

    fn compile_timestamp_col(
        &mut self,
        col: &str,
        op: ComparisonOp,
        value: &Value,
        display: &str,
    ) -> Result<String, JqlError> {
        let dt = self.eval_date_or_timestamp(value, display)?;
        match dt {
            DateOrTimestamp::Timestamp(ts) => {
                let p = self.bind(JqlParam::Timestamp(ts));
                let sql_op = numeric_sql_op(op, display)?;
                Ok(format!("{col} {sql_op} {p}"))
            }
            DateOrTimestamp::Date(date) => {
                let (day_start, next_day_start) = date_day_bounds(date, display)?;
                match op {
                    ComparisonOp::Eq => {
                        let p1 = self.bind(JqlParam::Timestamp(day_start));
                        let p2 = self.bind(JqlParam::Timestamp(next_day_start));
                        Ok(format!("({col} >= {p1} AND {col} < {p2})"))
                    }
                    ComparisonOp::Ne => {
                        let p1 = self.bind(JqlParam::Timestamp(day_start));
                        let p2 = self.bind(JqlParam::Timestamp(next_day_start));
                        Ok(format!("({col} < {p1} OR {col} >= {p2})"))
                    }
                    ComparisonOp::Gt => {
                        let p = self.bind(JqlParam::Timestamp(next_day_start));
                        Ok(format!("{col} >= {p}"))
                    }
                    ComparisonOp::Gte => {
                        let p = self.bind(JqlParam::Timestamp(day_start));
                        Ok(format!("{col} >= {p}"))
                    }
                    ComparisonOp::Lt => {
                        let p = self.bind(JqlParam::Timestamp(day_start));
                        Ok(format!("{col} < {p}"))
                    }
                    ComparisonOp::Lte => {
                        let p = self.bind(JqlParam::Timestamp(next_day_start));
                        Ok(format!("{col} < {p}"))
                    }
                    _ => Err(JqlError::UnsupportedOperator {
                        field: display.into(),
                        operator: op.as_str().into(),
                    }),
                }
            }
        }
    }

    fn compile_date_col(
        &mut self,
        col: &str,
        op: ComparisonOp,
        value: &Value,
        display: &str,
    ) -> Result<String, JqlError> {
        let dt = self.eval_date_or_timestamp(value, display)?;
        let date = match dt {
            DateOrTimestamp::Date(d) => d,
            DateOrTimestamp::Timestamp(ts) => ts.to_zoned_datetime(TimeZone::UTC).date(),
        };
        let p = self.bind(JqlParam::Date(date));
        let sql_op = numeric_sql_op(op, display)?;
        Ok(format!("{col} {sql_op} {p}"))
    }

    fn compile_minutes_col(
        &mut self,
        col: &str,
        op: ComparisonOp,
        value: &Value,
        display: &str,
    ) -> Result<String, JqlError> {
        let mins = match value {
            Value::Literal(Literal::Int(n)) => *n,
            Value::Literal(Literal::Float(f)) => f.round() as i64,
            Value::Literal(Literal::Duration(d)) => parse_duration_minutes(d, display)?,
            Value::Literal(Literal::String(s)) => {
                if let Ok(n) = s.parse::<i64>() {
                    n
                } else {
                    parse_duration_minutes(s, display)?
                }
            }
            _ => {
                return Err(JqlError::InvalidValue {
                    field: display.into(),
                    message: "Expected integer minutes or duration (e.g. 2h, 30m)".into(),
                });
            }
        };
        let p = self.bind(JqlParam::I64(mins));
        let sql_op = numeric_sql_op(op, display)?;
        Ok(format!("{col} {sql_op} {p}"))
    }

    fn compile_custom_comparison(
        &mut self,
        cf_id: u64,
        meta: Option<&CustomFieldMeta>,
        op: ComparisonOp,
        value: &Value,
        display: &str,
    ) -> Result<String, JqlError> {
        let inferred_type = meta.map(|m| m.field_type).unwrap_or_else(|| match value {
            Value::Literal(Literal::Int(_) | Literal::Float(_)) => CustomFieldType::Number,
            Value::Literal(Literal::Duration(_)) => CustomFieldType::Datetime,
            Value::FunctionCall(name, _) if is_date_function(name) => CustomFieldType::Datetime,
            _ => CustomFieldType::ShortText,
        });

        if self.ctx.restrict_user_operands
            && matches!(
                inferred_type,
                CustomFieldType::UserPicker | CustomFieldType::MultiUserPicker
            )
            && !matches!(op, ComparisonOp::Eq | ComparisonOp::Ne)
        {
            return Err(JqlError::UnsupportedOperator {
                field: display.into(),
                operator: op.as_str().into(),
            });
        }

        match op {
            ComparisonOp::Contains | ComparisonOp::NotContains => {
                let s = self.eval_string_value(value, display)?;
                let p_id = self.bind(JqlParam::U64(cf_id));
                let p_like = self.bind(JqlParam::Str(wrap_ilike_pattern(&s)));
                if op == ComparisonOp::Contains {
                    Ok(format!(
                        "EXISTS (SELECT 1 FROM issue_custom_field_values cfv WHERE cfv.issue_id = i.id AND cfv.custom_field_id = {p_id} AND cfv.value_text ILIKE {p_like} ESCAPE '\\')"
                    ))
                } else {
                    Ok(format!(
                        "NOT EXISTS (SELECT 1 FROM issue_custom_field_values cfv WHERE cfv.issue_id = i.id AND cfv.custom_field_id = {p_id} AND cfv.value_text ILIKE {p_like} ESCAPE '\\')"
                    ))
                }
            }
            ComparisonOp::Gt | ComparisonOp::Gte | ComparisonOp::Lt | ComparisonOp::Lte => {
                let sql_op = op.as_str();
                match inferred_type {
                    CustomFieldType::Date | CustomFieldType::Datetime => {
                        let p_id = self.bind(JqlParam::U64(cf_id));
                        let cond = self.compile_cf_date_predicate("cfv.value_date", op, value, display)?;
                        Ok(format!(
                            "EXISTS (SELECT 1 FROM issue_custom_field_values cfv WHERE cfv.issue_id = i.id AND cfv.custom_field_id = {p_id} AND {cond})"
                        ))
                    }
                    _ => {
                        let n = self.eval_f64_value(value, display)?;
                        let p_id = self.bind(JqlParam::U64(cf_id));
                        let p_val = self.bind(JqlParam::F64(n));
                        Ok(format!(
                            "EXISTS (SELECT 1 FROM issue_custom_field_values cfv WHERE cfv.issue_id = i.id AND cfv.custom_field_id = {p_id} AND cfv.value_number {sql_op} {p_val})"
                        ))
                    }
                }
            }
            ComparisonOp::Eq | ComparisonOp::Ne => {
                let cf_key = format!("cf_{cf_id}");
                match inferred_type {
                    CustomFieldType::Number | CustomFieldType::Currency | CustomFieldType::ProgressBar => {
                        let n = self.eval_f64_value(value, display)?;
                        let p_id = self.bind(JqlParam::U64(cf_id));
                        let p_val = self.bind(JqlParam::F64(n));
                        let sql_op = if op == ComparisonOp::Eq { "=" } else { "<>" };
                        Ok(format!(
                            "EXISTS (SELECT 1 FROM issue_custom_field_values cfv WHERE cfv.issue_id = i.id AND cfv.custom_field_id = {p_id} AND cfv.value_number {sql_op} {p_val})"
                        ))
                    }
                    CustomFieldType::Date | CustomFieldType::Datetime => {
                        let p_id = self.bind(JqlParam::U64(cf_id));
                        let cond = self.compile_cf_date_predicate("cfv.value_date", op, value, display)?;
                        Ok(format!(
                            "EXISTS (SELECT 1 FROM issue_custom_field_values cfv WHERE cfv.issue_id = i.id AND cfv.custom_field_id = {p_id} AND {cond})"
                        ))
                    }
                    CustomFieldType::MultiSelect | CustomFieldType::MultiUserPicker | CustomFieldType::Labels => {
                        let json_item = match inferred_type {
                            CustomFieldType::MultiUserPicker => match self.resolve_user_target(value, display)? {
                                LookupTarget::Id(id) => json!([id]),
                                LookupTarget::Ids(ids) => {
                                    if ids.is_empty() {
                                        return Ok(if op == ComparisonOp::Ne { "TRUE" } else { "FALSE" }.into());
                                    }
                                    let mut branches = Vec::with_capacity(ids.len());
                                    for id in ids {
                                        let mut obj = serde_json::Map::new();
                                        obj.insert(cf_key.clone(), json!([id]));
                                        let p = self.bind(JqlParam::Json(serde_json::Value::Object(obj)));
                                        branches.push(format!("i.custom_fields @> {p}"));
                                    }
                                    let joined = format!("({})", branches.join(" OR "));
                                    return Ok(if op == ComparisonOp::Ne {
                                        format!("NOT {joined}")
                                    } else {
                                        joined
                                    });
                                }
                                LookupTarget::Name(s) => json!([s]),
                                LookupTarget::Null => json!([]),
                            },
                            _ => {
                                let s = self.eval_string_value(value, display)?;
                                json!([s])
                            }
                        };
                        let mut obj = serde_json::Map::new();
                        obj.insert(cf_key, json_item);
                        let p = self.bind(JqlParam::Json(serde_json::Value::Object(obj)));
                        if op == ComparisonOp::Eq {
                            Ok(format!("i.custom_fields @> {p}"))
                        } else {
                            Ok(format!("NOT (i.custom_fields @> {p})"))
                        }
                    }
                    CustomFieldType::Checkbox => {
                        let json_val = match value {
                            Value::Literal(Literal::String(s)) if s.eq_ignore_ascii_case("true") => {
                                json!(true)
                            }
                            Value::Literal(Literal::String(s)) if s.eq_ignore_ascii_case("false") => {
                                json!(false)
                            }
                            _ => json!(self.eval_string_value(value, display)?),
                        };
                        let mut obj = serde_json::Map::new();
                        obj.insert(cf_key, json_val);
                        let p = self.bind(JqlParam::Json(serde_json::Value::Object(obj)));
                        if op == ComparisonOp::Eq {
                            Ok(format!("i.custom_fields @> {p}"))
                        } else {
                            Ok(format!("NOT (i.custom_fields @> {p})"))
                        }
                    }
                    CustomFieldType::UserPicker => match self.resolve_user_target(value, display)? {
                        LookupTarget::Id(id) => {
                            let mut obj = serde_json::Map::new();
                            obj.insert(cf_key, json!(id));
                            let p = self.bind(JqlParam::Json(serde_json::Value::Object(obj)));
                            if op == ComparisonOp::Eq {
                                Ok(format!("i.custom_fields @> {p}"))
                            } else {
                                Ok(format!("NOT (i.custom_fields @> {p})"))
                            }
                        }
                        LookupTarget::Ids(ids) => {
                            if ids.is_empty() {
                                return Ok(if op == ComparisonOp::Ne { "TRUE" } else { "FALSE" }.into());
                            }
                            let mut branches = Vec::with_capacity(ids.len());
                            for id in ids {
                                let mut obj = serde_json::Map::new();
                                obj.insert(cf_key.clone(), json!(id));
                                let p = self.bind(JqlParam::Json(serde_json::Value::Object(obj)));
                                branches.push(format!("i.custom_fields @> {p}"));
                            }
                            let joined = format!("({})", branches.join(" OR "));
                            Ok(if op == ComparisonOp::Ne {
                                format!("NOT {joined}")
                            } else {
                                joined
                            })
                        }
                        LookupTarget::Name(s) => {
                            let mut obj = serde_json::Map::new();
                            obj.insert(cf_key, json!(s));
                            let p = self.bind(JqlParam::Json(serde_json::Value::Object(obj)));
                            if op == ComparisonOp::Eq {
                                Ok(format!("i.custom_fields @> {p}"))
                            } else {
                                Ok(format!("NOT (i.custom_fields @> {p})"))
                            }
                        }
                        LookupTarget::Null => self.compile_is_empty(
                            &ResolvedField::Custom(cf_id, meta.cloned()),
                            op == ComparisonOp::Ne,
                            display,
                        ),
                    },
                    CustomFieldType::Formula | CustomFieldType::Rollup => match value {
                        Value::Literal(Literal::Int(_) | Literal::Float(_)) => {
                            let n = self.eval_f64_value(value, display)?;
                            let p_id = self.bind(JqlParam::U64(cf_id));
                            let p_val = self.bind(JqlParam::F64(n));
                            let sql_op = if op == ComparisonOp::Eq { "=" } else { "<>" };
                            Ok(format!(
                                "EXISTS (SELECT 1 FROM issue_custom_field_values cfv WHERE cfv.issue_id = i.id AND cfv.custom_field_id = {p_id} AND cfv.value_number {sql_op} {p_val})"
                            ))
                        }
                        _ => {
                            let s = self.eval_string_value(value, display)?;
                            let p_id = self.bind(JqlParam::U64(cf_id));
                            let p_val = self.bind(JqlParam::Str(s));
                            let exists = format!(
                                "EXISTS (SELECT 1 FROM issue_custom_field_values cfv WHERE cfv.issue_id = i.id AND cfv.custom_field_id = {p_id} AND LOWER(cfv.value_text) = LOWER({p_val}))"
                            );
                            if op == ComparisonOp::Eq {
                                Ok(exists)
                            } else {
                                Ok(format!("NOT {exists}"))
                            }
                        }
                    },
                    CustomFieldType::ShortText
                    | CustomFieldType::Paragraph
                    | CustomFieldType::SingleSelect
                    | CustomFieldType::Radio
                    | CustomFieldType::Url
                    | CustomFieldType::IssueRelation
                    | CustomFieldType::CascadingSelect
                    | CustomFieldType::KeyValueList => {
                        let s = self.eval_string_value(value, display)?;
                        let mut obj = serde_json::Map::new();
                        obj.insert(cf_key, json!(s));
                        let p = self.bind(JqlParam::Json(serde_json::Value::Object(obj)));
                        if op == ComparisonOp::Eq {
                            Ok(format!("i.custom_fields @> {p}"))
                        } else {
                            Ok(format!("NOT (i.custom_fields @> {p})"))
                        }
                    }
                }
            }
        }
    }

    fn compile_was(
        &mut self,
        field: &ResolvedField,
        negated: bool,
        target: &WasTarget,
        predicates: &[HistoryPredicate],
        display: &str,
    ) -> Result<String, JqlError> {
        let Some(field_name) = field.history_field_name() else {
            return Err(JqlError::UnsupportedOperator {
                field: display.into(),
                operator: "WAS".into(),
            });
        };

        let p_field = self.bind(JqlParam::Str(field_name.to_string()));
        let mut conds = vec![format!("a.issue_id = i.id AND a.field_name = {p_field}")];

        let target_cond = match target {
            WasTarget::Value(val) => self.compile_history_val_match(field, val, true, display)?,
            WasTarget::InList(vals) => {
                let mut parts = Vec::with_capacity(vals.len());
                for val in vals {
                    parts.push(self.compile_history_val_match(field, val, true, display)?);
                }
                format!("({})", parts.join(" OR "))
            }
        };
        conds.push(target_cond);

        self.append_history_predicates(field, predicates, &mut conds, display)?;

        let exists = format!(
            "EXISTS (SELECT 1 FROM issue_activities a WHERE {})",
            conds.join(" AND ")
        );
        if negated {
            Ok(format!("NOT {exists}"))
        } else {
            Ok(exists)
        }
    }

    fn compile_changed(
        &mut self,
        field: &ResolvedField,
        predicates: &[HistoryPredicate],
        display: &str,
    ) -> Result<String, JqlError> {
        let Some(field_name) = field.history_field_name() else {
            return Err(JqlError::UnsupportedOperator {
                field: display.into(),
                operator: "CHANGED".into(),
            });
        };

        let p_field = self.bind(JqlParam::Str(field_name.to_string()));
        let mut conds = vec![format!(
            "a.issue_id = i.id AND a.field_name = {p_field} AND a.action <> 'created'"
        )];

        self.append_history_predicates(field, predicates, &mut conds, display)?;

        Ok(format!(
            "EXISTS (SELECT 1 FROM issue_activities a WHERE {})",
            conds.join(" AND ")
        ))
    }

    fn append_history_predicates(
        &mut self,
        field: &ResolvedField,
        predicates: &[HistoryPredicate],
        conds: &mut Vec<String>,
        display: &str,
    ) -> Result<(), JqlError> {
        for pred in predicates {
            match pred {
                HistoryPredicate::From(val) => {
                    if matches!(val, Value::Literal(Literal::Empty)) {
                        conds.push(
                            "(a.action <> 'created' AND (a.old_value IS NULL OR a.old_value = 'null'::jsonb))"
                                .to_string(),
                        );
                    } else {
                        conds.push(self.compile_history_column_match(
                            field,
                            "a.old_value",
                            "a.old_display",
                            val,
                            display,
                        )?);
                    }
                }
                HistoryPredicate::To(val) => {
                    conds.push(self.compile_history_column_match(
                        field,
                        "a.new_value",
                        "a.new_display",
                        val,
                        display,
                    )?);
                }
                HistoryPredicate::By(val) => match self.resolve_user_target(val, display)? {
                    LookupTarget::Id(id) => {
                        let p = self.bind(JqlParam::U64(id));
                        conds.push(format!("a.actor_id = {p}"));
                    }
                    LookupTarget::Ids(ids) => {
                        let c = self.compile_id_list_predicate("a.actor_id", &ids, false)?;
                        conds.push(c);
                    }
                    LookupTarget::Name(name) => {
                        let p = self.bind(JqlParam::Str(name));
                        conds.push(format!(
                                "EXISTS (SELECT 1 FROM users u WHERE u.id = a.actor_id AND (LOWER(u.email) = LOWER({p}) OR LOWER(u.name) = LOWER({p})))"
                            ));
                    }
                    LookupTarget::Null => {
                        conds.push("a.actor_id IS NULL".into());
                    }
                },
                HistoryPredicate::On(val) => {
                    let (start, end) = match self.eval_date_or_timestamp(val, display)? {
                        DateOrTimestamp::Date(d) => date_day_bounds(d, display)?,
                        DateOrTimestamp::Timestamp(ts) => {
                            let d = ts.to_zoned_datetime(TimeZone::UTC).date();
                            date_day_bounds(d, display)?
                        }
                    };
                    let p1 = self.bind(JqlParam::Timestamp(start));
                    let p2 = self.bind(JqlParam::Timestamp(end));
                    conds.push(format!("(a.created_at >= {p1} AND a.created_at < {p2})"));
                }
                HistoryPredicate::Before(val) => {
                    let ts = self.eval_as_timestamp(val, false, display)?;
                    let p = self.bind(JqlParam::Timestamp(ts));
                    conds.push(format!("a.created_at < {p}"));
                }
                HistoryPredicate::After(val) => {
                    let ts = self.eval_as_timestamp(val, true, display)?;
                    let p = self.bind(JqlParam::Timestamp(ts));
                    conds.push(format!("a.created_at > {p}"));
                }
                HistoryPredicate::During(start_val, end_val) => {
                    let start_ts = self.eval_as_timestamp(start_val, false, display)?;
                    let end_ts = self.eval_as_timestamp(end_val, true, display)?;
                    let p1 = self.bind(JqlParam::Timestamp(start_ts));
                    let p2 = self.bind(JqlParam::Timestamp(end_ts));
                    conds.push(format!("(a.created_at >= {p1} AND a.created_at <= {p2})"));
                }
            }
        }
        Ok(())
    }

    fn compile_history_val_match(
        &mut self,
        field: &ResolvedField,
        value: &Value,
        match_either_side: bool,
        display: &str,
    ) -> Result<String, JqlError> {
        if !match_either_side {
            return self.compile_history_column_match(field, "a.new_value", "a.new_display", value, display);
        }
        if matches!(value, Value::Literal(Literal::Empty)) {
            return Ok(
                "((a.new_value IS NULL OR a.new_value = 'null'::jsonb) OR (a.action <> 'created' AND (a.old_value IS NULL OR a.old_value = 'null'::jsonb)))"
                    .to_string(),
            );
        }
        let new_cond = self.compile_history_column_match(field, "a.new_value", "a.new_display", value, display)?;
        let old_cond = self.compile_history_column_match(field, "a.old_value", "a.old_display", value, display)?;
        Ok(format!("({new_cond} OR {old_cond})"))
    }

    fn compile_cf_date_predicate(
        &mut self,
        col: &str,
        op: ComparisonOp,
        value: &Value,
        display: &str,
    ) -> Result<String, JqlError> {
        self.compile_timestamp_col(col, op, value, display)
    }

    fn compile_history_column_match(
        &mut self,
        field: &ResolvedField,
        json_col: &str,
        display_col: &str,
        value: &Value,
        display: &str,
    ) -> Result<String, JqlError> {
        if matches!(value, Value::Literal(Literal::Empty)) {
            return Ok(format!("({json_col} IS NULL OR {json_col} = 'null'::jsonb)"));
        }
        match field {
            ResolvedField::Status => {
                self.compile_history_lookup(json_col, display_col, &self.ctx.statuses, value, display)
            }
            ResolvedField::Priority => {
                self.compile_history_lookup(json_col, display_col, &self.ctx.priorities, value, display)
            }
            ResolvedField::Resolution => {
                self.compile_history_lookup(json_col, display_col, &self.ctx.resolutions, value, display)
            }
            ResolvedField::IssueType => {
                self.compile_history_lookup(json_col, display_col, &self.ctx.issue_types, value, display)
            }
            ResolvedField::Assignee => match self.resolve_user_target(value, display)? {
                LookupTarget::Null => Ok(format!("({json_col} IS NULL OR {json_col} = 'null'::jsonb)")),
                LookupTarget::Id(id) => {
                    let p = self.bind(JqlParam::Json(json!(id)));
                    Ok(format!("{json_col} = {p}"))
                }
                LookupTarget::Ids(ids) => {
                    if ids.is_empty() {
                        return Ok("FALSE".into());
                    }
                    let mut branches = Vec::with_capacity(ids.len());
                    for id in ids {
                        let p = self.bind(JqlParam::Json(json!(id)));
                        branches.push(format!("{json_col} = {p}"));
                    }
                    Ok(format!("({})", branches.join(" OR ")))
                }
                LookupTarget::Name(name) => {
                    let p = self.bind(JqlParam::Str(name));
                    Ok(format!("LOWER({display_col}) = LOWER({p})"))
                }
            },
            ResolvedField::StoryPoints => {
                let n = self.eval_f64_value(value, display)?;
                let p = self.bind(JqlParam::Json(json!(n)));
                Ok(format!("{json_col} = {p}"))
            }
            ResolvedField::Summary => {
                let s = self.eval_string_value(value, display)?;
                let p = self.bind(JqlParam::Json(json!(s)));
                Ok(format!("{json_col} = {p}"))
            }
            ResolvedField::Custom(_, meta) => {
                let cf_type = meta.as_ref().map(|m| m.field_type);
                match cf_type {
                    Some(CustomFieldType::Number) => {
                        let n = self.eval_f64_value(value, display)?;
                        let p = self.bind(JqlParam::Json(json!(n)));
                        Ok(format!("{json_col} = {p}"))
                    }
                    Some(CustomFieldType::Checkbox) => {
                        let json_val = match value {
                            Value::Literal(Literal::String(s)) if s.eq_ignore_ascii_case("true") => json!(true),
                            Value::Literal(Literal::String(s)) if s.eq_ignore_ascii_case("false") => json!(false),
                            _ => json!(self.eval_string_value(value, display)?),
                        };
                        let p = self.bind(JqlParam::Json(json_val));
                        Ok(format!("{json_col} = {p}"))
                    }
                    Some(CustomFieldType::UserPicker) => match self.resolve_user_target(value, display)? {
                        LookupTarget::Null => Ok(format!("({json_col} IS NULL OR {json_col} = 'null'::jsonb)")),
                        LookupTarget::Id(id) => {
                            let p = self.bind(JqlParam::Json(json!(id)));
                            Ok(format!("{json_col} = {p}"))
                        }
                        LookupTarget::Ids(ids) => {
                            if ids.is_empty() {
                                return Ok("FALSE".into());
                            }
                            let mut branches = Vec::with_capacity(ids.len());
                            for id in ids {
                                let p = self.bind(JqlParam::Json(json!(id)));
                                branches.push(format!("{json_col} = {p}"));
                            }
                            Ok(format!("({})", branches.join(" OR ")))
                        }
                        LookupTarget::Name(name) => {
                            let p = self.bind(JqlParam::Str(name));
                            Ok(format!("LOWER({display_col}) = LOWER({p})"))
                        }
                    },
                    _ => match value {
                        Value::Literal(Literal::Int(n)) => {
                            let p_json = self.bind(JqlParam::Json(json!(n)));
                            let p_str = self.bind(JqlParam::Str(n.to_string()));
                            Ok(format!(
                                "({json_col} = {p_json} OR LOWER({display_col}) = LOWER({p_str}))"
                            ))
                        }
                        Value::Literal(Literal::Float(f)) => {
                            let p_json = self.bind(JqlParam::Json(json!(f)));
                            let p_str = self.bind(JqlParam::Str(f.to_string()));
                            Ok(format!(
                                "({json_col} = {p_json} OR LOWER({display_col}) = LOWER({p_str}))"
                            ))
                        }
                        _ => {
                            let s = self.eval_string_value(value, display)?;
                            let p_json = self.bind(JqlParam::Json(json!(s)));
                            let p_str = self.bind(JqlParam::Str(s));
                            Ok(format!(
                                "({json_col} = {p_json} OR LOWER({display_col}) = LOWER({p_str}))"
                            ))
                        }
                    },
                }
            }
            ResolvedField::Sprint | ResolvedField::Epic => match value {
                Value::Literal(Literal::Int(n)) if *n >= 0 => {
                    let p = self.bind(JqlParam::Json(json!(*n as u64)));
                    Ok(format!("{json_col} = {p}"))
                }
                Value::Literal(Literal::String(s)) => {
                    if let Ok(id) = s.parse::<u64>() {
                        let p = self.bind(JqlParam::Json(json!(id)));
                        Ok(format!("{json_col} = {p}"))
                    } else {
                        let p = self.bind(JqlParam::Str(s.clone()));
                        Ok(format!("LOWER({display_col}) = LOWER({p})"))
                    }
                }
                Value::FunctionCall(name, args) if matches!(field, ResolvedField::Sprint) => {
                    let ids = self.eval_sprint_function(name, args)?;
                    if ids.is_empty() {
                        return Ok("FALSE".into());
                    }
                    let mut branches = Vec::with_capacity(ids.len());
                    for id in ids {
                        let p = self.bind(JqlParam::Json(json!(id)));
                        branches.push(format!("{json_col} = {p}"));
                    }
                    Ok(format!("({})", branches.join(" OR ")))
                }
                _ => Err(JqlError::InvalidValue {
                    field: display.into(),
                    message: "Invalid history comparison value".into(),
                }),
            },
            _ => Err(JqlError::UnsupportedOperator {
                field: display.into(),
                operator: "WAS/CHANGED".into(),
            }),
        }
    }

    fn compile_history_lookup(
        &mut self,
        json_col: &str,
        display_col: &str,
        map: &HashMap<String, u64>,
        value: &Value,
        display: &str,
    ) -> Result<String, JqlError> {
        match self.resolve_lookup_value(value, map, display)? {
            LookupTarget::Null => Ok(format!("({json_col} IS NULL OR {json_col} = 'null'::jsonb)")),
            LookupTarget::Id(id) => {
                let p = self.bind(JqlParam::Json(json!(id)));
                Ok(format!("{json_col} = {p}"))
            }
            LookupTarget::Name(name) => {
                let p = self.bind(JqlParam::Str(name));
                Ok(format!("LOWER({display_col}) = LOWER({p})"))
            }
            LookupTarget::Ids(_) => unreachable!(),
        }
    }

    fn compile_id_list_predicate(&mut self, col: &str, ids: &[u64], negated: bool) -> Result<String, JqlError> {
        if ids.is_empty() {
            return Ok(if negated { "TRUE" } else { "FALSE" }.into());
        }
        if ids.len() == 1 {
            let p = self.bind(JqlParam::U64(ids[0]));
            let sql_op = if negated { "<>" } else { "=" };
            return Ok(format!("{col} {sql_op} {p}"));
        }
        let mut placeholders = Vec::with_capacity(ids.len());
        for id in ids {
            placeholders.push(self.bind(JqlParam::U64(*id)));
        }
        let op = if negated { "NOT IN" } else { "IN" };
        Ok(format!("{col} {op} ({})", placeholders.join(", ")))
    }

    fn compile_order_by(&mut self, clauses: &[OrderClause]) -> Result<String, JqlError> {
        if clauses.is_empty() {
            return Ok(String::new());
        }
        let mut parts = Vec::with_capacity(clauses.len());
        for clause in clauses {
            let rf = self.resolve_field(&clause.field)?;
            let dir = match clause.direction {
                OrderDirection::Asc => "ASC",
                OrderDirection::Desc => "DESC",
            };
            let expr = match rf {
                ResolvedField::Key => "i.key".to_string(),
                ResolvedField::Id => "i.id".to_string(),
                ResolvedField::Created => "i.created_at".to_string(),
                ResolvedField::Updated => "i.updated_at".to_string(),
                ResolvedField::Resolved => "i.resolved_at".to_string(),
                ResolvedField::DueDate => "i.due_date".to_string(),
                ResolvedField::StartDate => "i.start_date".to_string(),
                ResolvedField::Priority => {
                    if self.ctx.priority_ranks.is_empty() {
                        "(SELECT p.rank FROM priorities p WHERE p.id = i.priority_id)".to_string()
                    } else {
                        let mut pairs: Vec<(u64, i32)> =
                            self.ctx.priority_ranks.iter().map(|(&id, &r)| (id, r)).collect();
                        pairs.sort_by_key(|(id, _)| *id);
                        let mut cases = String::from("CASE i.priority_id");
                        for (pid, rank) in pairs {
                            let p_id = self.bind(JqlParam::U64(pid));
                            let p_rank = self.bind(JqlParam::I64(i64::from(rank)));
                            cases.push_str(&format!(" WHEN {p_id} THEN {p_rank}"));
                        }
                        cases.push_str(" ELSE 0 END");
                        cases
                    }
                }
                ResolvedField::Status => "(SELECT s.name FROM statuses s WHERE s.id = i.status_id)".to_string(),
                ResolvedField::IssueType => {
                    "(SELECT it.name FROM issue_types it WHERE it.id = i.issue_type_id)".to_string()
                }
                ResolvedField::Assignee => "(SELECT u.name FROM users u WHERE u.id = i.assignee_id)".to_string(),
                ResolvedField::Reporter => "(SELECT u.name FROM users u WHERE u.id = i.reporter_id)".to_string(),
                ResolvedField::Project => "(SELECT pr.key FROM projects pr WHERE pr.id = i.project_id)".to_string(),
                ResolvedField::Resolution => {
                    "(SELECT r.name FROM resolutions r WHERE r.id = i.resolution_id)".to_string()
                }
                ResolvedField::Summary => "i.summary".to_string(),
                ResolvedField::StoryPoints => "i.story_points".to_string(),
                ResolvedField::Rank => "i.rank".to_string(),
                ResolvedField::Sprint => "i.sprint_id".to_string(),
                ResolvedField::Team => "i.team_id".to_string(),
                ResolvedField::Parent => "i.parent_id".to_string(),
                ResolvedField::Epic => "i.epic_id".to_string(),
                ResolvedField::TimeSpent => "i.time_spent_minutes".to_string(),
                ResolvedField::OriginalEstimate => "i.original_estimate_minutes".to_string(),
                ResolvedField::RemainingEstimate => "i.remaining_estimate_minutes".to_string(),
                ResolvedField::Custom(cf_id, meta) => {
                    let p = self.bind(JqlParam::U64(cf_id));
                    let col = match meta.as_ref().map(|m| m.field_type) {
                        Some(CustomFieldType::Number | CustomFieldType::Currency | CustomFieldType::ProgressBar) => {
                            "cfv.value_number"
                        }
                        Some(CustomFieldType::Date | CustomFieldType::Datetime) => "cfv.value_date",
                        Some(CustomFieldType::Formula | CustomFieldType::Rollup) => {
                            "COALESCE(cfv.value_number::text, cfv.value_text)"
                        }
                        _ => "cfv.value_text",
                    };
                    format!(
                        "(SELECT {col} FROM issue_custom_field_values cfv WHERE cfv.issue_id = i.id AND cfv.custom_field_id = {p} LIMIT 1)"
                    )
                }
                _ => {
                    return Err(JqlError::UnsupportedOperator {
                        field: clause.field.display_name(),
                        operator: "ORDER BY".into(),
                    });
                }
            };
            parts.push(format!("{expr} {dir} NULLS LAST"));
        }
        Ok(parts.join(", "))
    }

    fn resolve_lookup_value(
        &self,
        value: &Value,
        map: &HashMap<String, u64>,
        display: &str,
    ) -> Result<LookupTarget, JqlError> {
        match value {
            Value::Literal(Literal::Empty) => Ok(LookupTarget::Null),
            Value::Literal(Literal::Int(n)) if *n >= 0 => Ok(LookupTarget::Id(*n as u64)),
            Value::Literal(Literal::String(s)) => {
                if let Some(id) = lookup_ci(map, s) {
                    Ok(LookupTarget::Id(id))
                } else if let Ok(id) = s.parse::<u64>() {
                    Ok(LookupTarget::Id(id))
                } else {
                    Ok(LookupTarget::Name(s.clone()))
                }
            }
            _ => Err(JqlError::InvalidValue {
                field: display.into(),
                message: "Expected identifier or string value".into(),
            }),
        }
    }

    fn resolve_user_target(&self, value: &Value, display: &str) -> Result<LookupTarget, JqlError> {
        if self.ctx.restrict_user_operands {
            let id = match value {
                Value::Literal(Literal::Empty) => return Ok(LookupTarget::Null),
                Value::Literal(Literal::Int(n)) => Some(*n),
                Value::Literal(Literal::String(s)) if s.bytes().all(|b| b.is_ascii_digit()) => s.parse::<i64>().ok(),
                Value::FunctionCall(name, args) if name.eq_ignore_ascii_case("currentUser") && args.is_empty() => {
                    return Ok(LookupTarget::Id(self.ctx.current_user_id));
                }
                _ => None,
            };
            return id
                .filter(|n| *n > 0)
                .map(|n| LookupTarget::Id(n as u64))
                .ok_or_else(|| JqlError::InvalidValue {
                    field: display.into(),
                    message: "Use a positive user ID, currentUser(), or EMPTY".into(),
                });
        }
        match value {
            Value::Literal(Literal::Empty) => Ok(LookupTarget::Null),
            Value::Literal(Literal::Int(n)) if *n >= 0 => Ok(LookupTarget::Id(*n as u64)),
            Value::Literal(Literal::String(s)) => {
                if let Some(id) = lookup_ci(&self.ctx.users, s) {
                    Ok(LookupTarget::Id(id))
                } else if let Ok(id) = s.parse::<u64>() {
                    Ok(LookupTarget::Id(id))
                } else {
                    Ok(LookupTarget::Name(s.clone()))
                }
            }
            Value::FunctionCall(name, args) => {
                let lower = name.to_ascii_lowercase();
                match lower.as_str() {
                    "currentuser" => {
                        if !args.is_empty() {
                            return Err(JqlError::InvalidFunction {
                                name: name.clone(),
                                message: "currentUser() takes 0 arguments".into(),
                            });
                        }
                        Ok(LookupTarget::Id(self.ctx.current_user_id))
                    }
                    "membersof" => {
                        if args.len() != 1 {
                            return Err(JqlError::InvalidFunction {
                                name: name.clone(),
                                message: "membersOf(group) takes exactly 1 argument".into(),
                            });
                        }
                        let group_name = &args[0];
                        let ids = lookup_vec_ci(&self.ctx.groups, group_name).unwrap_or_default();
                        Ok(LookupTarget::Ids(ids))
                    }
                    _ => Err(JqlError::InvalidFunction {
                        name: name.clone(),
                        message: format!("Function '{name}' is not valid for field '{display}'"),
                    }),
                }
            }
            _ => Err(JqlError::InvalidValue {
                field: display.into(),
                message: "Expected user name, email, ID, currentUser(), or membersOf(...)".into(),
            }),
        }
    }

    fn eval_sprint_function(&self, name: &str, args: &[String]) -> Result<Vec<u64>, JqlError> {
        if !args.is_empty() {
            return Err(JqlError::InvalidFunction {
                name: name.to_string(),
                message: format!("{name}() takes 0 arguments"),
            });
        }
        match name.to_ascii_lowercase().as_str() {
            "opensprints" => Ok(self.ctx.open_sprint_ids.clone()),
            "futuresprints" => Ok(self.ctx.future_sprint_ids.clone()),
            "closedsprints" => Ok(self.ctx.closed_sprint_ids.clone()),
            _ => Err(JqlError::InvalidFunction {
                name: name.to_string(),
                message: "Expected openSprints(), futureSprints(), or closedSprints()".into(),
            }),
        }
    }

    fn eval_string_value(&self, value: &Value, display: &str) -> Result<String, JqlError> {
        match value {
            Value::Literal(Literal::String(s)) => Ok(s.clone()),
            Value::Literal(Literal::Int(n)) => Ok(n.to_string()),
            Value::Literal(Literal::Float(f)) => Ok(f.to_string()),
            Value::Literal(Literal::Duration(d)) => Ok(d.clone()),
            _ => Err(JqlError::InvalidValue {
                field: display.into(),
                message: "Expected text value".into(),
            }),
        }
    }

    fn eval_u64_value(&self, value: &Value, display: &str) -> Result<u64, JqlError> {
        match value {
            Value::Literal(Literal::Int(n)) if *n >= 0 => Ok(*n as u64),
            Value::Literal(Literal::String(s)) => s.parse::<u64>().map_err(|_| JqlError::InvalidValue {
                field: display.into(),
                message: format!("Expected non-negative integer, got '{s}'"),
            }),
            _ => Err(JqlError::InvalidValue {
                field: display.into(),
                message: "Expected non-negative integer".into(),
            }),
        }
    }

    fn eval_f64_value(&self, value: &Value, display: &str) -> Result<f64, JqlError> {
        match value {
            Value::Literal(Literal::Int(n)) => Ok(*n as f64),
            Value::Literal(Literal::Float(f)) => Ok(*f),
            Value::Literal(Literal::String(s)) => s.parse::<f64>().map_err(|_| JqlError::InvalidValue {
                field: display.into(),
                message: format!("Expected numeric value, got '{s}'"),
            }),
            _ => Err(JqlError::InvalidValue {
                field: display.into(),
                message: "Expected numeric value".into(),
            }),
        }
    }

    fn eval_date_or_timestamp(&self, value: &Value, display: &str) -> Result<DateOrTimestamp, JqlError> {
        match value {
            Value::Literal(Literal::Duration(d)) => {
                let ts = add_relative_duration(self.ctx.now, d, display)?;
                Ok(DateOrTimestamp::Timestamp(ts))
            }
            Value::Literal(Literal::String(s)) => parse_date_or_timestamp_str(s, self.ctx.now, display),
            Value::FunctionCall(name, args) => {
                let ts = self.eval_time_function(name, args, display)?;
                Ok(DateOrTimestamp::Timestamp(ts))
            }
            _ => Err(JqlError::InvalidValue {
                field: display.into(),
                message: "Expected date, timestamp, relative duration (-7d), or date function".into(),
            }),
        }
    }

    fn eval_as_timestamp(
        &self,
        value: &Value,
        end_of_day_for_plain_date: bool,
        display: &str,
    ) -> Result<Timestamp, JqlError> {
        match self.eval_date_or_timestamp(value, display)? {
            DateOrTimestamp::Timestamp(ts) => Ok(ts),
            DateOrTimestamp::Date(date) => {
                let (start, next_day) = date_day_bounds(date, display)?;
                if end_of_day_for_plain_date {
                    Ok(next_day)
                } else {
                    Ok(start)
                }
            }
        }
    }

    fn eval_time_function(&self, name: &str, args: &[String], display: &str) -> Result<Timestamp, JqlError> {
        if args.len() > 1 {
            return Err(JqlError::InvalidFunction {
                name: name.to_string(),
                message: format!("{name}() accepts at most 1 offset argument"),
            });
        }
        let lower = name.to_ascii_lowercase();
        let z = self.ctx.now.to_zoned_datetime(TimeZone::UTC);

        let base = match lower.as_str() {
            "now" => self.ctx.now,
            "startofday" => z
                .date()
                .at(0, 0, 0, 0)
                .to_zoned_datetime(TimeZone::UTC)
                .map_err(|e| JqlError::InvalidValue {
                    field: display.into(),
                    message: e.to_string(),
                })?
                .timestamp(),
            "endofday" => z
                .date()
                .at(23, 59, 59, 999_999_999)
                .to_zoned_datetime(TimeZone::UTC)
                .map_err(|e| JqlError::InvalidValue {
                    field: display.into(),
                    message: e.to_string(),
                })?
                .timestamp(),
            "startofweek" => {
                let days_from_monday = i64::from(z.weekday().to_monday_zero_offset());
                let start_date = z
                    .date()
                    .checked_sub(days_from_monday.days())
                    .map_err(|e| JqlError::InvalidValue {
                        field: display.into(),
                        message: e.to_string(),
                    })?;
                start_date
                    .at(0, 0, 0, 0)
                    .to_zoned_datetime(TimeZone::UTC)
                    .map_err(|e| JqlError::InvalidValue {
                        field: display.into(),
                        message: e.to_string(),
                    })?
                    .timestamp()
            }
            "endofweek" => {
                let days_from_monday = i64::from(z.weekday().to_monday_zero_offset());
                let start_date = z
                    .date()
                    .checked_sub(days_from_monday.days())
                    .map_err(|e| JqlError::InvalidValue {
                        field: display.into(),
                        message: e.to_string(),
                    })?;
                let end_date = start_date.checked_add(6.days()).map_err(|e| JqlError::InvalidValue {
                    field: display.into(),
                    message: e.to_string(),
                })?;
                end_date
                    .at(23, 59, 59, 999_999_999)
                    .to_zoned_datetime(TimeZone::UTC)
                    .map_err(|e| JqlError::InvalidValue {
                        field: display.into(),
                        message: e.to_string(),
                    })?
                    .timestamp()
            }
            "startofmonth" => {
                let start_date = Date::new(z.year(), z.month(), 1).map_err(|e| JqlError::InvalidValue {
                    field: display.into(),
                    message: e.to_string(),
                })?;
                start_date
                    .at(0, 0, 0, 0)
                    .to_zoned_datetime(TimeZone::UTC)
                    .map_err(|e| JqlError::InvalidValue {
                        field: display.into(),
                        message: e.to_string(),
                    })?
                    .timestamp()
            }
            "endofmonth" => {
                let last_day = z.date().last_of_month();
                last_day
                    .at(23, 59, 59, 999_999_999)
                    .to_zoned_datetime(TimeZone::UTC)
                    .map_err(|e| JqlError::InvalidValue {
                        field: display.into(),
                        message: e.to_string(),
                    })?
                    .timestamp()
            }
            _ => {
                return Err(JqlError::InvalidFunction {
                    name: name.to_string(),
                    message: "Unsupported JQL function".into(),
                });
            }
        };

        if let Some(offset) = args.first() {
            let trimmed = offset.trim();
            if let Ok(n) = trimmed.parse::<i64>() {
                let unit = match lower.as_str() {
                    "startofweek" | "endofweek" => 'w',
                    "startofmonth" | "endofmonth" => 'M',
                    _ => 'd',
                };
                let normalized = format!("{n}{unit}");
                add_relative_duration(base, &normalized, display)
            } else {
                add_relative_duration(base, trimmed, display)
            }
        } else {
            Ok(base)
        }
    }
}

fn is_date_function(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "now" | "startofday" | "endofday" | "startofweek" | "endofweek" | "startofmonth" | "endofmonth"
    )
}

fn numeric_sql_op(op: ComparisonOp, display: &str) -> Result<&'static str, JqlError> {
    match op {
        ComparisonOp::Eq => Ok("="),
        ComparisonOp::Ne => Ok("<>"),
        ComparisonOp::Gt => Ok(">"),
        ComparisonOp::Gte => Ok(">="),
        ComparisonOp::Lt => Ok("<"),
        ComparisonOp::Lte => Ok("<="),
        ComparisonOp::Contains | ComparisonOp::NotContains => Err(JqlError::UnsupportedOperator {
            field: display.into(),
            operator: op.as_str().into(),
        }),
    }
}

fn lookup_ci(map: &HashMap<String, u64>, key: &str) -> Option<u64> {
    if let Some(v) = map.get(key) {
        return Some(*v);
    }
    let trimmed = key.trim();
    map.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(trimmed))
        .map(|(_, v)| *v)
}

fn lookup_vec_ci(map: &HashMap<String, Vec<u64>>, key: &str) -> Option<Vec<u64>> {
    if let Some(v) = map.get(key) {
        return Some(v.clone());
    }
    let trimmed = key.trim();
    map.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(trimmed))
        .map(|(_, v)| v.clone())
}

fn wrap_ilike_pattern(raw: &str) -> String {
    let mut escaped = String::with_capacity(raw.len() + 2);
    escaped.push('%');
    for ch in raw.chars() {
        match ch {
            '\\' => escaped.push_str("\\\\"),
            '%' => escaped.push_str("\\%"),
            '_' => escaped.push_str("\\_"),
            other => escaped.push(other),
        }
    }
    escaped.push('%');
    escaped
}

fn date_day_bounds(date: Date, display: &str) -> Result<(Timestamp, Timestamp), JqlError> {
    let start = date
        .at(0, 0, 0, 0)
        .to_zoned_datetime(TimeZone::UTC)
        .map_err(|e| JqlError::InvalidValue {
            field: display.into(),
            message: e.to_string(),
        })?
        .timestamp();
    let next_day = date
        .checked_add(1.days())
        .map_err(|e| JqlError::InvalidValue {
            field: display.into(),
            message: e.to_string(),
        })?
        .at(0, 0, 0, 0)
        .to_zoned_datetime(TimeZone::UTC)
        .map_err(|e| JqlError::InvalidValue {
            field: display.into(),
            message: e.to_string(),
        })?
        .timestamp();
    Ok((start, next_day))
}

fn parse_date_or_timestamp_str(raw: &str, now: Timestamp, display: &str) -> Result<DateOrTimestamp, JqlError> {
    let s = raw.trim();
    if looks_like_duration_str(s) {
        let ts = add_relative_duration(now, s, display)?;
        return Ok(DateOrTimestamp::Timestamp(ts));
    }
    if let Ok(date) = s.parse::<Date>() {
        return Ok(DateOrTimestamp::Date(date));
    }
    if let Ok(ts) = s.parse::<Timestamp>() {
        return Ok(DateOrTimestamp::Timestamp(ts));
    }
    if let Ok(dt) = s.parse::<jiff::civil::DateTime>() {
        let ts = dt
            .to_zoned_datetime(TimeZone::UTC)
            .map_err(|e| JqlError::InvalidValue {
                field: display.into(),
                message: e.to_string(),
            })?
            .timestamp();
        return Ok(DateOrTimestamp::Timestamp(ts));
    }
    Err(JqlError::InvalidValue {
        field: display.into(),
        message: format!("Invalid date or timestamp '{s}'"),
    })
}

fn looks_like_duration_str(s: &str) -> bool {
    let b = s.as_bytes();
    if b.is_empty() {
        return false;
    }
    let rest = if b[0] == b'+' || b[0] == b'-' { &b[1..] } else { b };
    !rest.is_empty() && rest[0].is_ascii_digit() && matches!(rest.last(), Some(b'm' | b'h' | b'd' | b'w' | b'M' | b'y'))
}

fn add_relative_duration(base: Timestamp, raw: &str, display: &str) -> Result<Timestamp, JqlError> {
    let span = parse_relative_span(raw, display)?;
    let zoned = base.to_zoned_datetime(TimeZone::UTC);
    let updated = zoned.checked_add(span).map_err(|e| JqlError::InvalidValue {
        field: display.into(),
        message: e.to_string(),
    })?;
    Ok(updated.timestamp())
}

fn parse_relative_span(raw: &str, display: &str) -> Result<Span, JqlError> {
    let s = raw.trim();
    if s.is_empty() {
        return Err(JqlError::InvalidValue {
            field: display.into(),
            message: "Empty relative duration".into(),
        });
    }
    let (sign, mut rest) = if let Some(r) = s.strip_prefix('-') {
        (-1_i64, r)
    } else if let Some(r) = s.strip_prefix('+') {
        (1_i64, r)
    } else {
        (1_i64, s)
    };

    if rest.is_empty() {
        return Err(JqlError::InvalidValue {
            field: display.into(),
            message: format!("Invalid relative duration '{raw}'"),
        });
    }

    let mut span = Span::new();
    while !rest.is_empty() {
        let digits_len = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits_len == 0 || digits_len == rest.len() {
            return Err(JqlError::InvalidValue {
                field: display.into(),
                message: format!("Invalid relative duration '{raw}'"),
            });
        }
        let qty: i64 = rest[..digits_len].parse::<i64>().map_err(|_| JqlError::InvalidValue {
            field: display.into(),
            message: format!("Duration quantity overflow in '{raw}'"),
        })? * sign;
        let unit = rest[digits_len..].chars().next().unwrap();
        rest = &rest[digits_len + unit.len_utf8()..];

        span = match unit {
            'm' => span.try_minutes(qty),
            'h' => span.try_hours(qty),
            'd' => span.try_days(qty),
            'w' => span.try_weeks(qty),
            'M' => span.try_months(qty),
            'y' => span.try_years(qty),
            _ => {
                return Err(JqlError::InvalidValue {
                    field: display.into(),
                    message: format!("Unsupported duration unit '{unit}' in '{raw}'"),
                });
            }
        }
        .map_err(|e| JqlError::InvalidValue {
            field: display.into(),
            message: e.to_string(),
        })?;
    }

    Ok(span)
}

fn parse_duration_minutes(raw: &str, display: &str) -> Result<i64, JqlError> {
    let s = raw.trim();
    let (sign, mut rest) = if let Some(r) = s.strip_prefix('-') {
        (-1_i64, r)
    } else if let Some(r) = s.strip_prefix('+') {
        (1_i64, r)
    } else {
        (1_i64, s)
    };
    let mut total: i64 = 0;
    while !rest.is_empty() {
        let digits_len = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits_len == 0 || digits_len == rest.len() {
            return Err(JqlError::InvalidValue {
                field: display.into(),
                message: format!("Invalid duration '{raw}'"),
            });
        }
        let qty: i64 = rest[..digits_len].parse().map_err(|_| JqlError::InvalidValue {
            field: display.into(),
            message: format!("Invalid duration '{raw}'"),
        })?;
        let unit = rest[digits_len..].chars().next().unwrap();
        rest = &rest[digits_len + unit.len_utf8()..];
        let mult = match unit {
            'm' => 1,
            'h' => 60,
            'd' => 8 * 60,
            'w' => 5 * 8 * 60,
            _ => {
                return Err(JqlError::InvalidValue {
                    field: display.into(),
                    message: format!("Unsupported duration unit '{unit}' for minutes field"),
                });
            }
        };
        total = total.saturating_add(qty.saturating_mul(mult));
    }
    Ok(total.saturating_mul(sign))
}

#[cfg(test)]
mod jql_v2_tests {
    use super::*;
    use crate::parse_jql;

    fn sample_ctx() -> JqlContext {
        let mut ctx = JqlContext {
            organization_id: 7,
            current_user_id: 42,
            now: Timestamp::from_second(1_760_000_000).unwrap(),
            open_sprint_ids: vec![11],
            future_sprint_ids: vec![12, 13],
            closed_sprint_ids: vec![10, 9],
            current_sprint_ids: vec![11],
            next_sprint_ids: vec![12],
            previous_sprint_ids: vec![10],
            ..JqlContext::default()
        };
        ctx.custom_fields.insert(
            "cf[10]".into(),
            CustomFieldMeta {
                id: 10,
                name: "Risk".into(),
                field_key: "risk".into(),
                field_type: CustomFieldType::SingleSelect,
            },
        );
        ctx.custom_fields.insert(
            "cf[20]".into(),
            CustomFieldMeta {
                id: 20,
                name: "Score".into(),
                field_key: "score".into(),
                field_type: CustomFieldType::Formula,
            },
        );
        ctx
    }

    #[test]
    fn custom_field_history_was_and_changed_compile() {
        let ctx = sample_ctx();
        let q1 = parse_jql(r#"cf[10] WAS "High" BEFORE -7d"#).unwrap();
        let c1 = compile_jql(&q1, &ctx).unwrap();
        assert!(c1.where_sql.contains("issue_activities a"));
        assert!(c1.params.iter().any(|p| matches!(p, JqlParam::Str(s) if s == "cf_10")));

        let q2 = parse_jql(r#"cf[10] CHANGED FROM "Low" TO "High" BY currentUser()"#).unwrap();
        let c2 = compile_jql(&q2, &ctx).unwrap();
        assert!(c2.where_sql.contains("a.action <> 'created'"));
        assert!(c2.where_sql.contains("a.actor_id ="));
    }

    #[test]
    fn dynamic_sprint_tokens_compile() {
        let ctx = sample_ctx();
        let q1 = parse_jql("sprint = @current").unwrap();
        let c1 = compile_jql(&q1, &ctx).unwrap();
        assert!(c1.params.contains(&JqlParam::U64(11)));

        let q2 = parse_jql("sprint IN (@next, @previous)").unwrap();
        let c2 = compile_jql(&q2, &ctx).unwrap();
        assert!(c2.params.contains(&JqlParam::U64(12)));
        assert!(c2.params.contains(&JqlParam::U64(10)));
    }

    #[test]
    fn graph_functions_linked_issues_and_child_issues_compile() {
        let ctx = sample_ctx();
        let q1 = parse_jql(r#"issue IN linkedIssues("ORION-1", "blocks")"#).unwrap();
        let c1 = compile_jql(&q1, &ctx).unwrap();
        assert!(c1.where_sql.contains("issue_links il"));
        assert!(c1.where_sql.contains("LOWER(il.link_type) ="));

        let q2 = parse_jql(r#"issue IN childIssuesOf("ORION-1")"#).unwrap();
        let c2 = compile_jql(&q2, &ctx).unwrap();
        assert!(c2.where_sql.contains("WITH RECURSIVE tree AS"));
    }

    #[test]
    fn formula_field_comparison_and_order_compile() {
        let ctx = sample_ctx();
        let q = parse_jql("cf[20] > 100 ORDER BY cf[20] DESC").unwrap();
        let c = compile_jql(&q, &ctx).unwrap();
        assert!(c.where_sql.contains("cfv.value_number >"));
        assert!(
            c.order_by_sql
                .contains("COALESCE(cfv.value_number::text, cfv.value_text)")
        );
    }
}
