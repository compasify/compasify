//! Workbooks of spreadsheet pages: how they are kept, copied and read as text.

use laravel::model::create;
use serde_json::Value;

use crate::models::{Page, PageSpreadsheet};

/// Enough for search and Ask AI to know what a workbook is about without indexing every number in it.
const MAX_TEXT_CHARS: usize = 200_000;
const BOOLEAN: u64 = 3;

pub struct Sheet<'a> {
    pub name: &'a str,
    /// Filled cells from the top left to the bottom right.
    pub cells: Vec<Cell<'a>>,
}

pub struct Cell<'a> {
    pub row: u32,
    pub column: u32,
    pub text: String,
    pub formula: Option<&'a str>,
}

impl Cell<'_> {
    /// The address people know the cell by, such as `B12`.
    pub fn address(&self) -> String {
        let mut letters = Vec::new();
        let mut left = self.column + 1;
        while left > 0 {
            letters.push(char::from(b'A' + ((left - 1) % 26) as u8));
            left = (left - 1) / 26;
        }
        letters.iter().rev().collect::<String>() + &(self.row + 1).to_string()
    }
}

pub async fn of_page(page: &Page) -> laravel::Result<Option<PageSpreadsheet>> {
    PageSpreadsheet::query()
        .filter(PageSpreadsheet::page_id.eq(page.id))
        .first()
        .await
}

/// Gives `target` its own copy of the workbook of `source`, and returns the text of it.
pub async fn copy(source: &Page, target: &Page) -> laravel::Result<Option<String>> {
    let Some(found) = of_page(source).await? else {
        return Ok(None);
    };
    let text = text(&found.workbook);
    create!(PageSpreadsheet {
        organization_id: target.organization_id,
        page_id: target.id,
        workbook: found.workbook,
        version: 1,
        updated_by_id: Some(target.owned_by_id),
    })
    .await?;
    Ok(Some(text))
}

/// The sheets in the order of their tabs.
pub fn sheets(workbook: &Value) -> Vec<Sheet<'_>> {
    workbook["sheetOrder"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|id| workbook["sheets"].get(id))
        .map(|sheet| Sheet {
            name: sheet["name"].as_str().unwrap_or_default(),
            cells: cells(&sheet["cellData"]),
        })
        .collect()
}

fn numbered(value: &Value) -> Vec<(u32, &Value)> {
    let mut items: Vec<(u32, &Value)> = value
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(key, item)| Some((key.parse().ok()?, item)))
        .collect();
    items.sort_by_key(|(index, _)| *index);
    items
}

fn cells(rows: &Value) -> Vec<Cell<'_>> {
    numbered(rows)
        .into_iter()
        .flat_map(|(row, columns)| {
            numbered(columns).into_iter().filter_map(move |(column, cell)| {
                let text = cell_text(cell);
                let formula = cell["f"].as_str().filter(|formula| !formula.is_empty());
                (!text.trim().is_empty() || formula.is_some()).then_some(Cell {
                    row,
                    column,
                    text,
                    formula,
                })
            })
        })
        .collect()
}

fn cell_text(cell: &Value) -> String {
    match &cell["v"] {
        Value::String(text) => text.clone(),
        // The editor keeps checked and unchecked as 1 and 0.
        Value::Number(number) if cell["t"] == BOOLEAN => {
            if number.as_f64() == Some(0.0) { "FALSE" } else { "TRUE" }.to_owned()
        }
        Value::Number(number) => number.to_string(),
        Value::Bool(value) => if *value { "TRUE" } else { "FALSE" }.to_owned(),
        // Text with mixed formatting is kept as a small document.
        _ => cell["p"]["body"]["dataStream"]
            .as_str()
            .unwrap_or_default()
            .replace('\r', "\n")
            .trim()
            .to_owned(),
    }
}

/// What the workbook says, a line for every row.
pub fn text(workbook: &Value) -> String {
    let mut lines = Vec::new();
    for sheet in sheets(workbook) {
        lines.push(sheet.name.to_owned());
        for row in sheet.cells.chunk_by(|a, b| a.row == b.row) {
            lines.push(row.iter().map(|cell| cell.text.as_str()).collect::<Vec<_>>().join(" "));
        }
    }
    lines.join("\n").chars().take(MAX_TEXT_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_rows_in_order_and_names_cells_like_excel() {
        let workbook = json!({
            "sheetOrder": ["b", "a"],
            "sheets": {
                "a": { "name": "Second", "cellData": { "0": { "0": { "v": 1, "t": 3 } } } },
                "b": { "name": "First", "cellData": {
                    "10": { "27": { "v": 3, "f": "=1+2" } },
                    "2": { "1": { "p": { "body": { "dataStream": "Rich\r\n" } } }, "0": { "v": "Plain" }, "5": { "s": "x" } }
                } }
            }
        });
        assert_eq!(text(&workbook), "First\nPlain Rich\n3\nSecond\nTRUE");
        let addresses: Vec<String> = sheets(&workbook)[0].cells.iter().map(Cell::address).collect();
        assert_eq!(addresses, ["A3", "B3", "AB11"]);
    }
}
