use std::collections::HashMap;

use laravel::http::{Response, StatusCode};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::json;

use crate::actions::organizations::bootstrap::{ensure_organization_metadata_defaults, ensure_user_has_organization};
use crate::models::{
    CustomField, FilterFavorite, IssueSecurityLevel, IssueType, Label, OrganizationMember, Priority, Resolution,
    SavedFilter, SavedFilterPolicy, Sprint, Status, Team, User, UserSummary,
};
use crate::services::jql_executor::{JqlExecError, JqlExecutor, NavigatorIssueDto};
use crate::services::permissions::PermissionService;

#[laravel::query]
pub struct NavigatorQuery {
    pub jql: Option<String>,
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
    pub jql: Option<String>,
    pub filter: Option<u64>,
    #[default = "csv".to_owned()]
    pub format: String,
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

    let effective_jql = query
        .jql
        .clone()
        .or_else(|| active_filter.as_ref().map(|f| f.jql.clone()))
        .unwrap_or_else(|| "ORDER BY updated DESC".to_owned());

    let wants_json = request.wants_json() && request.header("x-inertia").is_none();

    let (issues_page, jql_error) =
        match JqlExecutor::search_paginated(&user, org.id, &effective_jql, query.page, query.per_page).await {
            Ok(p) => (Some(p), None),
            Err(JqlExecError::Jql(err)) => {
                if wants_json {
                    return Ok((
                        StatusCode::UNPROCESSABLE_ENTITY,
                        Json(json!({ "error": err.to_string(), "jql": effective_jql })),
                    )
                        .into_response());
                }
                (None, Some(err.to_string()))
            }
            Err(JqlExecError::Framework(err)) => return Err(err),
        };

    if wants_json {
        return Ok(Json(json!({
            "jql": effective_jql,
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
    let schema = JqlExecutor::build_autocomplete_schema(&user, org.id).await?;

    let empty_paginator = laravel::pagination::Paginator::<NavigatorIssueDto>::new(Vec::new(), 0, query.per_page, 1);

    let page: Page = inertia::render(
        "Issues/Navigator",
        props! {
            "organization" => org,
            "jql" => effective_jql,
            "jqlError" => jql_error,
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

    let effective_jql = if let Some(fid) = query.filter {
        let Some(f) =
            SavedFilter::first_where(SavedFilter::id.eq(fid) & SavedFilter::organization_id.eq(org.id)).await?
        else {
            return Err(laravel::abort(404));
        };
        user.authorize(SavedFilterPolicy::view, &f).await?;
        query.jql.unwrap_or(f.jql)
    } else {
        query.jql.unwrap_or_else(|| "ORDER BY updated DESC".to_owned())
    };

    let items = match JqlExecutor::export_issues(&user, org.id, &effective_jql, 10_000).await {
        Ok(rows) => rows,
        Err(JqlExecError::Jql(err)) => {
            return Ok((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "error": err.to_string() })),
            )
                .into_response());
        }
        Err(JqlExecError::Framework(err)) => return Err(err),
    };

    let format = query.format.trim().to_ascii_lowercase();
    if format == "json" {
        let body = serde_json::to_string_pretty(&items).map_err(|e| laravel::Error::msg(e.to_string()))?;
        return Ok(Response::new(body)
            .with_header("content-type", "application/json; charset=utf-8")
            .with_header("content-disposition", "attachment; filename=\"issues-export.json\""));
    }

    let custom_fields = CustomField::query()
        .filter(CustomField::organization_id.eq(org.id))
        .order_by(CustomField::id)
        .get()
        .await?;

    let user_map: HashMap<u64, String> = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id))
        .with(OrganizationMember::user)
        .get()
        .await?
        .into_iter()
        .map(|m| (m.user_id, m.user.name.clone()))
        .collect();

    let mut wtr = csv::Writer::from_writer(Vec::new());
    let mut headers = vec![
        "Key".to_owned(),
        "Project".to_owned(),
        "Issue Type".to_owned(),
        "Summary".to_owned(),
        "Status".to_owned(),
        "Priority".to_owned(),
        "Resolution".to_owned(),
        "Assignee".to_owned(),
        "Reporter".to_owned(),
        "Team".to_owned(),
        "Sprint".to_owned(),
        "Labels".to_owned(),
        "Story Points".to_owned(),
        "Due Date".to_owned(),
        "Created".to_owned(),
        "Updated".to_owned(),
        "Resolved".to_owned(),
    ];
    for cf in &custom_fields {
        headers.push(cf.name.clone());
    }
    wtr.write_record(&headers)
        .map_err(|e| laravel::Error::msg(e.to_string()))?;

    let mut all_rows: Vec<Vec<String>> = Vec::with_capacity(items.len() + 1);
    all_rows.push(headers.clone());

    for item in &items {
        let labels_str = item
            .labels
            .iter()
            .map(|l| l.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let mut row = vec![
            item.key.clone(),
            item.project_key.clone(),
            item.issue_type.name.clone(),
            item.summary.clone(),
            item.status.name.clone(),
            item.priority.name.clone(),
            item.resolution.as_ref().map(|r| r.name.clone()).unwrap_or_default(),
            item.assignee.as_ref().map(|a| a.name.clone()).unwrap_or_default(),
            item.reporter.name.clone(),
            item.team.as_ref().map(|t| t.name.clone()).unwrap_or_default(),
            item.sprint.as_ref().map(|s| s.name.clone()).unwrap_or_default(),
            labels_str,
            item.story_points.map(|p| p.to_string()).unwrap_or_default(),
            item.due_date.map(|d| d.to_string()).unwrap_or_default(),
            item.created_at.to_string(),
            item.updated_at.to_string(),
            item.resolved_at.map(|t| t.to_string()).unwrap_or_default(),
        ];

        for cf in &custom_fields {
            let cf_key = format!("cf_{}", cf.id);
            let cell = format_custom_field_csv(item.custom_fields.get(&cf_key), &user_map);
            row.push(cell);
        }

        if format != "xlsx" {
            wtr.write_record(&row).map_err(|e| laravel::Error::msg(e.to_string()))?;
        }
        all_rows.push(row);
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
