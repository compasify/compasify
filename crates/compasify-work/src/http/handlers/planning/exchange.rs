use std::{collections::BTreeMap, fs::File, io::Read, path::PathBuf, sync::OnceLock};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use compasify_format::{self as format, ImportOptions, Moment, NumericOrder, Project as Schedule};
use laravel::http::Response;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::{Value, json};

use crate::models::{Project, ProjectPolicy, User};

static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
const LIMITS: format::XerLimits = format::XerLimits {
    max_tasks: 2_000,
    max_calendars: 64,
    max_work: 8_000,
};
static SCHEMA: OnceLock<Result<format::MspdiSchema, &'static str>> = OnceLock::new();

// Called only on a blocking worker. Cache failures too: changing the operator configuration requires a restart.
fn trusted_schema() -> Result<&'static format::MspdiSchema, &'static str> {
    SCHEMA.get_or_init(load_schema).as_ref().map_err(|e| *e)
}

fn load_schema() -> Result<format::MspdiSchema, &'static str> {
    const UNAVAILABLE: &str = "Strict MSPDI validation unavailable. Ask the operator to configure PLANNING_MSPDI_XSD and restart the service.";
    const INVALID: &str = "Strict MSPDI validation unavailable. The operator must supply a standalone UTF-8 Project SDK schema (up to 4 MB).";
    let path = PathBuf::from(std::env::var_os("PLANNING_MSPDI_XSD").ok_or(UNAVAILABLE)?);
    #[cfg(windows)]
    if !matches!(path.components().next(), Some(std::path::Component::Prefix(p)) if matches!(p.kind(), std::path::Prefix::Disk(_)))
    {
        return Err(UNAVAILABLE);
    }
    if !path.is_absolute() || !path.is_file() {
        return Err(UNAVAILABLE);
    }
    let mut xsd = String::new();
    File::open(path)
        .map_err(|_| UNAVAILABLE)?
        .take(4_000_001)
        .read_to_string(&mut xsd)
        .map_err(|_| INVALID)?;
    // Compile from memory, without a base URL or a resolver for external schema documents.
    if xsd.len() > 4_000_000
        || xsd.contains("<!DOCTYPE")
        || xsd.contains("schemaLocation")
        || !xsd.contains("http://schemas.microsoft.com/project")
    {
        return Err(INVALID);
    }
    format::MspdiSchema::new(&xsd).map_err(|_| INVALID)
}

fn mspdi_extras(project: &Schedule) -> BTreeMap<(&str, &str), usize> {
    let mut entries = BTreeMap::new();
    for extra in std::iter::once(&project.extras)
        .chain(project.tasks.iter().map(|t| &t.extras))
        .chain(project.resources.iter().map(|r| &r.extras))
        .chain(project.assignments.iter().map(|a| &a.extras))
        .chain(project.calendars.iter().map(|c| &c.extras))
        .flat_map(|extras| &extras.0)
        .filter(|e| e.origin == "mspdi")
    {
        *entries.entry((extra.key.as_str(), extra.payload.as_str())).or_default() += 1;
    }
    entries
}

fn export_xml(project: &Schedule, strict: bool) -> Result<Vec<u8>, &'static str> {
    let written = if strict {
        trusted_schema()?
            .write(project)
            .map_err(|_| "Export does not satisfy the configured MSPDI XSD.")?
    } else {
        format::write_mspdi(project)
    };
    if let Some(diagnostic) = written.diagnostics.first() {
        return Err(match diagnostic.code.code() {
            "mspdi.write.extra_invalid" => "MSPDI cannot write an extension. Check its XML payload and placement.",
            "mspdi.write.truncated" => "MSPDI export would truncate text. Shorten the affected fields.",
            "mspdi.write.invalid_char" => "MSPDI export would replace invalid XML characters.",
            "mspdi.write.rounded" => "MSPDI export would round values. Check fractional percentages and link lags.",
            "mspdi.write.timephased_dropped" => "MSPDI export would discard timephased assignment data.",
            _ => "MSPDI writer reported a conversion problem. Export cancelled to avoid data loss.",
        });
    }
    if written.xml.len() > 32_000_000 {
        return Err("Export exceeds 32 MB.");
    }
    // Strict ordering can silently omit out-of-schema elements. Verify the actual output before releasing it.
    let original = mspdi_extras(project);
    if !original.is_empty() {
        let copy = format::read_mspdi(&written.xml, project.current_date)
            .map_err(|_| "Cannot verify exported MSPDI extensions.")?;
        let retained = mspdi_extras(&copy.project);
        if original
            .iter()
            .any(|(key, count)| retained.get(key).copied().unwrap_or_default() < *count)
        {
            return Err(
                "MSPDI export would change or omit extensions. Keep the original file or download PlannerCraft JSON.",
            );
        }
    }
    Ok(written.xml)
}

#[laravel::input]
#[validate(authenticated)]
pub struct Exchange {
    #[validate(max_length(16))]
    pub operation: String,
    #[validate(max_length(8))]
    pub format: Option<String>,
    #[validate(max_length(4000000))]
    pub document: Option<String>,
    pub day_first: Option<bool>,
    pub strict: Option<bool>,
    #[validate(max_length(10))]
    pub status: Option<String>,
    #[validate(max_length(100000))]
    pub postings: Option<String>,
    #[validate(max_length(20000))]
    pub estimates: Option<String>,
    pub trials: Option<u32>,
    #[validate(min_value(0), max_value(10))]
    pub baseline_slot: Option<i32>,
}

fn response_with_security_headers(response: Response) -> Response {
    response
        .with_header("cache-control", "private, no-store")
        .with_header("x-content-type-options", "nosniff")
        .with_header(
            "content-security-policy",
            "sandbox; default-src 'none'; style-src 'unsafe-inline'",
        )
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<Exchange>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let (form, request) = input.into_parts();
    if request.content().is_some_and(|raw| raw.len() > 5_000_000)
        || form.document.as_deref().is_some_and(|doc| doc.len() > 4_000_000)
    {
        return Err(laravel::abort(413));
    }
    if form.operation == "project_evm" {
        user.authorize(ProjectPolicy::administer, &project).await?;
        let slot = form.baseline_slot.unwrap_or(0);
        let status_date = match super::evm::parse_status_date(form.status.as_deref()) {
            Ok(date) => date,
            Err(message) => invalid!(status => message),
        };
        return match super::evm::compute_project_evm(&user, &project, slot, status_date).await? {
            Ok(report) => Ok(response_with_security_headers(Json(report).into_response())),
            Err(message) => invalid!(document => message),
        };
    }
    if form.operation == "import" {
        user.authorize(ProjectPolicy::administer, &project).await?;
        if project.is_archived() {
            return Err(laravel::abort(403));
        }
    }
    let now = format!("{}T08:00", laravel::now().date())
        .parse()
        .map_err(|_| laravel::abort(500))?;
    let permit = SLOTS.try_acquire().map_err(|_| laravel::abort(429))?;
    let result = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        exchange(form, now)
    })
    .await
    .map_err(|_| laravel::abort(500))?;
    match result {
        Ok(response) => Ok(response_with_security_headers(response)),
        Err(message) => invalid!(document => message),
    }
}

#[derive(Default)]
pub(super) struct ImportWarnings {
    pub(super) count: usize,
    pub(super) items: Vec<Value>,
}

impl ImportWarnings {
    fn extend(&mut self, items: impl ExactSizeIterator<Item = Value>) {
        self.count += items.len();
        self.items.extend(items.take(50 - self.items.len()));
    }
}

pub(super) fn reconstruct_for_import(
    format_kind: &str,
    document_b64: &str,
    day_first: Option<bool>,
    strict: bool,
    now: Moment,
) -> Result<(Schedule, ImportWarnings), &'static str> {
    if strict && format_kind != "xml" {
        return Err("Strict validation requires MSPDI XML import.");
    }
    let input = Exchange {
        operation: "import".to_owned(),
        format: Some(format_kind.to_owned()),
        document: Some(document_b64.to_owned()),
        day_first,
        strict: Some(strict),
        status: None,
        postings: None,
        estimates: None,
        trials: None,
        baseline_slot: None,
    };
    let mut warnings = ImportWarnings::default();
    let project = reconstruct(&input, now, &mut warnings)?;
    let edges = project.tasks.iter().map(|t| t.predecessors.len()).sum::<usize>();
    let work =
        edges + project.tasks.len() + project.resources.len() + project.assignments.len() + project.calendars.len();
    if project.tasks.len() > LIMITS.max_tasks
        || project.calendars.len() > LIMITS.max_calendars
        || work > LIMITS.max_work
    {
        return Err("Schedule exceeds the exchange limits.");
    }
    Ok((project, warnings))
}

fn reconstruct(input: &Exchange, now: Moment, warnings: &mut ImportWarnings) -> Result<Schedule, &'static str> {
    let raw = input.document.as_deref().ok_or("Invalid upload encoding.")?;
    let bytes = STANDARD.decode(raw).map_err(|_| "Invalid upload encoding.")?;
    let name = "Imported schedule";
    match input.format.as_deref() {
        Some("mpp" | "mpt") => format::read_mpp(&bytes, name, now).map(|d| {
            warnings.extend(d.diagnostics.iter().map(|item| json!({"code": item.core.unwrap_or(item.code.code()), "id": item.uid})));
            d.project
        }),
        Some("xml") => {
            let doc = if input.strict == Some(true) {
                if bytes.windows(9).any(|w| w == b"<!DOCTYPE") {
                    return Err("Strict MSPDI import does not allow DTDs.");
                }
                trusted_schema()?.read(&bytes, now)
                    .map_err(|_| "Expected UTF-8 MSPDI XML conforming to the configured XSD. Check extension elements and field order.")?
            } else {
                format::read_mspdi(&bytes, now).map_err(|_| "Cannot read MSPDI XML.")?
            };
            warnings.extend(doc.diagnostics.iter().map(|item| json!({
                "code": item.code.code(), "field": item.element.chars().take(100).collect::<String>()
            })));
            Ok(doc.project)
        }
        Some("xer") => {
            let d = format::read_xer_with_limits(&bytes, now, LIMITS)
                .map_err(|_| "Cannot read XER. Check the project and limits (2,000 activities, 64 calendars, 8,000 work units).")?;
            warnings.extend(d.warnings.iter().map(|item| {
                let mut value = json!(item);
                if let Some(kind) = value["kind"].as_str() {
                    value["kind"] = json!(kind.chars().take(80).collect::<String>());
                }
                value
            }));
            Ok(d.project)
        }
        Some("pdf") => {
            let options = ImportOptions {
                date_order: input.day_first.map(|day_first| {
                    if day_first {
                        NumericOrder::DayMonth
                    } else {
                        NumericOrder::MonthDay
                    }
                }),
                allow_flat_hierarchy: true,
                ..Default::default()
            };
            format::read_pdf(&bytes, name, now, &options).map(|d| {
                warnings.extend(d.warnings.iter().map(|item| json!({"code":item.code.code(), "id":item.id, "page":item.page})));
                if let Some(drawn) = d.drawn {
                    for (code, count) in [("pdf.doubtful_links", drawn.doubtful), ("pdf.refused_links", drawn.refused_total())] {
                        if count > 0 {
                            warnings.extend(std::iter::once(json!({"code":code, "count":count})));
                        }
                    }
                }
                warnings.extend(d.gaps.iter().map(|gap| json!({"code":"pdf.date_mismatch", "id":gap.id,
                    "field":gap.field, "read":gap.read, "computed":gap.computed})));
                d.session.project().clone()
            })
        }
        _ => return Err("Expected MPP, MPT, MSPDI XML, XER or PDF."),
    }
    .map_err(|_| "Cannot read this schedule. Check the file type and PDF date order.")
}

// A document is a self-contained scenario. Its UIDs are never used in database queries.
fn exchange(input: Exchange, now: Moment) -> Result<Response, &'static str> {
    let strict = input.strict.unwrap_or(false);
    if strict && (input.format.as_deref() != Some("xml") || !matches!(input.operation.as_str(), "import" | "export")) {
        return Err("Strict validation requires MSPDI XML import or export.");
    }
    let mut warnings = ImportWarnings::default();
    let project: Schedule = match input.operation.as_str() {
        "import" => reconstruct(&input, now, &mut warnings)?,
        "export" | "analyze" => {
            let raw = input.document.as_deref().ok_or("Invalid schedule document.")?;
            serde_json::from_str(raw).map_err(|_| "Invalid schedule document.")?
        }
        _ => return Err("Unknown schedule operation."),
    };
    let edges = project.tasks.iter().map(|t| t.predecessors.len()).sum::<usize>();
    let work =
        edges + project.tasks.len() + project.resources.len() + project.assignments.len() + project.calendars.len();
    if project.tasks.len() > LIMITS.max_tasks
        || project.calendars.len() > LIMITS.max_calendars
        || work > LIMITS.max_work
    {
        return Err("Schedule exceeds the exchange limits.");
    }
    if input.operation == "import" {
        let document = serde_json::to_string(&project).map_err(|_| "Cannot serialize schedule.")?;
        if document.len() > 4_000_000 {
            return Err("Reconstructed document exceeds 4 MB.");
        }
        let plan = format::core::schedule(&project);
        let rows = project.tasks.iter().map(|t| {
            let row = plan.scheduled(t.uid());
            json!({"uid": t.uid().get(), "name": t.name, "links": t.predecessors.len(),
                "start": row.map(|s| s.start), "finish": row.map(|s| s.finish), "critical": row.is_some_and(|s| s.critical)})
        }).collect::<Vec<_>>();
        return Ok(Json(
            json!({"document": document, "rows": rows, "diagnostics": plan.diagnostics.len(),
            "format": input.format, "xsd_validated": strict, "warnings": warnings.items, "warning_count": warnings.count}),
        )
        .into_response());
    }

    let extension = input.format.as_deref().unwrap_or_default();
    let analyze = input.operation == "analyze" || extension == "html";
    let value = if let Some(raw) = input.postings.filter(|_| analyze) {
        let postings: Vec<format::Posting> = serde_json::from_str(&raw).map_err(|_| "Invalid EVM postings.")?;
        if !(1..=1000).contains(&postings.len()) {
            return Err("Supply 1–1000 EVM postings.");
        }
        let status = input
            .status
            .as_deref()
            .unwrap_or_default()
            .parse()
            .map_err(|_| "Invalid status date.")?;
        Some(
            format::earned_value(&postings, status)
                .map_err(|_| "Check cumulative costs and postings after the status date.")?,
        )
    } else {
        None
    };
    let risk =
        if let Some(raw) = input.estimates.filter(|_| analyze) {
            let estimates: Vec<format::Estimate> = serde_json::from_str(&raw).map_err(|_| "Invalid PERT estimates.")?;
            let trials = input.trials.unwrap_or(100);
            let doc_len = input.document.as_deref().map_or(0, str::len);
            if !(10..=1000).contains(&trials)
                || estimates.len() > 100
                || work * trials as usize > 250_000
                || doc_len * trials as usize > 250_000_000
            {
                return Err("Reduce the schedule size or trial count (10–1000 trials, up to 100 estimates).");
            }
            Some(format::monte_carlo(&project, &estimates, trials, 42).map_err(
                |_| "Use ordered estimates for distinct unstarted automatic leaf tasks in a valid schedule.",
            )?)
        } else {
            None
        };
    if input.operation == "analyze" {
        if value.is_none() && risk.is_none() {
            return Err("Supply postings or estimates.");
        }
        return Ok(Json(json!({"evm": value, "risk": risk})).into_response());
    }
    let (mime, bytes) = match extension {
        "pdf" => (
            "application/pdf",
            format::write_pdf(&project).map_err(|_| "Cannot render PDF.")?.0,
        ),
        "svg" => {
            let (svg, report) = format::write_svg(&project);
            if report.hidden > 0 || report.truncated_days || report.truncated_bytes {
                return Err("Schedule exceeds SVG rendering limits.");
            }
            ("image/svg+xml", svg.into_bytes())
        }
        "html" => (
            "text/html; charset=utf-8",
            format::write_html(&project, value.as_ref(), risk.as_ref()).into_bytes(),
        ),
        "xml" => ("application/xml", export_xml(&project, strict)?),
        "xer" => (
            "text/plain; charset=utf-8",
            format::write_xer(&project)
                .map_err(|_| "Cannot represent schedule as XER.")?
                .into_bytes(),
        ),
        _ => return Err("Unsupported export format."),
    };
    if bytes.len() > 32_000_000 {
        return Err("Export exceeds 32 MB.");
    }
    Ok(Response::new(bytes).with_header("content-type", mime).with_header(
        "content-disposition",
        format!("attachment; filename=\"schedule.{extension}\""),
    ))
}
