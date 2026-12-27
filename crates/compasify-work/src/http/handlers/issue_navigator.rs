use std::collections::{HashMap, HashSet};

use laravel::http::{Response, StatusCode};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::json;

use crate::actions::organizations::bootstrap::{ensure_organization_metadata_defaults, ensure_user_has_organization};
use crate::models::{
    CustomField, FilterFavorite, IssueSecurityLevel, IssueType, Label, OrganizationMember, Priority, Resolution,
    SavedFilter, SavedFilterPolicy, Sprint, Status, Team, User, UserSummary,
};
use crate::services::cql_executor::{CqlExecError, CqlExecutor, NavigatorIssueDto};
use crate::services::permissions::PermissionService;

#[laravel::query]
pub struct NavigatorQuery {
    pub cql: Option<String>,
    pub filter: Option<u64>,
    #[default = 1]
    pub page: u64,
    #[default = 25]
    pub per_page: u64,
    #[default = "list".to_owned()]
    pub view: String,
    pub selected: Option<String>,
}

#[laravel::query]
pub struct ExportQuery {
    pub cql: Option<String>,
    pub filter: Option<u64>,
    #[default = "csv".to_owned()]
    pub format: String,
    pub columns: Option<String>,
}

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<NavigatorQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    ensure_organization_metadata_defaults(org.id).await?;

    let active_filter = if let Some(fid) = query.filter {
        let Some(f) =
            SavedFilter::first_where(SavedFilter::id.eq(fid) & SavedFilter::organization_id.eq(org.id)).await?
        else {
            return Err(laravel::abort(404));
        };
        user.authorize(SavedFilterPolicy::view, &f).await?;
        Some(f)
    } else {
        None
    };

    let effective_cql = query
        .cql
        .clone()
        .or_else(|| active_filter.as_ref().map(|f| f.cql.clone()))
        .unwrap_or_else(|| "ORDER BY updated DESC".to_owned());

    let wants_json = request.wants_json() && request.header("x-inertia").is_none();

    let (issues_page, cql_error) =
        match CqlExecutor::search_paginated(&user, org.id, &effective_cql, query.page, query.per_page).await {
            Ok(p) => (Some(p), None),
            Err(CqlExecError::Cql(err)) => {
                if wants_json {
                    return Ok((
                        StatusCode::UNPROCESSABLE_ENTITY,
                        Json(json!({ "error": err.to_string(), "cql": effective_cql })),
                    )
                        .into_response());
                }
                (None, Some(err.to_string()))
            }
            Err(CqlExecError::Framework(err)) => return Err(err),
        };

    if wants_json {
        return Ok(Json(json!({
            "cql": effective_cql,
            "activeFilter": active_filter,
            "results": issues_page,
        }))
        .into_response());
    }

    let all_filters = SavedFilter::query()
        .filter(SavedFilter::organization_id.eq(org.id))
        .order_by(SavedFilter::name)
        .get()
        .await?;
    let mut visible_filters = Vec::new();
    for f in all_filters {
        if user.can(SavedFilterPolicy::view, &f).await? {
            visible_filters.push(f);
        }
    }
    let favorite_ids = FilterFavorite::user_favorite_ids(user.id).await?;

    let projects = PermissionService::browsable_projects(&user, org.id).await?;
    let project_ids: Vec<u64> = projects.iter().map(|p| p.id).collect();
    let issue_types = IssueType::query()
        .filter(IssueType::organization_id.eq(org.id))
        .order_by(IssueType::hierarchy_level.desc())
        .order_by(IssueType::id)
        .get()
        .await?;
    let statuses = Status::query()
        .filter(Status::organization_id.eq(org.id))
        .order_by(Status::id)
        .get()
        .await?;
    let priorities = Priority::query()
        .filter(Priority::organization_id.eq(org.id))
        .order_by(Priority::rank)
        .get()
        .await?;
    let resolutions = Resolution::query()
        .filter(Resolution::organization_id.eq(org.id))
        .order_by(Resolution::id)
        .get()
        .await?;
    let labels = Label::query()
        .filter(Label::organization_id.eq(org.id))
        .order_by(Label::name)
        .get()
        .await?;
    let org_members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let users: Vec<UserSummary> = org_members.into_iter().map(|m| m.user.to_summary()).collect();
    let teams = Team::query()
        .filter(Team::organization_id.eq(org.id))
        .order_by(Team::name)
        .get()
        .await?;
    let sprints = if project_ids.is_empty() {
        Vec::new()
    } else {
        Sprint::query()
            .filter(Sprint::project_id.is_in(&project_ids))
            .order_by(Sprint::id.desc())
            .get()
            .await?
    };
    let custom_fields = CustomField::query()
        .filter(CustomField::organization_id.eq(org.id))
        .order_by(CustomField::id)
        .get()
        .await?;
    let security_levels = {
        let sids: Vec<u64> = projects.iter().filter_map(|p| p.issue_security_scheme_id).collect();
        if sids.is_empty() {
            Vec::new()
        } else {
            IssueSecurityLevel::query()
                .filter(IssueSecurityLevel::issue_security_scheme_id.is_in(sids))
                .order_by(IssueSecurityLevel::id)
                .get()
                .await?
        }
    };
    let schema = CqlExecutor::build_autocomplete_schema(&user, org.id).await?;

    let empty_paginator = laravel::pagination::Paginator::<NavigatorIssueDto>::new(Vec::new(), 0, query.per_page, 1);

    let page: Page = inertia::render(
        "Issues/Navigator",
        props! {
            "organization" => org,
            "cql" => effective_cql,
            "cqlError" => cql_error,
            "viewMode" => query.view,
            "selectedKey" => query.selected,
            "activeFilter" => active_filter,
            "savedFilters" => visible_filters,
            "favoriteFilterIds" => favorite_ids,
            "results" => issues_page.unwrap_or(empty_paginator),
            "autocompleteSchema" => schema,
            "metadata" => json!({
                "projects": projects,
                "issueTypes": issue_types,
                "statuses": statuses,
                "priorities": priorities,
                "resolutions": resolutions,
                "labels": labels,
                "users": users,
                "teams": teams,
                "sprints": sprints,
                "customFields": custom_fields,
                "securityLevels": security_levels,
            }),
        },
    );

    Ok(page.into_response())
}

pub async fn export(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<ExportQuery>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;

    let effective_cql = if let Some(fid) = query.filter {
        let Some(f) =
            SavedFilter::first_where(SavedFilter::id.eq(fid) & SavedFilter::organization_id.eq(org.id)).await?
        else {
            return Err(laravel::abort(404));
        };
        user.authorize(SavedFilterPolicy::view, &f).await?;
        query.cql.unwrap_or(f.cql)
    } else {
        query.cql.unwrap_or_else(|| "ORDER BY updated DESC".to_owned())
    };

    let items = match CqlExecutor::export_issues(&user, org.id, &effective_cql, 10_000).await {
        Ok(rows) => rows,
        Err(CqlExecError::Cql(err)) => {
            return Ok((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "error": err.to_string() })),
            )
                .into_response());
        }
        Err(CqlExecError::Framework(err)) => return Err(err),
    };

    let format = query.format.trim().to_ascii_lowercase();
    if format == "json" {
        let body = serde_json::to_string_pretty(&items).map_err(|e| laravel::Error::msg(e.to_string()))?;
        return Ok(Response::new(body)
            .with_header("content-type", "application/json; charset=utf-8")
            .with_header("content-disposition", "attachment; filename=\"issues-export.json\""));
    }

    let is_excel_csv = format == "excel_csv";
    let custom_fields = CustomField::query()
        .filter(CustomField::organization_id.eq(org.id))
        .order_by(CustomField::id)
        .get()
        .await?;

    let selected_columns = resolve_export_columns(query.columns.as_deref(), &custom_fields);
    let needs_custom_fields = selected_columns
        .iter()
        .any(|col| matches!(col, ExportColumn::Custom(_)));

    let user_map: HashMap<u64, String> = if needs_custom_fields {
        OrganizationMember::query()
            .filter(OrganizationMember::organization_id.eq(org.id))
            .with(OrganizationMember::user)
            .get()
            .await?
            .into_iter()
            .map(|m| (m.user_id, m.user.name.clone()))
            .collect()
    } else {
        HashMap::new()
    };

    let mut buffer = Vec::new();
    if is_excel_csv {
        buffer.extend_from_slice(b"\xEF\xBB\xBF");
    }
    let mut wtr = csv::Writer::from_writer(buffer);
    let headers: Vec<&str> = selected_columns.iter().map(ExportColumn::header).collect();
    wtr.write_record(&headers)
        .map_err(|e| laravel::Error::msg(e.to_string()))?;

    let mut all_rows: Vec<Vec<String>> = if format == "xlsx" {
        let mut rows = Vec::with_capacity(items.len() + 1);
        rows.push(headers.iter().map(|h| (*h).to_owned()).collect());
        rows
    } else {
        Vec::new()
    };
    let mut row = Vec::with_capacity(selected_columns.len());
    for item in &items {
        row.clear();
        for col in &selected_columns {
            row.push(col.value(item, &user_map));
        }
        if format == "xlsx" {
            all_rows.push(row.clone());
        } else {
            wtr.write_record(&row).map_err(|e| laravel::Error::msg(e.to_string()))?;
        }
    }

    if format == "xlsx" {
        let xlsx_bytes = build_xlsx_workbook(&all_rows).map_err(laravel::Error::msg)?;
        return Ok(Response::new(xlsx_bytes)
            .with_header(
                "content-type",
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            )
            .with_header("content-disposition", "attachment; filename=\"issues-export.xlsx\""));
    }

    let bytes = wtr.into_inner().map_err(|e| laravel::Error::msg(e.to_string()))?;
    Ok(Response::new(bytes)
        .with_header("content-type", "text/csv; charset=utf-8")
        .with_header("content-disposition", "attachment; filename=\"issues-export.csv\""))
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

fn xlsx_col_ref(col_idx: usize) -> String {
    let mut n = col_idx + 1;
    let mut s = String::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        s.insert(0, (b'A' + rem as u8) as char);
        n = (n - 1) / 26;
    }
    s
}

fn build_xlsx_workbook(rows: &[Vec<String>]) -> Result<Vec<u8>, String> {
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

        let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
  <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
</Types>"#;

        let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#;

        let workbook = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets>
    <sheet name="Issues" sheetId="1" r:id="rId1"/>
  </sheets>
</workbook>"#;

        let wb_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
</Relationships>"#;

        let mut sheet = String::from(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        );
        for (r_idx, row) in rows.iter().enumerate() {
            let row_num = r_idx + 1;
            sheet.push_str(&format!("<row r=\"{row_num}\">"));
            for (c_idx, val) in row.iter().enumerate() {
                let cell_ref = format!("{}{}", xlsx_col_ref(c_idx), row_num);
                sheet.push_str(&format!(
                    "<c r=\"{cell_ref}\" t=\"inlineStr\"><is><t>{}</t></is></c>",
                    xml_escape(val)
                ));
            }
            sheet.push_str("</row>");
        }
        sheet.push_str("</sheetData></worksheet>");

        for (name, content) in [
            ("[Content_Types].xml", content_types),
            ("_rels/.rels", root_rels),
            ("xl/workbook.xml", workbook),
            ("xl/_rels/workbook.xml.rels", wb_rels),
            ("xl/worksheets/sheet1.xml", sheet.as_str()),
        ] {
            zip.start_file(name, opts).map_err(|e| e.to_string())?;
            zip.write_all(content.as_bytes()).map_err(|e| e.to_string())?;
        }
        zip.finish().map_err(|e| e.to_string())?;
    }
    Ok(cursor.into_inner())
}

#[derive(Copy, Clone, Eq, PartialEq, Hash)]
enum StandardExportColumn {
    Key,
    Project,
    IssueType,
    Summary,
    Status,
    Priority,
    Resolution,
    Assignee,
    Reporter,
    Team,
    Sprint,
    Labels,
    StoryPoints,
    OriginalEstimate,
    RemainingEstimate,
    TimeSpent,
    StartDate,
    DueDate,
    Created,
    Updated,
    Resolved,
}

impl StandardExportColumn {
    const DEFAULT_ORDER: &[Self] = &[
        Self::Key,
        Self::Project,
        Self::IssueType,
        Self::Summary,
        Self::Status,
        Self::Priority,
        Self::Resolution,
        Self::Assignee,
        Self::Reporter,
        Self::Team,
        Self::Sprint,
        Self::Labels,
        Self::StoryPoints,
        Self::DueDate,
        Self::Created,
        Self::Updated,
        Self::Resolved,
    ];

    fn parse(token: &str) -> Option<Self> {
        match token {
            "key" => Some(Self::Key),
            "project" | "project_key" => Some(Self::Project),
            "issue_type" | "issuetype" | "type" => Some(Self::IssueType),
            "summary" => Some(Self::Summary),
            "status_id" | "status" => Some(Self::Status),
            "priority_id" | "priority" => Some(Self::Priority),
            "resolution_id" | "resolution" => Some(Self::Resolution),
            "assignee_id" | "assignee" => Some(Self::Assignee),
            "reporter" | "reporter_id" => Some(Self::Reporter),
            "team_id" | "team" => Some(Self::Team),
            "sprint_id" | "sprint" => Some(Self::Sprint),
            "labels" | "label" => Some(Self::Labels),
            "story_points" => Some(Self::StoryPoints),
            "original_estimate_minutes" | "original_estimate" => Some(Self::OriginalEstimate),
            "remaining_estimate_minutes" | "remaining_estimate" => Some(Self::RemainingEstimate),
            "time_spent_minutes" | "time_spent" => Some(Self::TimeSpent),
            "start_date" => Some(Self::StartDate),
            "due_date" => Some(Self::DueDate),
            "created_at" | "created" => Some(Self::Created),
            "updated_at" | "updated" => Some(Self::Updated),
            "resolved_at" | "resolved" => Some(Self::Resolved),
            _ => None,
        }
    }

    fn header(self) -> &'static str {
        match self {
            Self::Key => "Key",
            Self::Project => "Project",
            Self::IssueType => "Issue Type",
            Self::Summary => "Summary",
            Self::Status => "Status",
            Self::Priority => "Priority",
            Self::Resolution => "Resolution",
            Self::Assignee => "Assignee",
            Self::Reporter => "Reporter",
            Self::Team => "Team",
            Self::Sprint => "Sprint",
            Self::Labels => "Labels",
            Self::StoryPoints => "Story Points",
            Self::OriginalEstimate => "Original Estimate (min)",
            Self::RemainingEstimate => "Remaining Estimate (min)",
            Self::TimeSpent => "Time Spent (min)",
            Self::StartDate => "Start Date",
            Self::DueDate => "Due Date",
            Self::Created => "Created",
            Self::Updated => "Updated",
            Self::Resolved => "Resolved",
        }
    }

    fn value(self, item: &NavigatorIssueDto) -> String {
        match self {
            Self::Key => item.key.clone(),
            Self::Project => item.project_key.clone(),
            Self::IssueType => item.issue_type.name.clone(),
            Self::Summary => item.summary.clone(),
            Self::Status => item.status.name.clone(),
            Self::Priority => item.priority.name.clone(),
            Self::Resolution => item.resolution.as_ref().map(|r| r.name.clone()).unwrap_or_default(),
            Self::Assignee => item.assignee.as_ref().map(|a| a.name.clone()).unwrap_or_default(),
            Self::Reporter => item.reporter.name.clone(),
            Self::Team => item.team.as_ref().map(|t| t.name.clone()).unwrap_or_default(),
            Self::Sprint => item.sprint.as_ref().map(|s| s.name.clone()).unwrap_or_default(),
            Self::Labels => item
                .labels
                .iter()
                .map(|l| l.name.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            Self::StoryPoints => item.story_points.map(|p| p.to_string()).unwrap_or_default(),
            Self::OriginalEstimate => item
                .original_estimate_minutes
                .map(|m| m.to_string())
                .unwrap_or_default(),
            Self::RemainingEstimate => item
                .remaining_estimate_minutes
                .map(|m| m.to_string())
                .unwrap_or_default(),
            Self::TimeSpent => {
                if item.time_spent_minutes > 0 {
                    item.time_spent_minutes.to_string()
                } else {
                    String::new()
                }
            }
            Self::StartDate => item.start_date.map(|d| d.to_string()).unwrap_or_default(),
            Self::DueDate => item.due_date.map(|d| d.to_string()).unwrap_or_default(),
            Self::Created => item.created_at.to_string(),
            Self::Updated => item.updated_at.to_string(),
            Self::Resolved => item.resolved_at.map(|t| t.to_string()).unwrap_or_default(),
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Hash)]
enum ExportColumnKey {
    Standard(StandardExportColumn),
    Custom(u64),
}

enum ExportColumn<'a> {
    Standard(StandardExportColumn),
    Custom(&'a CustomField),
}

impl<'a> ExportColumn<'a> {
    fn header(&self) -> &str {
        match self {
            Self::Standard(col) => col.header(),
            Self::Custom(cf) => cf.name.as_str(),
        }
    }

    fn value(&self, item: &NavigatorIssueDto, users: &HashMap<u64, String>) -> String {
        match self {
            Self::Standard(col) => col.value(item),
            Self::Custom(cf) => {
                let cf_key = format!("cf_{}", cf.id);
                format_custom_field_csv(item.custom_fields.get(&cf_key), users)
            }
        }
    }
}

fn resolve_export_columns<'a>(requested: Option<&str>, custom_fields: &'a [CustomField]) -> Vec<ExportColumn<'a>> {
    if let Some(raw) = requested {
        let cf_by_id: HashMap<u64, &CustomField> = custom_fields.iter().map(|cf| (cf.id, cf)).collect();
        let mut seen = HashSet::new();
        let mut cols = Vec::new();
        for part in raw.split(',') {
            let token = part.trim().to_ascii_lowercase();
            if token.is_empty() {
                continue;
            }
            if let Some(std_col) = StandardExportColumn::parse(&token) {
                if seen.insert(ExportColumnKey::Standard(std_col)) {
                    cols.push(ExportColumn::Standard(std_col));
                }
            } else if let Some(id_str) = token.strip_prefix("cf_")
                && let Ok(id) = id_str.parse::<u64>()
                && let Some(cf) = cf_by_id.get(&id)
                && seen.insert(ExportColumnKey::Custom(cf.id))
            {
                cols.push(ExportColumn::Custom(cf));
            }
        }
        if !cols.is_empty() {
            return cols;
        }
    }

    let mut defaults: Vec<ExportColumn<'a>> = StandardExportColumn::DEFAULT_ORDER
        .iter()
        .copied()
        .map(ExportColumn::Standard)
        .collect();
    defaults.extend(custom_fields.iter().map(ExportColumn::Custom));
    defaults
}

fn format_custom_field_csv(val: Option<&serde_json::Value>, users: &HashMap<u64, String>) -> String {
    let Some(v) = val else {
        return String::new();
    };
    match v {
        serde_json::Value::Null => String::new(),
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Bool(b) => b.to_string(),
        serde_json::Value::Number(n) => {
            if let Some(uid) = n.as_u64()
                && let Some(name) = users.get(&uid)
            {
                return name.clone();
            }
            n.to_string()
        }
        serde_json::Value::Array(arr) => arr
            .iter()
            .filter_map(|item| match item {
                serde_json::Value::String(s) => Some(s.clone()),
                serde_json::Value::Number(n) => n
                    .as_u64()
                    .and_then(|uid| users.get(&uid).cloned())
                    .or_else(|| Some(n.to_string())),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(", "),
        other => other.to_string(),
    }
}
