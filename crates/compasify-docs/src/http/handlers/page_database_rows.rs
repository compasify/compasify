//! Changes to several rows of a data table at once: adding between rows, copying, moving, clearing and deleting.

use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::{Value, json};

use super::page_databases::broadcast_database_updated;
use crate::models::{PageDatabase, PageDatabaseEntry, PageDatabasePolicy, User};
use crate::services::docs_approvals;
use crate::support::lexorank;

const MAX_BATCH_ROWS: usize = 1000;
/// Long before ranks fill the column that stores them, the rows are spread out again.
const MAX_RANK_CHARS: usize = 48;

#[laravel::input]
#[validate(authenticated)]
pub struct BatchDatabaseRowsInput {
    /// `insert`, `duplicate`, `move`, `clear` or `delete`.
    #[validate(max_length(16))]
    pub action: String,
    pub row_ids: Option<Vec<u64>>,
    /// With `clear`, empties this column on every row instead of the rows in `row_ids`.
    #[validate(max_length(64))]
    pub column_id: Option<String>,
    /// The row that `insert` and `move` put rows next to.
    pub anchor_id: Option<u64>,
    /// `before` or `after` the anchor.
    #[validate(max_length(8))]
    pub place: Option<String>,
}

pub async fn batch(
    Authenticated(user): Authenticated<User>,
    page_database: PageDatabase,
    input: ValidRequest<BatchDatabaseRowsInput>,
) -> laravel::Result<Json<Value>> {
    user.authorize(PageDatabasePolicy::update, &page_database).await?;
    let (form, _req) = input.into_parts();
    let chosen: HashSet<u64> = form.row_ids.unwrap_or_default().into_iter().collect();
    if chosen.len() > MAX_BATCH_ROWS {
        invalid!(row_ids => "Too many rows were chosen.");
    }
    let action = form.action.as_str();
    if !["insert", "duplicate", "move", "clear", "delete"].contains(&action) {
        invalid!(action => "Unknown action.");
    }
    if chosen.is_empty() && action != "insert" && form.column_id.is_none() {
        invalid!(row_ids => "Choose at least one row.");
    }
    let before = form.place.as_deref() == Some("before");

    let created_ids = db::transaction(async |_| {
        let rows = PageDatabaseEntry::query()
            .filter(PageDatabaseEntry::database_id.eq(page_database.id))
            .order_by(PageDatabaseEntry::sort_order.asc())
            .order_by(PageDatabaseEntry::id.asc())
            .lock_for_update()
            .get()
            .await?;
        let (picked, others): (Vec<PageDatabaseEntry>, Vec<PageDatabaseEntry>) =
            rows.iter().cloned().partition(|row| chosen.contains(&row.id));
        let mut created = Vec::new();

        match action {
            "clear" => {
                let targets = if form.column_id.is_some() { rows } else { picked };
                for mut row in targets {
                    let mut cells = row.cells.as_object().cloned().unwrap_or_default();
                    match form.column_id.as_deref() {
                        Some(id) => {
                            if cells.remove(id).is_none() {
                                continue;
                            }
                        }
                        None => cells.clear(),
                    }
                    update!(row {
                        cells: Value::Object(cells),
                        updated_by_id: Some(user.id),
                    })
                    .await?;
                }
            }
            "delete" => {
                for row in picked {
                    row.delete().await?;
                }
            }
            "move" => {
                let index = position(&others, form.anchor_id, before)?;
                let ranks = make_room(others, index, picked.len()).await?;
                for (mut row, rank) in picked.into_iter().zip(ranks) {
                    update!(row {
                        sort_order: &rank,
                        updated_by_id: Some(user.id),
                    })
                    .await?;
                }
            }
            _ => {
                // Copies go right under the last row that was chosen.
                let (index, contents) = if action == "duplicate" {
                    let index = rows.iter().rposition(|r| chosen.contains(&r.id)).map_or(0, |i| i + 1);
                    (index, picked.into_iter().map(|r| r.cells).collect())
                } else {
                    (position(&rows, form.anchor_id, before)?, vec![json!({})])
                };
                let ranks = make_room(rows, index, contents.len()).await?;
                for (cells, rank) in contents.into_iter().zip(ranks) {
                    let row = create!(PageDatabaseEntry {
                        organization_id: page_database.organization_id,
                        database_id: page_database.id,
                        sort_order: &rank,
                        cells,
                        created_by_id: user.id,
                        updated_by_id: Some(user.id),
                    })
                    .await?;
                    created.push(row.id);
                }
            }
        }
        Ok(created)
    })
    .await?;

    docs_approvals::database_changed(page_database.organization_id, page_database.id, user.id).await?;
    broadcast_database_updated(page_database.space_id, page_database.id, user.id, "rows_changed").await;
    Ok(Json(json!({ "created_ids": created_ids })))
}

/// Where the anchor says new rows go among `rows`.
fn position(rows: &[PageDatabaseEntry], anchor_id: Option<u64>, before: bool) -> laravel::Result<usize> {
    let Some(index) = anchor_id.and_then(|id| rows.iter().position(|r| r.id == id)) else {
        invalid!(anchor_id => "That row no longer exists. Reload and try again.");
    };
    Ok(if before { index } else { index + 1 })
}

/// Ranks for `count` rows that go at `index`. Spreads every row out again when the gap there is used up.
async fn make_room(rows: Vec<PageDatabaseEntry>, index: usize, count: usize) -> laravel::Result<Vec<String>> {
    let before = index.checked_sub(1).map(|i| rows[i].sort_order.as_str());
    let after = rows.get(index).map(|r| r.sort_order.as_str());
    if let Some(ranks) = ranks_between(before, after, count) {
        return Ok(ranks);
    }
    let mut all = lexorank::rebalance(rows.len() + count);
    let ranks: Vec<String> = all.drain(index..index + count).collect();
    let spread: HashMap<u64, String> = rows.iter().map(|r| r.id).zip(all).collect();
    for mut row in rows {
        let rank = &spread[&row.id];
        update!(row { sort_order: rank }).await?;
    }
    Ok(ranks)
}

fn ranks_between(before: Option<&str>, after: Option<&str>, count: usize) -> Option<Vec<String>> {
    let mut ranks: Vec<String> = Vec::with_capacity(count);
    for _ in 0..count {
        let previous = ranks.last().map(String::as_str).or(before);
        let rank = lexorank::try_between(previous, after).ok()?;
        let fits = previous.is_none_or(|p| p < rank.as_str()) && after.is_none_or(|a| rank.as_str() < a);
        if !fits || rank.len() > MAX_RANK_CHARS {
            return None;
        }
        ranks.push(rank);
    }
    Some(ranks)
}

#[cfg(test)]
mod tests {
    use super::ranks_between;

    #[test]
    fn ranks_stay_in_order_or_ask_for_more_room() {
        let ranks = ranks_between(Some("0|aaaaab:"), Some("0|zzzzzz:"), 5);
        if let Some(ranks) = ranks {
            assert!(ranks.windows(2).all(|pair| pair[0] < pair[1]));
        }
        assert_eq!(ranks_between(Some("0|hzzzzz:"), Some("0|hzzzzz:"), 1), None);
    }
}
