use crate::{
    Converted, Error, ImportOptions, Moment, Project, Result,
    core::{Schedule, TaskRole, schedule},
    evm::EarnedValue,
    risk::RiskReport,
};
use plannercraft_automation::{DocOrigin, Session, render_text::SessionTexts, text::Language};
use plannercraft_pdf::{FontSet, PdfMeta, PdfReport};
use plannercraft_pdfimport::{self as importer, ConvertOptions};
use plannercraft_render::{
    self as render, GanttRequest, Lang, RenderReport,
    geometry::Viewport,
    paginate::{fit_zoom, layout_pages},
    style::{TableColumn, TemplateId, Variant, template},
};
use std::fmt::Write;

/// The printed predecessor column takes precedence over inferred drawing geometry.
/// `session.project()` and `session.schedule()` expose the reconstructed live plan.
pub fn read_pdf(bytes: &[u8], name: &str, now: Moment, options: &ImportOptions) -> Result<Converted> {
    let plan = importer::import(bytes, options)?;
    Ok(importer::convert(
        &plan,
        &ConvertOptions {
            name: name.to_owned(),
            now,
            lang: Language::En,
            pin_read_starts: false,
            non_working: Vec::new(),
            drawn_links: true,
        },
    )?)
}

pub fn write_pdf(project: &Project) -> Result<(Vec<u8>, PdfReport)> {
    let origin = DocOrigin {
        name: project.info.name.clone(),
        path: None,
    };
    let session = Session::from_project(project.clone(), origin, project.current_date, Language::En);
    let texts = SessionTexts {
        session: &session,
        lang: Language::En,
    };
    let mut style = template(TemplateId::Classique);
    style.page.columns = Some(TableColumn::PRINT_DEFAULT.to_vec());
    let mut view = Viewport::new(Variant::Print, Lang::En);
    view.zoom = fit_zoom(&style.page).unwrap_or_default();
    view.limits.max_rows = 20_000;
    let (pages, report) = layout_pages(project, session.schedule(), &style, &texts, &view, Default::default());
    if report.hidden != 0 || report.truncated_days || report.truncated_bytes {
        return Err(Error::Render("schedule exceeds PDF limits".into()));
    }
    let pages = pages.map_err(|e| Error::Render(e.to_string()))?;
    let meta = PdfMeta {
        title: project.info.name.clone(),
        created: project.current_date,
        lang: Lang::En,
    };
    plannercraft_pdf::pdf(&pages, &FontSet::inter(), &meta).map_err(|e| Error::Render(e.to_string()))
}

fn gantt(project: &Project, plan: &Schedule) -> (String, RenderReport) {
    render::svg(
        project,
        plan,
        &GanttRequest {
            range: Default::default(),
            zoom: Default::default(),
            filter: Default::default(),
            language: Lang::En,
            theme: Default::default(),
            limits: render::RenderLimits {
                max_rows: 2_000,
                ..Default::default()
            },
        },
    )
}

pub fn write_svg(project: &Project) -> (String, RenderReport) {
    gantt(project, &schedule(project))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn s_curve(html: &mut String, value: &EarnedValue) {
    let show = |v: Option<f64>| v.map_or_else(|| "—".to_owned(), |n| format!("{n:.2}"));
    let _ = write!(
        html,
        "<h2>Earned value · {}</h2><p>Minor units · BAC {} · PV {} · EV {} · AC {} · SPI {} · CPI {}</p>",
        value.status,
        value.bac,
        value.pv,
        value.ev,
        value.ac,
        show(value.spi),
        show(value.cpi)
    );
    let (Some(first), Some(last)) = (value.curve.first(), value.curve.last()) else {
        return;
    };
    let days = (last.date - first.date).num_days().max(1) as f64;
    let peak = value
        .curve
        .iter()
        .flat_map(|p| [p.pv, p.ev.unwrap_or(0), p.ac.unwrap_or(0)])
        .max()
        .unwrap_or(1)
        .max(1) as f64;
    html.push_str("<svg viewBox='0 0 800 240' role='img' aria-label='Cumulative planned, earned and actual cost'>");
    for (i, (label, color)) in [("PV", "#1654ae"), ("EV", "#08754f"), ("AC", "#b33222")]
        .iter()
        .enumerate()
    {
        let _ = write!(
            html,
            "<text x='{}' y='18' fill='{color}'>{label}</text><polyline fill='none' stroke='{color}' stroke-width='2' points='",
            i * 60
        );
        for p in &value.curve {
            let Some(v) = [Some(p.pv), p.ev, p.ac][i] else { break };
            let x = 798.0 * (p.date - first.date).num_days() as f64 / days;
            let y = 215.0 - 185.0 * v as f64 / peak;
            let _ = write!(html, "{x:.2},{y:.2} ");
        }
        html.push_str("'/>");
    }
    let _ = write!(
        html,
        "<text y='238'>{}</text><text x='798' text-anchor='end' y='238'>{}</text></svg>",
        first.date, last.date
    );
}

pub fn write_html(project: &Project, value: Option<&EarnedValue>, risk: Option<&RiskReport>) -> String {
    let plan = schedule(project);
    let (svg, report) = gantt(project, &plan);
    let title = escape(&project.info.name);
    let mut html = format!(
        "<!doctype html><html lang='en'><meta charset='utf-8'><title>{title}</title><style>body{{font:16px system-ui;margin:3%;color:#14253d}}svg{{max-width:100%;height:auto}}li{{margin:.4em}}</style><h1>{title}</h1><p>{} – {} · {} activities · {} scheduling diagnostics</p>",
        plan.project_start.to_naive(),
        plan.project_finish.to_naive(),
        project.tasks.len(),
        plan.diagnostics.len()
    );
    if let Some(value) = value {
        s_curve(&mut html, value);
    }
    if let Some(r) = risk {
        let _ = write!(
            html,
            "<h2>Schedule risk · {} trials</h2><p>Elapsed hours · P10 {:.2} · P50 {:.2} · P80 {:.2} · P90 {:.2}</p>",
            r.trials,
            r.p10 as f64 / 600.,
            r.p50 as f64 / 600.,
            r.p80 as f64 / 600.,
            r.p90 as f64 / 600.
        );
        html.push_str("<h3>Duration histogram (hours)</h3>");
        let peak = r.histogram.iter().map(|b| b.count).max().unwrap_or(1).max(1);
        for b in &r.histogram {
            let _ = write!(
                html,
                "<div><meter max='{peak}' value='{}'></meter> {:.2}–{:.2}: {}</div>",
                b.count,
                b.from as f64 / 600.,
                b.through as f64 / 600.,
                b.count
            );
        }
        html.push_str("<h3>Duration sensitivity</h3>");
        for t in r.tornado.iter().take(10) {
            if let Some(task) = project.tasks.get(crate::core::TaskUid::new(t.uid)) {
                let _ = write!(
                    html,
                    "<div><meter value='{}'></meter> {} · r={:.3} · critical {:.1}%</div>",
                    t.correlation.abs(),
                    escape(&task.name),
                    t.correlation,
                    t.criticality * 100.
                );
            }
        }
    }
    html.push_str("<h2>Critical activities</h2><ul>");
    for task in project.tasks.iter() {
        if let Some(row) = plan
            .scheduled(task.uid())
            .filter(|s| s.critical && s.role == TaskRole::Leaf)
        {
            let _ = write!(html, "<li>{} · {}</li>", escape(&task.name), row.finish.to_naive());
        }
    }
    html.push_str("</ul><h2>Gantt</h2>");
    if report.hidden > 0 || report.truncated_days || report.truncated_bytes {
        html.push_str("<p>Partial chart: render limit reached.</p>");
    }
    html.push_str(&svg);
    html.push_str("</html>");
    html
}
