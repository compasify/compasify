use std::collections::HashSet;

use laravel::auth::Authorizable;
use laravel::broadcast;
use laravel::db;
use serde_json::{Value, json};

use crate::events::IssueUpdated;
use crate::models::{
    DevIntegration, DevLinkKind, Issue, IssueKeyRedirect, IssuePolicy, OrgRole, OrganizationMember, Project, Status,
    StatusCategory, User,
};
use crate::services::workflow_engine::{TransitionInput, WorkflowEngine};

use super::enterprise_integrations::upsert_issue_dev_link;

pub use compasify_core::support::webhook_signatures::{verify_github_signature, verify_gitlab_token};

pub fn extract_issue_keys(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut keys = Vec::new();
    let mut seen = HashSet::new();
    let mut i = 0;

    while i < len {
        // Must start at a non-alphanumeric boundary (or start of string)
        if !bytes[i].is_ascii_uppercase() {
            i += 1;
            continue;
        }
        if i > 0 && bytes[i - 1].is_ascii_alphanumeric() {
            i += 1;
            continue;
        }

        let start = i;
        let mut j = i + 1;
        while j < len && (bytes[j].is_ascii_uppercase() || bytes[j].is_ascii_digit()) {
            j += 1;
        }

        // Key prefix must be at least 2 chars (e.g. KAN-1)
        if j - start >= 2 && j < len && bytes[j] == b'-' {
            let num_start = j + 1;
            let mut k = num_start;
            while k < len && bytes[k].is_ascii_digit() {
                k += 1;
            }
            if k > num_start && (k == len || !bytes[k].is_ascii_alphanumeric()) {
                let candidate = &text[start..k];
                if seen.insert(candidate.to_owned()) {
                    keys.push(candidate.to_owned());
                }
                i = k;
                continue;
            }
        }
        i += 1;
    }

    keys
}

#[derive(Debug, Default)]
pub struct WebhookProcessSummary {
    pub links_upserted: usize,
    pub smart_transitions: usize,
    pub failed_transitions: usize,
    pub matched_issue_keys: Vec<String>,
}

struct ParsedDevEvent {
    kind: DevLinkKind,
    external_id: String,
    title: String,
    url: String,
    repo_name: String,
    branch_name: Option<String>,
    status: String,
    author_name: Option<String>,
    author_email: Option<String>,
    metadata: Value,
    search_texts: Vec<String>,
    smart_target: Option<SmartTransitionTarget>,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum SmartTransitionTarget {
    InProgress,
    InReview,
    Done,
}

pub async fn process_github_webhook(
    integration: &DevIntegration,
    event_name: &str,
    payload: &Value,
) -> laravel::Result<WebhookProcessSummary> {
    let repo_name = payload
        .pointer("/repository/full_name")
        .and_then(Value::as_str)
        .or_else(|| payload.pointer("/repository/name").and_then(Value::as_str))
        .unwrap_or("unknown/repo")
        .to_owned();

    if !matches_repo_filter(integration.repo_filter.as_deref(), &repo_name) {
        return Ok(WebhookProcessSummary::default());
    }

    let mut events = Vec::new();
    match event_name {
        "push" => {
            let git_ref = payload.get("ref").and_then(Value::as_str).unwrap_or("");
            let branch = git_ref.strip_prefix("refs/heads/").unwrap_or(git_ref).to_owned();
            let repo_url = payload
                .pointer("/repository/html_url")
                .and_then(Value::as_str)
                .unwrap_or("");
            let pusher = payload
                .pointer("/pusher/name")
                .and_then(Value::as_str)
                .map(str::to_owned);

            if !branch.is_empty() {
                events.push(ParsedDevEvent {
                    kind: DevLinkKind::Branch,
                    external_id: format!("branch:{repo_name}:{branch}"),
                    title: branch.clone(),
                    url: format!("{repo_url}/tree/{branch}"),
                    repo_name: repo_name.clone(),
                    branch_name: Some(branch.clone()),
                    status: if payload.get("deleted").and_then(Value::as_bool) == Some(true) {
                        "deleted".to_owned()
                    } else {
                        "active".to_owned()
                    },
                    author_name: pusher.clone(),
                    author_email: payload
                        .pointer("/pusher/email")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    metadata: json!({ "ref": git_ref }),
                    search_texts: vec![branch.clone()],
                    smart_target: None,
                });
            }

            if let Some(commits) = payload.get("commits").and_then(Value::as_array) {
                for c in commits {
                    let sha = c.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
                    let msg = c.get("message").and_then(Value::as_str).unwrap_or("").to_owned();
                    let url = c
                        .get("url")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("{repo_url}/commit/{sha}"));
                    let author_name = c
                        .pointer("/author/name")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                        .or_else(|| pusher.clone());
                    let author_email = c.pointer("/author/email").and_then(Value::as_str).map(str::to_owned);

                    if !sha.is_empty() {
                        let first_line = msg.lines().next().unwrap_or(&msg).to_owned();
                        events.push(ParsedDevEvent {
                            kind: DevLinkKind::Commit,
                            external_id: sha.clone(),
                            title: first_line,
                            url,
                            repo_name: repo_name.clone(),
                            branch_name: if branch.is_empty() { None } else { Some(branch.clone()) },
                            status: "committed".to_owned(),
                            author_name,
                            author_email,
                            metadata: json!({ "sha": sha, "message": msg }),
                            search_texts: vec![msg.clone()],
                            smart_target: detect_commit_smart_transition(&msg),
                        });
                    }
                }
            }
        }
        "create" => {
            if payload.get("ref_type").and_then(Value::as_str) == Some("branch") {
                let branch = payload.get("ref").and_then(Value::as_str).unwrap_or("").to_owned();
                let repo_url = payload
                    .pointer("/repository/html_url")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if !branch.is_empty() {
                    events.push(ParsedDevEvent {
                        kind: DevLinkKind::Branch,
                        external_id: format!("branch:{repo_name}:{branch}"),
                        title: branch.clone(),
                        url: format!("{repo_url}/tree/{branch}"),
                        repo_name: repo_name.clone(),
                        branch_name: Some(branch.clone()),
                        status: "active".to_owned(),
                        author_name: payload
                            .pointer("/sender/login")
                            .and_then(Value::as_str)
                            .map(str::to_owned),
                        author_email: None,
                        metadata: json!({ "ref_type": "branch" }),
                        search_texts: vec![branch],
                        smart_target: Some(SmartTransitionTarget::InProgress),
                    });
                }
            }
        }
        "pull_request" => {
            if let Some(pr) = payload.get("pull_request") {
                let action = payload.get("action").and_then(Value::as_str).unwrap_or("");
                let number = pr.get("number").and_then(Value::as_u64).unwrap_or(0);
                let title = pr.get("title").and_then(Value::as_str).unwrap_or("").to_owned();
                let body = pr.get("body").and_then(Value::as_str).unwrap_or("").to_owned();
                let url = pr.get("html_url").and_then(Value::as_str).unwrap_or("").to_owned();
                let branch = pr.pointer("/head/ref").and_then(Value::as_str).map(str::to_owned);
                let merged = pr.get("merged").and_then(Value::as_bool).unwrap_or(false);
                let state = pr.get("state").and_then(Value::as_str).unwrap_or("open");
                let status = if merged { "merged".to_owned() } else { state.to_owned() };
                let smart_target = if merged || (action == "closed" && merged) {
                    Some(SmartTransitionTarget::Done)
                } else if matches!(action, "opened" | "reopened" | "ready_for_review") {
                    Some(SmartTransitionTarget::InReview)
                } else {
                    None
                };

                let mut search_texts = vec![title.clone(), body];
                if let Some(ref b) = branch {
                    search_texts.push(b.clone());
                }

                events.push(ParsedDevEvent {
                    kind: DevLinkKind::PullRequest,
                    external_id: format!("pr:{repo_name}#{number}"),
                    title: format!("#{number} {title}"),
                    url,
                    repo_name: repo_name.clone(),
                    branch_name: branch,
                    status,
                    author_name: pr.pointer("/user/login").and_then(Value::as_str).map(str::to_owned),
                    author_email: None,
                    metadata: json!({ "number": number, "action": action, "merged": merged }),
                    search_texts,
                    smart_target,
                });
            }
        }
        "check_run" | "workflow_run" | "status" => {
            let mut attempt = None;
            let (ext_id, title, url, status, branch, sha) = if event_name == "check_run" {
                let cr = payload.get("check_run").unwrap_or(payload);
                let id = cr.get("id").and_then(Value::as_u64).unwrap_or(0);
                if id == 0 {
                    return Ok(WebhookProcessSummary::default());
                }
                let name = cr.get("name").and_then(Value::as_str).unwrap_or("CI Check").to_owned();
                let url = cr.get("html_url").and_then(Value::as_str).unwrap_or("").to_owned();
                let conclusion = cr.get("conclusion").and_then(Value::as_str);
                let st = conclusion
                    .or_else(|| cr.get("status").and_then(Value::as_str))
                    .unwrap_or("queued")
                    .to_owned();
                let branch = cr
                    .pointer("/check_suite/head_branch")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                let sha = cr.pointer("/head_sha").and_then(Value::as_str).unwrap_or("").to_owned();
                (format!("check:{id}"), name, url, st, branch, sha)
            } else if event_name == "workflow_run" {
                let wr = payload.get("workflow_run").unwrap_or(payload);
                let id = wr.get("id").and_then(Value::as_u64).unwrap_or(0);
                if id == 0 {
                    return Ok(WebhookProcessSummary::default());
                }
                let name = wr.get("name").and_then(Value::as_str).unwrap_or("Workflow").to_owned();
                let url = wr.get("html_url").and_then(Value::as_str).unwrap_or("").to_owned();
                let conclusion = wr.get("conclusion").and_then(Value::as_str);
                let raw_status = conclusion
                    .or_else(|| wr.get("status").and_then(Value::as_str))
                    .unwrap_or("queued");
                attempt = payload
                    .pointer("/repository/full_name")
                    .and_then(Value::as_str)
                    .filter(|repo| !repo.is_empty())
                    .and_then(|_| wr.get("run_attempt"))
                    .and_then(Value::as_i64)
                    .filter(|attempt| *attempt > 0);
                let st = raw_status.to_owned();
                let branch = wr.get("head_branch").and_then(Value::as_str).map(str::to_owned);
                let sha = wr.get("head_sha").and_then(Value::as_str).unwrap_or("").to_owned();
                (format!("workflow:{id}"), name, url, st, branch, sha)
            } else {
                let context = payload
                    .get("context")
                    .and_then(Value::as_str)
                    .unwrap_or("CI Status")
                    .to_owned();
                let url = payload
                    .get("target_url")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let st = payload
                    .get("state")
                    .and_then(Value::as_str)
                    .unwrap_or("pending")
                    .to_owned();
                let sha = payload.get("sha").and_then(Value::as_str).unwrap_or("").to_owned();
                let branch = payload
                    .pointer("/branches/0/name")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                (
                    format!("status:{repo_name}:{context}:{sha}"),
                    context,
                    url,
                    st,
                    branch,
                    sha,
                )
            };

            let mut search_texts = vec![title.clone()];
            if let Some(ref b) = branch {
                search_texts.push(b.clone());
            }
            if let Some(desc) = payload.get("description").and_then(Value::as_str) {
                search_texts.push(desc.to_owned());
            }
            for path in [
                "/check_run/output/title",
                "/commit/commit/message",
                "/workflow_run/head_commit/message",
                "/workflow_run/display_title",
            ] {
                if let Some(text) = payload.pointer(path).and_then(Value::as_str) {
                    search_texts.push(text.to_owned());
                }
            }

            events.push(ParsedDevEvent {
                kind: DevLinkKind::CiRun,
                external_id: ext_id,
                title,
                url,
                repo_name: repo_name.clone(),
                branch_name: branch,
                status,
                author_name: payload
                    .pointer("/sender/login")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                author_email: None,
                metadata: json!({ "sha": sha, "event": event_name, "run_attempt": attempt }),
                search_texts,
                smart_target: None,
            });
        }
        _ => {}
    }

    apply_parsed_events(integration, events).await
}

pub async fn process_gitlab_webhook(
    integration: &DevIntegration,
    event_name: &str,
    payload: &Value,
) -> laravel::Result<WebhookProcessSummary> {
    let repo_name = payload
        .pointer("/project/path_with_namespace")
        .and_then(Value::as_str)
        .or_else(|| payload.pointer("/project/name").and_then(Value::as_str))
        .unwrap_or("unknown/repo")
        .to_owned();

    if !matches_repo_filter(integration.repo_filter.as_deref(), &repo_name) {
        return Ok(WebhookProcessSummary::default());
    }

    let object_kind = payload.get("object_kind").and_then(Value::as_str).unwrap_or("");

    let mut events = Vec::new();
    if event_name.eq_ignore_ascii_case("Push Hook") || object_kind == "push" {
        let git_ref = payload.get("ref").and_then(Value::as_str).unwrap_or("");
        let branch = git_ref.strip_prefix("refs/heads/").unwrap_or(git_ref).to_owned();
        let repo_url = payload
            .pointer("/project/web_url")
            .and_then(Value::as_str)
            .unwrap_or("");
        let user_name = payload.get("user_name").and_then(Value::as_str).map(str::to_owned);
        let user_email = payload.get("user_email").and_then(Value::as_str).map(str::to_owned);

        if !branch.is_empty() {
            events.push(ParsedDevEvent {
                kind: DevLinkKind::Branch,
                external_id: format!("branch:{repo_name}:{branch}"),
                title: branch.clone(),
                url: format!("{repo_url}/-/tree/{branch}"),
                repo_name: repo_name.clone(),
                branch_name: Some(branch.clone()),
                status: "active".to_owned(),
                author_name: user_name.clone(),
                author_email: user_email.clone(),
                metadata: json!({ "ref": git_ref }),
                search_texts: vec![branch.clone()],
                smart_target: None,
            });
        }

        if let Some(commits) = payload.get("commits").and_then(Value::as_array) {
            for c in commits {
                let sha = c.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
                let msg = c.get("message").and_then(Value::as_str).unwrap_or("").to_owned();
                let url = c
                    .get("url")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("{repo_url}/-/commit/{sha}"));
                let author_name = c
                    .pointer("/author/name")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .or_else(|| user_name.clone());
                let author_email = c
                    .pointer("/author/email")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .or_else(|| user_email.clone());

                if !sha.is_empty() {
                    let first_line = msg.lines().next().unwrap_or(&msg).to_owned();
                    events.push(ParsedDevEvent {
                        kind: DevLinkKind::Commit,
                        external_id: sha.clone(),
                        title: first_line,
                        url,
                        repo_name: repo_name.clone(),
                        branch_name: if branch.is_empty() { None } else { Some(branch.clone()) },
                        status: "committed".to_owned(),
                        author_name,
                        author_email,
                        metadata: json!({ "sha": sha, "message": msg }),
                        search_texts: vec![msg.clone()],
                        smart_target: detect_commit_smart_transition(&msg),
                    });
                }
            }
        }
    } else if event_name.eq_ignore_ascii_case("Merge Request Hook") || object_kind == "merge_request" {
        if let Some(attrs) = payload.get("object_attributes") {
            let iid = attrs.get("iid").and_then(Value::as_u64).unwrap_or(0);
            let title = attrs.get("title").and_then(Value::as_str).unwrap_or("").to_owned();
            let desc = attrs
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let url = attrs.get("url").and_then(Value::as_str).unwrap_or("").to_owned();
            let branch = attrs.get("source_branch").and_then(Value::as_str).map(str::to_owned);
            let action = attrs.get("action").and_then(Value::as_str).unwrap_or("");
            let state = attrs.get("state").and_then(Value::as_str).unwrap_or("opened");
            let status = if state == "merged" || action == "merge" {
                "merged".to_owned()
            } else {
                state.to_owned()
            };
            let smart_target = if status == "merged" {
                Some(SmartTransitionTarget::Done)
            } else if matches!(action, "open" | "reopen") || status == "opened" {
                Some(SmartTransitionTarget::InReview)
            } else {
                None
            };

            let mut search_texts = vec![title.clone(), desc];
            if let Some(ref b) = branch {
                search_texts.push(b.clone());
            }

            events.push(ParsedDevEvent {
                kind: DevLinkKind::PullRequest,
                external_id: format!("mr:{repo_name}!{iid}"),
                title: format!("!{iid} {title}"),
                url,
                repo_name: repo_name.clone(),
                branch_name: branch,
                status,
                author_name: payload.pointer("/user/name").and_then(Value::as_str).map(str::to_owned),
                author_email: payload
                    .pointer("/user/email")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                metadata: json!({ "iid": iid, "action": action, "state": state }),
                search_texts,
                smart_target,
            });
        }
    } else if (event_name.eq_ignore_ascii_case("Pipeline Hook") || object_kind == "pipeline")
        && let Some(attrs) = payload.get("object_attributes")
    {
        let pid = attrs.get("id").and_then(Value::as_u64).unwrap_or(0);
        if pid == 0 {
            return Ok(WebhookProcessSummary::default());
        }
        let branch = attrs.get("ref").and_then(Value::as_str).map(str::to_owned);
        let st = attrs
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("running")
            .to_owned();
        let repo_url = payload
            .pointer("/project/web_url")
            .and_then(Value::as_str)
            .unwrap_or("");
        let commit_msg = payload
            .pointer("/commit/message")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let mut search_texts = vec![commit_msg];
        if let Some(ref b) = branch {
            search_texts.push(b.clone());
        }
        events.push(ParsedDevEvent {
            kind: DevLinkKind::CiRun,
            external_id: format!("pipeline:{pid}"),
            title: format!("Pipeline #{pid}"),
            url: format!("{repo_url}/-/pipelines/{pid}"),
            repo_name,
            branch_name: branch,
            status: st,
            author_name: payload.pointer("/user/name").and_then(Value::as_str).map(str::to_owned),
            author_email: None,
            metadata: json!({ "pipeline_id": pid, "sha": attrs.get("sha").and_then(Value::as_str) }),
            search_texts,
            smart_target: None,
        });
    }

    apply_parsed_events(integration, events).await
}

fn matches_repo_filter(filter: Option<&str>, repo_name: &str) -> bool {
    let Some(raw) = filter.map(str::trim).filter(|s| !s.is_empty()) else {
        return true;
    };
    if raw == "*" {
        return true;
    }
    if let Some(prefix) = raw.strip_suffix('*') {
        return repo_name.starts_with(prefix);
    }
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .any(|part| part.eq_ignore_ascii_case(repo_name) || repo_name.contains(part))
}

fn detect_commit_smart_transition(msg: &str) -> Option<SmartTransitionTarget> {
    let lower = msg.to_ascii_lowercase();
    if lower.contains("#done") || lower.contains("closes ") || lower.contains("fixes ") || lower.contains("resolves ") {
        return Some(SmartTransitionTarget::Done);
    }
    if lower.contains("#in-review") || lower.contains("#review") {
        return Some(SmartTransitionTarget::InReview);
    }
    if lower.contains("#in-progress") || lower.contains("#wip") {
        return Some(SmartTransitionTarget::InProgress);
    }
    None
}

async fn apply_parsed_events(
    integration: &DevIntegration,
    events: Vec<ParsedDevEvent>,
) -> laravel::Result<WebhookProcessSummary> {
    let mut summary = WebhookProcessSummary::default();
    let mut touched_issues: HashSet<u64> = HashSet::new();
    let mut seen_keys: HashSet<String> = HashSet::new();
    for ev in events {
        let mut keys = Vec::new();
        for text in &ev.search_texts {
            for k in extract_issue_keys(text) {
                if !keys.contains(&k) {
                    keys.push(k);
                }
            }
        }
        if (keys.is_empty() || ev.kind == DevLinkKind::PullRequest)
            && matches!(ev.kind, DevLinkKind::Branch | DevLinkKind::PullRequest)
            && let Some(branch) = ev.branch_name.as_deref()
        {
            for k in integration_gitlab::extract_branch_issue_keys(branch) {
                if !keys.contains(&k) {
                    keys.push(k);
                }
            }
        }
        if ev.kind == DevLinkKind::CiRun {
            if let Some(issue) = record_ci_run(integration, &ev, &keys).await? {
                summary.links_upserted += 1;
                touched_issues.insert(issue.id);
                if seen_keys.insert(issue.key.clone()) {
                    summary.matched_issue_keys.push(issue.key);
                }
            }
            continue;
        }
        let mut metadata = ev.metadata;
        if ev.kind == DevLinkKind::Commit {
            let contradictory_branch = ev
                .branch_name
                .as_deref()
                .is_some_and(|branch| extract_issue_keys(branch).iter().any(|key| !keys.contains(key)));
            metadata["association_ambiguous"] = json!(keys.len() > 1 || contradictory_branch);
        }

        for key in keys {
            let Some(issue) = resolve_issue_by_key(integration.organization_id, &key).await? else {
                continue;
            };
            if seen_keys.insert(issue.key.clone()) {
                summary.matched_issue_keys.push(issue.key.clone());
            }

            upsert_issue_dev_link(
                issue.id,
                integration.id,
                ev.kind,
                &ev.external_id,
                &ev.title,
                &ev.url,
                &ev.repo_name,
                ev.branch_name.as_deref(),
                &ev.status,
                ev.author_name.as_deref(),
                metadata.clone(),
            )
            .await?;

            summary.links_upserted += 1;
            touched_issues.insert(issue.id);

            if integration.smart_transitions_enabled
                && let Some(target) = ev.smart_target
            {
                match try_smart_transition(integration.organization_id, &issue, target, ev.author_email.as_deref())
                    .await?
                {
                    SmartOutcome::Applied => summary.smart_transitions += 1,
                    SmartOutcome::Failed => summary.failed_transitions += 1,
                    SmartOutcome::Skipped => (),
                }
            }
        }
    }

    announce_dev_links(touched_issues).await?;
    Ok(summary)
}

/// Refreshes the development panel of everyone who has one of these issues open.
pub(super) async fn announce_dev_links(issue_ids: impl IntoIterator<Item = u64>) -> laravel::Result<()> {
    for iid in issue_ids {
        if let Some(issue) = Issue::find(iid).await? {
            let _ = broadcast::event(IssueUpdated {
                issue_id: issue.id,
                organization_id: issue.organization_id,
                project_id: issue.project_id,
                issue_key: issue.key,
                actor_id: issue.reporter_id,
                updated_fields: vec!["dev_links".to_owned()],
                description_version: issue.description_version,
                assignee_changed: false,
                mentioned_user_ids: Vec::new(),
                mentioned_team_ids: Vec::new(),
                automation_depth: 1,
            })
            .await;
        }
    }
    Ok(())
}

async fn record_ci_run(
    integration: &DevIntegration,
    event: &ParsedDevEvent,
    keys: &[String],
) -> laravel::Result<Option<Issue>> {
    let issue = match keys {
        [key] => resolve_issue_by_key(integration.organization_id, key).await?,
        _ => None,
    }
    .filter(|issue| !issue.is_deleted() && issue.archived_at.is_none());
    let sha = event.metadata["sha"].as_str().filter(|sha| !sha.is_empty());
    let integration_id = integration.id as i64;
    let issue_id = issue.as_ref().map(|issue| issue.id as i64);
    let external_id = &event.external_id;
    let repo = &event.repo_name;
    let quarantined =
        (!keys.is_empty() && issue_id.is_none()) || sha.is_none() || !repo.contains('/') || repo == "unknown/repo";
    let organization_id = integration.organization_id as i64;
    let attempt = event.metadata["run_attempt"].as_i64();
    let status = integration_gitlab::ci_alerts::normalize_ci_attempt_status(&event.status);

    // Older attempt-less rows may still contain raw provider status names.
    db::transaction(async |tx| {
        let row = db::query!(
            tx,
            "INSERT INTO dev_ci_run_associations
                (dev_integration_id, external_id, repo_name, commit_sha, first_issue_id, is_quarantined,
                 ci_attempt, ci_status, is_verified)
             VALUES ({integration_id}, {external_id}, {repo}::varchar, {sha}::varchar, {issue_id}::bigint,
                {quarantined} OR EXISTS (
                    SELECT 1 FROM dev_commit_associations
                    WHERE organization_id = {organization_id} AND repo_name = {repo}::varchar AND commit_sha = {sha}::varchar
                      AND (is_ambiguous OR ({issue_id}::bigint IS NOT NULL AND first_issue_id <> {issue_id}))
                ), {attempt}, {status}, NOT {quarantined} AND EXISTS (
                    SELECT 1 FROM dev_commit_associations
                    WHERE organization_id = {organization_id} AND repo_name = {repo}::varchar AND commit_sha = {sha}::varchar
                      AND first_issue_id = {issue_id} AND NOT is_ambiguous
                ))
             ON CONFLICT (dev_integration_id, external_id) DO UPDATE SET
                 first_issue_id = COALESCE(dev_ci_run_associations.first_issue_id, EXCLUDED.first_issue_id),
                 is_quarantined = dev_ci_run_associations.is_quarantined OR EXCLUDED.is_quarantined
                    OR dev_ci_run_associations.repo_name <> EXCLUDED.repo_name
                    OR dev_ci_run_associations.commit_sha IS DISTINCT FROM EXCLUDED.commit_sha
                    OR COALESCE(dev_ci_run_associations.first_issue_id <> EXCLUDED.first_issue_id, false)
                    OR (dev_ci_run_associations.first_issue_id IS NOT NULL AND NOT EXISTS (
                        SELECT 1 FROM issues WHERE id = dev_ci_run_associations.first_issue_id
                            AND organization_id = {organization_id} AND deleted_at IS NULL AND archived_at IS NULL)),
                 ci_attempt = GREATEST(dev_ci_run_associations.ci_attempt, EXCLUDED.ci_attempt),
                 ci_status = CASE WHEN dev_ci_run_associations.ci_attempt IS NOT DISTINCT FROM EXCLUDED.ci_attempt
                     THEN merge_dev_ci_status(
                         CASE
                           WHEN lower(trim(dev_ci_run_associations.ci_status)) IN ('succeeded', 'passed') THEN 'success'
                           WHEN lower(trim(dev_ci_run_associations.ci_status)) IN ('failure', 'error', 'unstable', 'timed_out') THEN 'failed'
                           WHEN lower(trim(dev_ci_run_associations.ci_status)) IN ('cancelled', 'aborted') THEN 'canceled'
                           WHEN lower(trim(dev_ci_run_associations.ci_status)) IN ('in_progress', 'started') THEN 'running'
                           WHEN lower(trim(dev_ci_run_associations.ci_status)) IN ('queued', 'created', 'waiting_for_resource', 'manual') THEN 'pending'
                           ELSE lower(trim(dev_ci_run_associations.ci_status))
                         END, EXCLUDED.ci_status)
                     ELSE EXCLUDED.ci_status END,
                 is_verified = EXCLUDED.is_verified OR (dev_ci_run_associations.is_verified
                     AND dev_ci_run_associations.ci_attempt = EXCLUDED.ci_attempt) IS TRUE
             WHERE EXCLUDED.is_quarantined OR dev_ci_run_associations.is_quarantined
                OR dev_ci_run_associations.repo_name <> EXCLUDED.repo_name
                OR dev_ci_run_associations.commit_sha IS DISTINCT FROM EXCLUDED.commit_sha
                OR COALESCE(dev_ci_run_associations.first_issue_id <> EXCLUDED.first_issue_id, false)
                OR (dev_ci_run_associations.ci_attempt IS NULL AND EXCLUDED.ci_attempt = 1 AND EXCLUDED.is_verified)
                OR dev_ci_run_associations.ci_attempt <= EXCLUDED.ci_attempt
                OR (dev_ci_run_associations.ci_attempt IS NULL AND EXCLUDED.ci_attempt IS NULL
                    AND (EXCLUDED.first_issue_id IS NOT NULL OR NOT dev_ci_run_associations.is_verified))
             RETURNING CASE WHEN is_verified AND NOT is_quarantined THEN first_issue_id END AS verified_issue_id, ci_status"
        )
        .insert_returning()
        .await?;
        if let Some(row) = row {
            let verified_id: Option<i64> = row.try_get("verified_issue_id")?;
            let merged_status: String = row.try_get("ci_status")?;
            if verified_id.is_some() && let Some(issue) = issue {
                upsert_issue_dev_link(
                    issue.id,
                    integration.id,
                    DevLinkKind::CiRun,
                    external_id,
                    &event.title,
                    &event.url,
                    repo,
                    event.branch_name.as_deref(),
                    &merged_status,
                    event.author_name.as_deref(),
                    event.metadata.clone(),
                )
                .await?;
                return Ok(Some(issue));
            }
            if let Some(verified_id) = verified_id {
                db::query!(
                    tx,
                    "UPDATE issue_dev_links SET status = {merged_status}
                     WHERE dev_integration_id = {integration_id} AND kind = 'ci_run' AND external_id = {external_id}
                       AND issue_id = {verified_id} AND repo_name = {repo} AND metadata->>'sha' = {sha}::text
                       AND EXISTS (SELECT 1 FROM dev_commit_associations
                           WHERE organization_id = {organization_id} AND repo_name = {repo} AND commit_sha = {sha}::text
                             AND first_issue_id = {verified_id} AND NOT is_ambiguous)"
                )
                .update()
                .await?;
            }
        }
        Ok(None)
    })
    .await
}

pub(super) async fn resolve_issue_by_key(org_id: u64, key: &str) -> laravel::Result<Option<Issue>> {
    if let Some(issue) = Issue::first_where(Issue::organization_id.eq(org_id) & Issue::key.eq(key)).await? {
        return Ok(Some(issue));
    }

    if let Some(redir) =
        IssueKeyRedirect::first_where(IssueKeyRedirect::organization_id.eq(org_id) & IssueKeyRedirect::old_key.eq(key))
            .await?
    {
        return Issue::find(redir.issue_id).await;
    }

    Ok(None)
}

pub(super) enum SmartOutcome {
    Applied,
    Failed,
    Skipped,
}

async fn try_smart_transition(
    org_id: u64,
    issue: &Issue,
    target: SmartTransitionTarget,
    author_email: Option<&str>,
) -> laravel::Result<SmartOutcome> {
    let Some(actor) = resolve_smart_transition_actor(org_id, issue, author_email).await? else {
        return Ok(SmartOutcome::Skipped);
    };
    transition_as(org_id, issue, target, &actor).await
}

fn has_target_name(status: &Status, target: SmartTransitionTarget) -> bool {
    let names: &[&str] = match target {
        SmartTransitionTarget::InReview => &["in review", "in-review", "review", "code review", "đang duyệt"],
        SmartTransitionTarget::InProgress => &["in progress", "in-progress", "đang làm", "đang thực hiện"],
        SmartTransitionTarget::Done => &["done", "closed", "resolved", "hoàn thành", "đã xong", "đã đóng"],
    };
    let name = status.name.trim().to_lowercase();
    names.iter().any(|known| status.slug == *known || name == *known)
}

/// A merge never means the work was cancelled, even though such statuses share the Done category.
fn is_abandoned(status: &Status) -> bool {
    let name = status.name.to_lowercase();
    [
        "cancel",
        "reject",
        "won't",
        "wont",
        "duplicate",
        "invalid",
        "hủy",
        "huỷ",
        "từ chối",
        "trùng",
    ]
    .iter()
    .any(|word| name.contains(word))
}

/// Prefers a status the issue can reach in its own workflow over a same-named status elsewhere in the organization.
async fn smart_target_status(
    org_id: u64,
    issue: &Issue,
    target: SmartTransitionTarget,
    actor: &User,
) -> laravel::Result<Option<Status>> {
    let reachable: Vec<Status> = match Project::find(issue.project_id).await? {
        Some(project) => WorkflowEngine::available_transitions(actor, &project, issue)
            .await?
            .into_iter()
            .filter(|transition| transition.allowed)
            .map(|transition| transition.to_status)
            .collect(),
        None => Vec::new(),
    };
    let all = Status::query()
        .filter(Status::organization_id.eq(org_id))
        .order_by(Status::id)
        .get()
        .await?;
    let category = match target {
        SmartTransitionTarget::InReview | SmartTransitionTarget::InProgress => StatusCategory::InProgress,
        SmartTransitionTarget::Done => StatusCategory::Done,
    };
    let in_category = |status: &&Status| status.category == category && !is_abandoned(status);
    Ok(reachable
        .iter()
        .find(|status| has_target_name(status, target))
        .or_else(|| all.iter().find(|status| has_target_name(status, target)))
        .or_else(|| reachable.iter().find(in_category))
        .or_else(|| all.iter().find(in_category))
        .cloned())
}

/// Moves an issue when its merge request opens or merges. `actor` is the linked member when known; otherwise the
/// project's opt-in stands and an administrator allowed to transition the issue performs it.
pub(super) async fn transition_for_merge_request(
    issue: &Issue,
    target: SmartTransitionTarget,
    actor: Option<&User>,
) -> laravel::Result<SmartOutcome> {
    let current = Status::find(issue.status_id).await?;
    if current
        .as_ref()
        .is_some_and(|status| status.category == StatusCategory::Done)
    {
        return Ok(SmartOutcome::Skipped);
    }
    let actor = match actor {
        Some(actor) if actor.can(IssuePolicy::transition, issue).await? => actor.clone(),
        Some(_) => return Ok(SmartOutcome::Skipped),
        None => match resolve_smart_transition_actor(issue.organization_id, issue, None).await? {
            Some(actor) => actor,
            None => return Ok(SmartOutcome::Skipped),
        },
    };
    transition_as(issue.organization_id, issue, target, &actor).await
}

async fn transition_as(
    org_id: u64,
    issue: &Issue,
    target: SmartTransitionTarget,
    actor: &User,
) -> laravel::Result<SmartOutcome> {
    let Some(target_status) = smart_target_status(org_id, issue, target, actor).await? else {
        return Ok(SmartOutcome::Skipped);
    };
    if target_status.id == issue.status_id {
        return Ok(SmartOutcome::Skipped);
    }

    let res = WorkflowEngine::execute_internal_transition(
        issue.clone(),
        actor,
        TransitionInput {
            to_status_id: Some(target_status.id),
            ..Default::default()
        },
        1,
    )
    .await;

    Ok(if res.is_ok() {
        SmartOutcome::Applied
    } else {
        SmartOutcome::Failed
    })
}

async fn resolve_smart_transition_actor(
    org_id: u64,
    issue: &Issue,
    author_email: Option<&str>,
) -> laravel::Result<Option<User>> {
    if let Some(email) = author_email {
        let normalized = email.trim().to_ascii_lowercase();
        let Some(user) = User::first_where(User::email.eq(normalized)).await? else {
            return Ok(None);
        };
        let is_member = OrganizationMember::query()
            .filter(OrganizationMember::organization_id.eq(org_id) & OrganizationMember::user_id.eq(user.id))
            .exists()
            .await?;
        if !is_member || !user.can(IssuePolicy::transition, issue).await? {
            return Ok(None);
        }
        return Ok(Some(user));
    }

    if let Some(admin_member) = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org_id)
            & (OrganizationMember::role.eq(OrgRole::Owner) | OrganizationMember::role.eq(OrgRole::Admin)),
    )
    .await?
        && let Some(admin) = User::find(admin_member.user_id).await?
        && admin.can(IssuePolicy::transition, issue).await?
    {
        return Ok(Some(admin));
    }

    if let Some(reporter) = User::find(issue.reporter_id).await?
        && reporter.can(IssuePolicy::transition, issue).await?
    {
        return Ok(Some(reporter));
    }

    Ok(None)
}
