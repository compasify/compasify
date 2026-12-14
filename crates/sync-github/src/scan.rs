use std::{collections::BTreeSet, time::Duration};

use integration_sync::Page;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::{Client, Failure, Gate, Result, graph::Graph, transport::Transport, wire::*};

pub(crate) const SCOPE: &str = include_str!("scope.graphql");
pub(crate) const ISSUES: &str = include_str!("issues.graphql");
pub(crate) const PROJECTS: &str = include_str!("projects.graphql");

pub(crate) async fn acquire(client: &Client, gate: &dyn Gate, transport: &dyn Transport) -> Result<Page> {
    let mut scan = Scan {
        client,
        gate,
        transport,
        requests: 512,
        bytes: 32 * 1024 * 1024,
    };
    let proof = scan.proof().await?;
    let first = scan.snapshot().await?;
    if proof != scan.proof().await? || first != scan.snapshot().await? || proof != scan.proof().await? {
        return Err(Failure::Inconsistent);
    }
    if !gate.allowed().await {
        return Err(Failure::Denied);
    }
    Ok(first)
}

struct Scan<'a> {
    client: &'a Client,
    gate: &'a dyn Gate,
    transport: &'a dyn Transport,
    requests: usize,
    bytes: usize,
}

impl Scan<'_> {
    async fn read<T: DeserializeOwned>(&mut self, query: &'static str, variables: Value) -> Result<T> {
        self.requests = self.requests.checked_sub(1).ok_or(Failure::Limit)?;
        let limit = self.bytes.min(4 * 1024 * 1024);
        if limit == 0 {
            return Err(Failure::Limit);
        }
        if !self.gate.allowed().await {
            return Err(Failure::Denied);
        }
        let body = serde_json::to_vec(&json!({"query":query, "variables":variables})).map_err(|_| Failure::Invalid)?;
        let bytes = tokio::time::timeout(
            Duration::from_secs(15),
            self.transport.query(self.client, self.gate, body, limit),
        )
        .await
        .map_err(|_| Failure::Timeout)??;
        if bytes.len() > limit {
            return Err(Failure::Limit);
        }
        self.bytes -= bytes.len();
        let response: Response<T> = serde_json::from_slice(&bytes).map_err(|_| Failure::Invalid)?;
        if !response.errors.is_empty() {
            return Err(
                if response
                    .errors
                    .iter()
                    .all(|p| p.kind.as_deref() == Some("RATE_LIMITED"))
                {
                    Failure::RetryLater
                } else {
                    Failure::Denied
                },
            );
        }
        let data = response.data.ok_or(Failure::Denied)?;
        if self.client.0.viewer_id != data.viewer.id {
            return Err(Failure::Denied);
        }
        data.node.ok_or(Failure::Denied)
    }

    async fn proof(&mut self) -> Result<Vec<Proof>> {
        let client = self.client;
        let config = &client.0;
        let ids = config
            .repository_ids
            .iter()
            .chain(&config.project_ids)
            .collect::<Vec<_>>();
        let rows: Vec<Proof> = self.read(SCOPE, json!({"ids":ids})).await?;
        if rows.len() != ids.len() {
            return Err(Failure::Denied);
        }
        for (i, (row, id)) in rows.iter().zip(ids).enumerate() {
            row.validate(id, i < config.repository_ids.len())?;
        }
        Ok(rows)
    }

    async fn snapshot(&mut self) -> Result<Page> {
        let client = self.client;
        let mut graph = Graph::default();
        for id in &client.0.repository_ids {
            let mut cursor = Cursor::default();
            let mut header: Option<Repository> = None;
            loop {
                let repo: Repository = self.read(ISSUES, json!({"id":id, "after":cursor.after})).await?;
                if repo.id != *id || repo.visibility != "PUBLIC" || repo.is_private {
                    return Err(Failure::Denied);
                }
                let more = cursor.advance(&repo.issues)?;
                if let Some(first) = &header {
                    if first.updated_at != repo.updated_at
                        || first.name_with_owner != repo.name_with_owner
                        || first.labels != repo.labels
                    {
                        return Err(Failure::Inconsistent);
                    }
                } else {
                    graph.repository(&repo)?;
                }
                for issue in &repo.issues.nodes {
                    graph.issue(id, issue)?;
                }
                if !more {
                    break;
                }
                header = Some(repo);
            }
        }
        for id in &client.0.project_ids {
            let mut cursor = Cursor::default();
            let mut header: Option<Project> = None;
            loop {
                let project: Project = self.read(PROJECTS, json!({"id":id, "after":cursor.after})).await?;
                if project.id != *id || !project.public {
                    return Err(Failure::Denied);
                }
                let more = cursor.advance(&project.items)?;
                if let Some(first) = &header {
                    if first.updated_at != project.updated_at
                        || first.closed != project.closed
                        || first.title != project.title
                        || first.fields != project.fields
                    {
                        return Err(Failure::Inconsistent);
                    }
                } else {
                    graph.project(&project)?;
                }
                for item in &project.items.nodes {
                    graph.item(&project, item)?;
                }
                if !more {
                    break;
                }
                header = Some(project);
            }
        }
        Ok(graph.finish())
    }
}

#[derive(Default)]
struct Cursor {
    after: Option<String>,
    seen: BTreeSet<String>,
    total: Option<usize>,
    count: usize,
}

impl Cursor {
    fn advance<T>(&mut self, page: &Connection<T>) -> Result<bool> {
        page.check_cursor()?;
        if page.total_count > 10_000 {
            return Err(Failure::Limit);
        }
        let more = page.page_info.has_next_page;
        let n = page.nodes.len();
        if self
            .total
            .replace(page.total_count)
            .is_some_and(|old| old != page.total_count)
            || n > 25
            || (more && n != 25)
            || (self.count != 0 && n == 0)
            || self.count + n > page.total_count
            || more != (self.count + n < page.total_count)
            || page
                .page_info
                .end_cursor
                .as_ref()
                .is_some_and(|v| !self.seen.insert(v.clone()))
        {
            return Err(Failure::Inconsistent);
        }
        self.count += n;
        self.after.clone_from(&page.page_info.end_cursor);
        Ok(more)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_rejects_repeat_short_pages_and_drift() {
        let page = |count: usize, total: usize, cursor: &str, more: bool| Connection {
            total_count: total,
            nodes: vec![(); count],
            page_info: PageInfo {
                end_cursor: Some(cursor.into()),
                has_next_page: more,
            },
        };
        for second in [page(1, 26, "a", false), page(2, 27, "b", false), page(1, 26, "b", true)] {
            let mut c = Cursor::default();
            assert_eq!(c.advance(&page(25, 26, "a", true)), Ok(true));
            assert_eq!(c.advance(&second), Err(Failure::Inconsistent));
        }
        let mut c = Cursor::default();
        assert_eq!(c.advance(&page(1, 26, "a", true)), Err(Failure::Inconsistent));
    }
}
