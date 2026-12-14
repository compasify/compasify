use std::collections::BTreeSet;
use std::time::Duration;

use integration_sync::{Page, Timestamp};
use serde_json::Value;

use crate::graph::{Graph, Index, Project};
use crate::transport::Transport;
use crate::wire::{decode, id, size, text, unrestricted};
use crate::{Client, Failure, Gate, Result, Variant};

const PAGE_SIZE: usize = 50;
const MAX_ISSUES: usize = 5000;
const MAX_CHILDREN: usize = 5000;

pub(crate) async fn acquire(
    client: &Client,
    gate: &dyn Gate,
    transport: &dyn Transport,
    since: Option<Timestamp>,
) -> Result<Page> {
    let mut scan = Scan {
        client,
        gate,
        transport,
        requests: 1024,
        bytes: 32 * 1024 * 1024,
        values: 1_000_000,
    };
    let scope = scan.scope().await?;
    let before = scan.index(&scope.project).await?;
    let lower = since.map(|s| (s.as_millisecond() - 120_000).max(0));
    let mut graph = Graph::new(&scope.project, &before, &scope.principal, &scope.version)?;
    let mut remaining: BTreeSet<i64> = before
        .issues
        .iter()
        .filter(|(_, issue)| lower.is_none_or(|bound| issue.updated.as_millisecond() >= bound))
        .map(|(&id, _)| id)
        .collect();

    let mut cursor = Cursor::default();
    loop {
        let page = scan.search(&mut cursor, true, lower).await?;
        for issue in rows(&page, "issues")? {
            let key = id(&issue["id"])?;
            if !remaining.remove(&key) {
                return Err(Failure::Inconsistent);
            }
            graph.issue(&scope.project, &before, issue, &page["names"], &page["schema"])?;
            for (kind, list) in [("comment", "comments"), ("worklog", "worklogs")] {
                let embedded = issue["fields"].get(kind).ok_or(Failure::Denied)?;
                let hydrated = scan.hydrate(key, kind, list, embedded).await?;
                graph.children(key, kind, &hydrated)?;
            }
        }
        if cursor.finished {
            break;
        }
    }
    if !remaining.is_empty() || before != scan.index(&scope.project).await? || scope != scan.scope().await? {
        return Err(Failure::Inconsistent);
    }
    if !gate.allowed().await {
        return Err(Failure::Denied);
    }
    graph.finish()
}

struct Scan<'a> {
    client: &'a Client,
    gate: &'a dyn Gate,
    transport: &'a dyn Transport,
    requests: usize,
    bytes: usize,
    values: usize,
}

#[derive(Eq, PartialEq)]
struct Scope {
    principal: String,
    version: String,
    project: Project,
}

impl Scan<'_> {
    async fn get(&mut self, route: &str, query: &[(&str, String)]) -> Result<Value> {
        self.requests = self.requests.checked_sub(1).ok_or(Failure::Limit)?;
        let limit = self.bytes.min(4 * 1024 * 1024);
        if limit == 0 {
            return Err(Failure::Limit);
        }
        if !self.gate.allowed().await {
            return Err(Failure::Denied);
        }
        let url = self.client.endpoint(route, query)?;
        let bytes = tokio::time::timeout(
            Duration::from_secs(15),
            self.transport.get(self.client, self.gate, url, limit),
        )
        .await
        .map_err(|_| Failure::Timeout)??;
        if bytes.len() > limit {
            return Err(Failure::Limit);
        }
        self.bytes -= bytes.len();
        decode(&bytes, &mut self.values)
    }

    async fn scope(&mut self) -> Result<Scope> {
        let profile = self.client.settings();
        let variant = profile.variant;
        let project_id = profile.project_id;
        let server = self.get("serverInfo", &[]).await?;
        let location = crate::normalize_site(text(&server["baseUrl"])?)?;
        let deployment = text(&server["deploymentType"])?;
        let version = text(&server["version"])?.to_owned();
        let semver = version
            .split('.')
            .map(str::parse::<u32>)
            .collect::<std::result::Result<Vec<_>, _>>();
        let compatible = match variant {
            Variant::Cloud => deployment == "Cloud",
            Variant::DataCenter => {
                matches!(deployment, "Data Center" | "DataCenter") && matches!(semver.as_deref(), Ok([10, _, _]))
            }
            Variant::Server => deployment == "Server" && matches!(semver.as_deref(), Ok([9, 12, _])),
        };
        if location != self.client.settings().base_url || !compatible {
            return Err(Failure::Unsupported);
        }
        let me = self.get("myself", &[]).await?;
        if me["active"] != true {
            return Err(Failure::Denied);
        }
        let principal = text(&me[if variant == Variant::Cloud { "accountId" } else { "key" }])?.to_owned();
        let permissions = self
            .get(
                "mypermissions",
                &[
                    ("projectId", project_id.to_string()),
                    ("permissions", "BROWSE_PROJECTS".into()),
                ],
            )
            .await?;
        if permissions["permissions"]["BROWSE_PROJECTS"]["havePermission"] != true {
            return Err(Failure::Denied);
        }
        let project = self.get(&format!("project/{project_id}"), &[]).await?;
        unrestricted(&project)?;
        if id(&project["id"])? != project_id
            || !matches!(project["projectTypeKey"].as_str(), Some("software" | "business"))
        {
            return Err(Failure::Unsupported);
        }
        let project = Project {
            id: project_id,
            name: text(&project["name"])?.to_owned(),
            key: text(&project["key"])?.to_owned(),
            kind: text(&project["projectTypeKey"])?.to_owned(),
        };
        Ok(Scope {
            principal,
            version,
            project,
        })
    }

    /// A thin pass independent of the updated filter catches lost pages, moved
    /// issues and cross-project references even when only a delta is imported.
    async fn index(&mut self, project: &Project) -> Result<Index> {
        let mut index = Index::default();
        let mut cursor = Cursor::default();
        loop {
            let page = self.search(&mut cursor, false, None).await?;
            for issue in rows(&page, "issues")? {
                index.add(project, issue)?;
            }
            if cursor.finished {
                return Ok(index);
            }
        }
    }

    async fn search(&mut self, cursor: &mut Cursor, detail: bool, lower: Option<i64>) -> Result<Value> {
        let config = self.client.settings();
        let cloud = config.variant == Variant::Cloud;
        let mut jql = format!("project = {}", config.project_id);
        if let Some(lower) = lower {
            jql.push_str(&format!(" AND updated >= {lower}"));
        }
        jql.push_str(" ORDER BY key ASC");
        let mut query = vec![("jql", jql), ("maxResults", PAGE_SIZE.to_string())];
        if detail {
            query.extend([("fields", "*all".into()), ("expand", "names,schema".into())]);
        } else {
            query.push(("fields", "project,security,updated,issuetype".into()));
        }
        let path = if cloud {
            if let Some(token) = &cursor.token {
                query.push(("nextPageToken", token.clone()));
            }
            "search/jql"
        } else {
            query.push(("startAt", cursor.seen.to_string()));
            "search"
        };
        let page = self.get(path, &query).await?;
        let count = rows(&page, "issues")?.len();
        if count > PAGE_SIZE || cursor.seen + count > MAX_ISSUES {
            return Err(Failure::Limit);
        }
        if cloud {
            cursor.cloud(&page, count)?;
        } else {
            cursor.offset(&page, count, MAX_ISSUES)?;
        }
        Ok(page)
    }

    async fn hydrate(&mut self, issue: i64, kind: &str, list: &str, embedded: &Value) -> Result<Vec<Value>> {
        unrestricted(embedded)?;
        let partial = rows(embedded, list)?;
        let mut cursor = Cursor::default();
        cursor.offset(embedded, partial.len(), MAX_CHILDREN)?;
        if cursor.finished {
            return Ok(partial.to_vec());
        }
        // An expanded list can be truncated. Re-read from zero and cross-check
        // both the count and the immutable IDs of the expanded prefix.
        let mut cursor = Cursor {
            total: cursor.total,
            ..Default::default()
        };
        let mut items = Vec::new();
        while !cursor.finished {
            let page = self
                .get(
                    &format!("issue/{issue}/{kind}"),
                    &[
                        ("startAt", cursor.seen.to_string()),
                        ("maxResults", PAGE_SIZE.to_string()),
                    ],
                )
                .await?;
            let batch = rows(&page, list)?;
            if batch.len() > PAGE_SIZE {
                return Err(Failure::Limit);
            }
            cursor.offset(&page, batch.len(), MAX_CHILDREN)?;
            items.extend_from_slice(batch);
        }
        for (a, b) in partial.iter().zip(&items) {
            unrestricted(a)?;
            if id(&a["id"])? != id(&b["id"])? || a["updated"] != b["updated"] {
                return Err(Failure::Inconsistent);
            }
        }
        Ok(items)
    }
}

fn rows<'a>(page: &'a Value, name: &str) -> Result<&'a [Value]> {
    page[name].as_array().map(Vec::as_slice).ok_or(Failure::Invalid)
}

#[derive(Default)]
struct Cursor {
    seen: usize,
    total: Option<usize>,
    token: Option<String>,
    tokens: BTreeSet<String>,
    finished: bool,
}

impl Cursor {
    fn cloud(&mut self, page: &Value, count: usize) -> Result<()> {
        if page.get("startAt").is_some() || page.get("total").is_some() {
            return Err(Failure::Inconsistent);
        }
        self.finished = page["isLast"].as_bool().ok_or(Failure::Inconsistent)?;
        match (self.finished, page.get("nextPageToken")) {
            (true, None | Some(Value::Null)) if self.seen == 0 || count != 0 => (),
            (false, Some(Value::String(token)))
                if count != 0
                    && (1..=4096).contains(&token.len())
                    && !token.chars().any(char::is_control)
                    && token.trim() == token
                    && self.tokens.insert(token.clone()) =>
            {
                self.token = Some(token.clone());
            }
            _ => return Err(Failure::Inconsistent),
        }
        self.seen += count;
        Ok(())
    }

    fn offset(&mut self, page: &Value, count: usize, limit: usize) -> Result<()> {
        let total = size(&page["total"])?;
        let max = size(&page["maxResults"])?;
        if total > limit {
            return Err(Failure::Limit);
        }
        if size(&page["startAt"])? != self.seen
            || self.total.is_some_and(|old| old != total)
            || self.seen + count > total
            || count > max
            || (count == 0 && total != 0)
            || page.get("nextPageToken").is_some()
        {
            return Err(Failure::Inconsistent);
        }
        self.total = Some(total);
        self.seen += count;
        self.finished = self.seen == total;
        if page.get("isLast").is_some_and(|v| v != self.finished) {
            return Err(Failure::Inconsistent);
        }
        Ok(())
    }
}
