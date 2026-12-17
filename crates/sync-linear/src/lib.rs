//! Read-only Linear projection. A stable scan is not a cutover certificate.
mod graph;
mod transport;
mod wire;

use std::collections::BTreeSet;
use std::time::Duration;

use integration_sync::Page;
use reqwest::header::HeaderValue;
use serde::Deserialize;

use graph::Inventory;
use transport::{Budget, GraphQl, Transport};
use wire::{Data, Id, Team};

pub const KINDS: &[&str] = &[
    "attachment",
    "comment",
    "issue",
    "label",
    "link",
    "source_project",
    "state",
    "team",
    "user",
];

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub workspace_id: String,
    pub viewer_id: String,
    pub team_ids: Vec<String>,
    pub token: String,
}

#[async_trait::async_trait]
pub trait Gate: Send + Sync {
    async fn allowed(&self) -> bool;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    Configuration,
    Destination,
    Denied,
    Transport,
    Timeout,
    RetryLater,
    Unsupported,
    Invalid,
    Inconsistent,
    Limit,
}

impl Failure {
    pub fn code(self) -> &'static str {
        match self {
            Self::Configuration => "configuration",
            Self::Destination => "destination",
            Self::Denied => "permission",
            Self::Transport => "transport",
            Self::Timeout => "timeout",
            Self::RetryLater => "retry_later",
            Self::Unsupported => "unsupported_profile",
            Self::Invalid => "invalid_response",
            Self::Inconsistent => "unstable_inventory",
            Self::Limit => "source_limit",
        }
    }
}

type Result<T> = std::result::Result<T, Failure>;

pub struct Client {
    workspace: Id,
    viewer: Id,
    teams: BTreeSet<Id>,
    key: HeaderValue,
}

impl Client {
    pub fn new(settings: Settings) -> Result<Self> {
        let parse = |s: String| Id::try_from(s).map_err(|_| Failure::Configuration);
        if !(1..=8).contains(&settings.team_ids.len())
            || !(16..=2048).contains(&settings.token.len())
            || !settings
                .token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
        {
            return Err(Failure::Configuration);
        }
        let count = settings.team_ids.len();
        let teams = settings
            .team_ids
            .into_iter()
            .map(parse)
            .collect::<Result<BTreeSet<_>>>()?;
        if count != teams.len() {
            return Err(Failure::Configuration);
        }
        let mut key = HeaderValue::from_str(&settings.token).map_err(|_| Failure::Configuration)?;
        key.set_sensitive(true);
        Ok(Self {
            workspace: parse(settings.workspace_id)?,
            viewer: parse(settings.viewer_id)?,
            teams,
            key,
        })
    }

    pub fn instance(&self) -> String {
        self.workspace.to_string()
    }

    pub fn scope(&self) -> String {
        let teams = self.teams.iter().map(ToString::to_string).collect::<Vec<_>>().join(",");
        format!("viewer={};teams={teams}", self.viewer)
    }

    pub async fn scan(&self, gate: &dyn Gate) -> Result<Page> {
        tokio::time::timeout(Duration::from_secs(120), self.acquire(gate, &GraphQl))
            .await
            .map_err(|_| Failure::Timeout)?
    }

    /// Outbound bi-directional update for Linear issue state, labels, or comment.
    pub async fn push_update(
        &self,
        gate: &dyn Gate,
        issue_id: &str,
        state_id: Option<&str>,
        label_ids: Option<&[String]>,
        comment_body: Option<&str>,
    ) -> Result<()> {
        if issue_id.trim().is_empty() || issue_id.len() > 128 {
            return Err(Failure::Configuration);
        }
        if state_id.is_some() || label_ids.is_some() {
            let mut input = serde_json::Map::new();
            if let Some(st) = state_id {
                input.insert("stateId".into(), serde_json::Value::String(st.to_owned()));
            }
            if let Some(labels) = label_ids {
                input.insert("labelIds".into(), serde_json::json!(labels));
            }
            let payload = serde_json::json!({
                "query": "mutation UpdateIssue($id: String!, $input: IssueUpdateInput!) { issueUpdate(id: $id, input: $input) { success } }",
                "variables": { "id": issue_id, "input": input }
            });
            let resp = GraphQl.send(self, gate, payload.to_string().into_bytes()).await?;
            let body: serde_json::Value = serde_json::from_slice(&resp).map_err(|_| Failure::Invalid)?;
            if body.pointer("/data/issueUpdate/success").and_then(|v| v.as_bool()) != Some(true) {
                return Err(Failure::Invalid);
            }
        }
        if let Some(comment) = comment_body {
            if comment.trim().is_empty() || comment.len() > 65_536 {
                return Err(Failure::Configuration);
            }
            let payload = serde_json::json!({
                "query": "mutation AddComment($input: CommentCreateInput!) { commentCreate(input: $input) { success } }",
                "variables": { "input": { "issueId": issue_id, "body": comment } }
            });
            let resp = GraphQl.send(self, gate, payload.to_string().into_bytes()).await?;
            let body: serde_json::Value = serde_json::from_slice(&resp).map_err(|_| Failure::Invalid)?;
            if body.pointer("/data/commentCreate/success").and_then(|v| v.as_bool()) != Some(true) {
                return Err(Failure::Invalid);
            }
        }
        Ok(())
    }

    async fn acquire(&self, gate: &dyn Gate, transport: &dyn Transport) -> Result<Page> {
        let mut budget = Budget::default();
        let first = self.inventory(gate, transport, &mut budget).await?;
        let second = self.inventory(gate, transport, &mut budget).await?;
        if !gate.allowed().await {
            return Err(Failure::Denied);
        }
        if first != second {
            return Err(Failure::Inconsistent);
        }
        let secret = self.key.to_str().map_err(|_| Failure::Configuration)?;
        if second
            .nodes
            .iter()
            .flat_map(|n| n.fields.values())
            .any(|field| matches!(field, integration_sync::Field::Text(s) if s.contains(secret)))
        {
            return Err(Failure::Invalid);
        }
        Ok(second)
    }

    async fn inventory(&self, gate: &dyn Gate, transport: &dyn Transport, budget: &mut Budget) -> Result<Page> {
        let mut inventory = Inventory::default();
        for &id in &self.teams {
            let mut seen = BTreeSet::new();
            let mut cursor = None;
            let mut metadata: Option<Team> = None;
            let mut issues = vec![];
            loop {
                let Data { viewer, mut team } = budget.query(self, gate, transport, id, cursor.as_deref()).await?;
                if !viewer.active
                    || viewer.guest
                    || viewer.id != self.viewer
                    || viewer.organization.id != self.workspace
                    || team.id != id
                    || team.organization.id != self.workspace
                    || team.visibility != "public"
                    || team.archived_at.is_some()
                    || team.retired_at.is_some()
                    || team.viewer_membership.user.id != self.viewer
                    || team.viewer_membership.archived_at.is_some()
                {
                    return Err(Failure::Denied);
                }
                let page = team.issues.take();
                if metadata.as_ref().is_some_and(|old| old != &team) {
                    return Err(Failure::Inconsistent);
                }
                cursor = page.cursor(8)?.map(str::to_owned);
                if cursor.as_ref().is_some_and(|c| !seen.insert(c.clone()))
                    || (page.nodes.is_empty() && !issues.is_empty())
                {
                    return Err(Failure::Inconsistent);
                }
                let more = page.more();
                issues.extend(page.nodes);
                if issues.len() > team.issue_count || more != (issues.len() < team.issue_count) {
                    return Err(Failure::Inconsistent);
                }
                if !more {
                    inventory.team(self, &team, &issues)?;
                    break;
                }
                metadata = Some(team);
            }
        }
        inventory.finish()
    }
}

#[cfg(test)]
mod tests;
