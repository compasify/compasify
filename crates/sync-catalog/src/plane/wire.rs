use crate::container::required;
use crate::{Failure, Reader, Result};
use integration_sync::Timestamp;
use serde::{Deserialize, de::DeserializeOwned};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Viewer {
    pub id: String,
    pub principal_kind: String,
    pub application: Application,
    pub on_behalf_of_user: bool,
    pub scopes: Vec<String>,
    #[serde(rename = "email")]
    _email: Option<String>,
    #[serde(rename = "display_name")]
    _display_name: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Application {
    pub id: String,
    #[serde(rename = "slug")]
    _slug: String,
    #[serde(rename = "name")]
    _name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Workspace {
    pub id: String,
    pub slug: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Permissions {
    #[serde(deserialize_with = "required")]
    pub relation: Option<String>,
    pub permission_grants: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Project {
    pub id: String,
    pub name: String,
    pub updated_at: Timestamp,
    #[serde(deserialize_with = "required")]
    pub archived_at: Option<Timestamp>,
    pub network: u8,
    pub cycle_view: bool,
    pub module_view: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Group {
    pub id: String,
    pub name: String,
    pub updated_at: Timestamp,
    #[serde(deserialize_with = "required")]
    pub archived_at: Option<Timestamp>,
    pub total_issues: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Item {
    pub id: String,
    pub name: String,
    pub updated_at: Timestamp,
    pub project_id: String,
    pub state_id: String,
    pub module_ids: Vec<String>,
    pub is_draft: bool,
    #[serde(deserialize_with = "required")]
    pub parent_id: Option<String>,
    #[serde(deserialize_with = "required")]
    pub cycle_id: Option<String>,
    #[serde(deserialize_with = "required")]
    pub archived_at: Option<Timestamp>,
}

pub(super) trait Row: DeserializeOwned {
    const FIELDS: &'static str;
    const ARCHIVE: &'static str;
    fn id(&self) -> &str;
}

impl Row for Item {
    const FIELDS: &'static str =
        "id,name,project_id,state_id,cycle_id,module_ids,parent_id,updated_at,is_draft,archived_at";
    // The default list silently excludes triage, drafts and archives.
    const ARCHIVE: &'static str = "archived";
    fn id(&self) -> &str {
        &self.id
    }
}

impl Row for Group {
    const FIELDS: &'static str = "id,name,updated_at,archived_at,total_issues";
    const ARCHIVE: &'static str = "include_archived";
    fn id(&self) -> &str {
        &self.id
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch<T> {
    data: Vec<T>,
    total_count: usize,
    pagination: Pagination,
    #[serde(deserialize_with = "required")]
    previous: Option<usize>,
    #[serde(deserialize_with = "required")]
    next: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pagination {
    style: String,
}

pub(super) async fn collect<T: Row>(reader: &mut Reader<'_>, path: &str) -> Result<Vec<T>> {
    let mut rows: Vec<T> = Vec::new();
    let mut total = None;
    loop {
        let offset = rows.len();
        let batch: Batch<T> = reader
            .get(
                path,
                &[
                    ("fields", T::FIELDS),
                    (T::ARCHIVE, "true"),
                    ("order_by", "id"),
                    ("per_page", "50"),
                    ("offset", &offset.to_string()),
                ],
            )
            .await?;
        if batch.total_count > 10_000 {
            return Err(Failure::Limit);
        }
        let expected = *total.get_or_insert(batch.total_count);
        let end = expected.min(offset + 50);
        if batch.pagination.style != "offset"
            || batch.total_count != expected
            || batch.data.len() != end - offset
            || batch.previous != offset.checked_sub(50)
            || batch.next != (end < expected).then_some(end)
        {
            return Err(Failure::Inconsistent);
        }
        for row in batch.data {
            if !super::valid(row.id()) || rows.last().is_some_and(|last| last.id() >= row.id()) {
                return Err(Failure::Inconsistent);
            }
            rows.push(row);
        }
        if batch.next.is_none() {
            return Ok(rows);
        }
    }
}
