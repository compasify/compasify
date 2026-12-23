//! What reviewers are asked to read on a page. Pages written in the editor show their text; a
//! whiteboard, a database and a Smart Link keep their content elsewhere, so it is laid out here as
//! a document that can be kept as the sent version, read, compared and fingerprinted.

use std::collections::{HashMap, HashSet};

use laravel::auth::Access;
use serde_json::{Value, json};

use crate::models::{
    Page, PageContentType, PageDatabase, PageDatabaseEntry, PageDatabasePolicy, PageVersion, PageVersionReason, User,
};

pub fn keeps_content_elsewhere(content_type: PageContentType) -> bool {
    matches!(
        content_type,
        PageContentType::Whiteboard | PageContentType::Database | PageContentType::SmartLink
    )
}

pub async fn reviewed_document(page: &Page) -> laravel::Result<Value> {
    Ok(match page.content_type {
        PageContentType::Whiteboard => whiteboard(page),
        PageContentType::SmartLink => smart_link(page),
        PageContentType::Database => database(page).await?,
        PageContentType::Page | PageContentType::BlogPost | PageContentType::Folder => page.content_json.clone(),
    })
}

/// The database a database page shows.
pub fn database_id_of(page: &Page) -> Option<u64> {
    page.properties.get("database_id").and_then(Value::as_u64)
}

/// Reading the rows of a database takes the database's own permission, also when they are read from
/// a page's history: a copied or moved page can show a database that its readers cannot open.
pub async fn ensure_database_readable(user: &User, database_id: Option<u64>) -> laravel::Result<()> {
    let database = match database_id {
        Some(id) => PageDatabase::find(id).await?,
        None => None,
    };
    match database {
        Some(database) => {
            laravel::abort_unless(PageDatabasePolicy::view(user, &database).await? == Access::allow(), 404)
        }
        // A deleted database leaves the sent version as the only record of what was approved.
        None => Ok(()),
    }
}

/// Refuses a sent version of a database page to someone who cannot open its database.
pub async fn ensure_version_readable(user: &User, page: &Page, version: &PageVersion) -> laravel::Result<()> {
    if version.snapshot_reason != PageVersionReason::Approval || page.content_type != PageContentType::Database {
        return Ok(());
    }
    ensure_database_readable(user, version.content_json["attrs"]["database_id"].as_u64()).await
}

fn document(content: Vec<Value>) -> Value {
    json!({ "type": "doc", "content": content })
}

fn text(value: &str) -> Value {
    json!({ "type": "text", "text": value })
}

/// A paragraph holding the text, with its line breaks; empty when there is none.
fn paragraph(value: &str) -> Value {
    let mut content = Vec::new();
    for (index, line) in value.lines().enumerate() {
        if index > 0 {
            content.push(json!({ "type": "hardBreak" }));
        }
        if !line.is_empty() {
            content.push(text(line));
        }
    }
    json!({ "type": "paragraph", "content": content })
}

/// One paragraph per note, read top to bottom. Where a note sits and its colour are part of what
/// the board says.
fn whiteboard(page: &Page) -> Value {
    let mut notes: Vec<&Value> = page
        .properties
        .get("whiteboard")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .collect();
    notes.sort_by_key(|note| (note["y"].as_i64(), note["x"].as_i64(), note["id"].as_str()));

    let content = notes
        .into_iter()
        .map(|note| {
            let mut body = note["text"].as_str().unwrap_or_default().to_owned();
            if let Some(key) = note["issue_key"].as_str() {
                body = format!("{body}\n{key}");
            }
            let mut block = paragraph(&body);
            block["attrs"] = json!({ "color": note["color"], "x": note["x"], "y": note["y"] });
            block
        })
        .collect();
    document(content)
}

fn smart_link(page: &Page) -> Value {
    let url = page.properties.get("external_url").and_then(Value::as_str);
    document(
        url.map(|url| {
            let mut link = text(url);
            link["marks"] = json!([{ "type": "link", "attrs": { "href": url } }]);
            json!({ "type": "paragraph", "content": [link] })
        })
        .into_iter()
        .collect(),
    )
}

/// The database's title, description and stored cells as a table. Computed columns are left empty:
/// their values come from other data and can differ from reader to reader.
async fn database(page: &Page) -> laravel::Result<Value> {
    let found = match database_id_of(page) {
        Some(id) => PageDatabase::find(id)
            .await?
            .filter(|database| database.organization_id == page.organization_id),
        None => None,
    };
    let Some(database) = found else {
        return Ok(document(vec![paragraph("This page shows no database.")]));
    };

    let rows = PageDatabaseEntry::query()
        .filter(PageDatabaseEntry::database_id.eq(database.id))
        .order_by(PageDatabaseEntry::sort_order.asc())
        .order_by(PageDatabaseEntry::id.asc())
        .get()
        .await?;
    let columns: Vec<Value> = database.columns_schema.as_array().cloned().unwrap_or_default();
    let people = people_in(&columns, &rows).await?;

    let header = columns
        .iter()
        .map(|column| table_cell("tableHeader", paragraph(column["name"].as_str().unwrap_or_default())))
        .collect::<Vec<_>>();
    let mut table_rows = vec![json!({ "type": "tableRow", "content": header })];
    for row in &rows {
        let cells: Vec<Value> = columns
            .iter()
            .map(|column| {
                let id = column["id"].as_str().unwrap_or_default();
                table_cell("tableCell", cell_block(column, &row.cells[id], &people))
            })
            .collect();
        table_rows.push(json!({ "type": "tableRow", "attrs": { "row": row.id }, "content": cells }));
    }

    // Widths are how someone likes to look at the table, not what it says.
    let schema: Vec<Value> = columns
        .into_iter()
        .map(|mut column| {
            if let Some(column) = column.as_object_mut() {
                column.remove("width");
            }
            column
        })
        .collect();
    let mut content = vec![paragraph(&database.title)];
    content.extend(database.description.as_deref().map(paragraph));
    content.push(json!({ "type": "table", "attrs": { "columns": schema }, "content": table_rows }));

    let mut doc = document(content);
    doc["attrs"] = json!({ "database_id": database.id });
    Ok(doc)
}

fn table_cell(kind: &str, block: Value) -> Value {
    json!({ "type": kind, "content": [block] })
}

async fn people_in(columns: &[Value], rows: &[PageDatabaseEntry]) -> laravel::Result<HashMap<u64, String>> {
    let ids: HashSet<u64> = columns
        .iter()
        .filter(|column| column["type"] == "person")
        .filter_map(|column| column["id"].as_str())
        .flat_map(|id| rows.iter().filter_map(move |row| row.cells[id].as_u64()))
        .collect();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(User::query()
        .filter(User::id.is_in(ids.into_iter().collect::<Vec<_>>()))
        .get()
        .await?
        .into_iter()
        .map(|user| (user.id, user.name))
        .collect())
}

fn cell_block(column: &Value, value: &Value, people: &HashMap<u64, String>) -> Value {
    let kind = column["type"].as_str().unwrap_or_default();
    if matches!(kind, "rollup" | "formula") {
        return paragraph("");
    }
    if kind == "person"
        && let Some(id) = value.as_u64()
    {
        let label = people.get(&id).cloned().unwrap_or_else(|| format!("#{id}"));
        // Marked as a cell so that renaming the person is not read as a change.
        let mention = json!({ "type": "mention", "attrs": { "id": id, "label": label, "cell": true } });
        return json!({ "type": "paragraph", "content": [mention] });
    }
    paragraph(&cell_text(kind, value))
}

fn cell_text(kind: &str, value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Bool(checked) => if *checked { "[x]" } else { "[ ]" }.to_owned(),
        Value::Number(number) => match number.as_f64() {
            Some(float) if float.fract() == 0.0 && float.abs() < 1e15 => format!("{float:.0}"),
            _ => number.to_string(),
        },
        Value::Array(items) => items
            .iter()
            .map(|item| {
                let text = cell_text(kind, item);
                if kind == "relation" { format!("#{text}") } else { text }
            })
            .collect::<Vec<_>>()
            .join(", "),
        Value::Object(_) => value.to_string(),
    }
}
