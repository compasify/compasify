//! What reviewers are asked to read on a page. Pages written in the editor show their text; a
//! whiteboard, a spreadsheet, a database and a Smart Link keep their content elsewhere, so it is laid out here as
//! a document that can be kept as the sent version, read, compared and fingerprinted.

use std::collections::{HashMap, HashSet};

use laravel::auth::Access;
use serde_json::{Value, json};

use crate::models::{
    Page, PageContentType, PageDatabase, PageDatabaseEntry, PageDatabasePolicy, PageVersion, PageVersionReason, User,
};
use crate::services::{docs_designs, docs_interfaces, docs_spreadsheets};

pub fn keeps_content_elsewhere(content_type: PageContentType) -> bool {
    matches!(
        content_type,
        PageContentType::Whiteboard
            | PageContentType::Database
            | PageContentType::SmartLink
            | PageContentType::Spreadsheet
            | PageContentType::Design
            | PageContentType::Presentation
            | PageContentType::Interface
    )
}

pub async fn reviewed_document(page: &Page) -> laravel::Result<Value> {
    Ok(match page.content_type {
        PageContentType::Whiteboard => whiteboard(page),
        PageContentType::Spreadsheet => spreadsheet(page).await?,
        PageContentType::Design | PageContentType::Presentation => design(page).await?,
        PageContentType::Interface => interface(page).await?,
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

/// One paragraph per item, read top to bottom. Everything about an item is part of what
/// the board says: where it is, how it looks and what it connects.
fn whiteboard(page: &Page) -> Value {
    let mut items: Vec<&Value> = page
        .properties
        .get("whiteboard")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .collect();
    let at = |item: &Value, key: &str| item[key].as_f64().unwrap_or(0.0);
    items.sort_by(|a, b| {
        at(a, "y")
            .total_cmp(&at(b, "y"))
            .then(at(a, "x").total_cmp(&at(b, "x")))
            .then(a["id"].as_str().cmp(&b["id"].as_str()))
    });

    let content = items
        .into_iter()
        .map(|item| {
            let mut body = super::docs::whiteboard_text(item);
            if let Some(key) = item["issue_key"].as_str() {
                body = format!("{body}\n{key}");
            }
            let mut attrs = item.as_object().cloned().unwrap_or_default();
            // The text is in the paragraph; the linked issue is named there by its key.
            for key in ["text", "cells", "issue_key", "linked_issue_id", "by"] {
                attrs.remove(key);
            }
            // Connectors name the items they join, so only those need theirs.
            if item["type"].is_null() {
                attrs.remove("id");
            }
            let mut block = paragraph(&body);
            block["attrs"] = Value::Object(attrs);
            block
        })
        .collect();
    document(content)
}

/// A paragraph for every row that says something, with the address, value and formula of its cells.
async fn spreadsheet(page: &Page) -> laravel::Result<Value> {
    let found = docs_spreadsheets::of_page(page).await?;
    let mut content = Vec::new();
    for sheet in found
        .iter()
        .flat_map(|found| docs_spreadsheets::sheets(&found.workbook))
    {
        content.push(json!({ "type": "heading", "attrs": { "level": 2 }, "content": [text(sheet.name)] }));
        for row in sheet.cells.chunk_by(|a, b| a.row == b.row) {
            let cells: Vec<String> = row
                .iter()
                .map(|cell| match cell.formula {
                    Some(formula) => format!("{}: {} ({formula})", cell.address(), cell.text),
                    None => format!("{}: {}", cell.address(), cell.text),
                })
                .collect();
            content.push(paragraph(&cells.join("\n")));
        }
    }
    Ok(document(content))
}

/// The texts of every page. The version number changes with every edit, so a moved picture or another
/// color counts as a change as well.
async fn design(page: &Page) -> laravel::Result<Value> {
    let (design, version) = docs_designs::document(page).await?;
    let mut content = vec![paragraph(&format!("Design version {version}"))];
    for (index, sheet) in design.pages.iter().enumerate() {
        let title = match sheet.name.as_str() {
            "" => format!("Page {}", index + 1),
            name => format!("Page {}: {name}", index + 1),
        };
        content.push(json!({ "type": "heading", "attrs": { "level": 2 }, "content": [text(&title)] }));
        content.extend(
            sheet
                .elements
                .iter()
                .map(compasify_design::Element::plain_text)
                .filter(|text| !text.is_empty())
                .map(|text| paragraph(&text)),
        );
    }
    Ok(document(content))
}

async fn interface(page: &Page) -> laravel::Result<Value> {
    let version = docs_interfaces::of_page(page).await?.map_or(0, |state| state.version);
    let mut content = vec![paragraph(&format!("Design version {version}"))];
    let words = page.content_stripped.as_deref().unwrap_or_default();
    content.extend(words.lines().filter(|line| !line.trim().is_empty()).map(paragraph));
    Ok(document(content))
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
