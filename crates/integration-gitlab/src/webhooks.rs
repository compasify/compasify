use std::collections::HashSet;

use integration_sdk::{ScmWebhookEvent, SdkError, SdkResult, constant_time_eq};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ci_alerts::normalize_ci_attempt_status;
use crate::smart_commits::{SmartCommitCommand, extract_branch_issue_keys, extract_issue_keys, parse_smart_commits};
use crate::types::GitLabPipelineJob;

/// Verifies the `X-Gitlab-Token` webhook secret header using constant-time comparison.
///
/// Fails closed if `expected_secret` is empty or `header_token` is missing.
pub fn verify_gitlab_token(expected_secret: &str, header_token: Option<&str>) -> bool {
    if expected_secret.is_empty() {
        return false;
    }
    let Some(token) = header_token else {
        return false;
    };
    constant_time_eq(expected_secret.as_bytes(), token.as_bytes())
}

/// Extracted commit details from a GitLab `Push Hook` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedGitLabCommit {
    pub sha: String,
    pub message: String,
    pub url: String,
    pub author_name: Option<String>,
    pub author_email: Option<String>,
    pub timestamp: Option<String>,
    pub issue_keys: Vec<String>,
    pub smart_commits: Vec<SmartCommitCommand>,
}

/// Typed event variants normalized from a GitLab webhook payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event_kind", rename_all = "snake_case")]
pub enum GitLabWebhookKind {
    Push {
        git_ref: String,
        branch: String,
        after_sha: String,
        commits: Vec<NormalizedGitLabCommit>,
        smart_commits: Vec<SmartCommitCommand>,
    },
    MergeRequest {
        id: u64,
        iid: u64,
        title: String,
        description: Option<String>,
        state: String,
        action: String,
        draft: bool,
        merge_status: String,
        has_conflicts: bool,
        source_branch: String,
        target_branch: String,
        web_url: String,
    },
    Pipeline {
        pipeline_id: u64,
        git_ref: String,
        sha: String,
        status: String,
        duration_secs: Option<i64>,
        web_url: String,
        jobs: Vec<GitLabPipelineJob>,
    },
    Deployment {
        deployment_id: u64,
        environment_name: String,
        status: String,
        git_ref: String,
        sha: String,
        deployable_url: Option<String>,
        occurred_at: Option<String>,
    },
    Issue {
        id: u64,
        iid: u64,
        title: String,
        description: Option<String>,
        state: String,
        action: String,
        labels: Vec<String>,
        web_url: String,
    },
    MergeRequestNote {
        note: String,
        iid: u64,
        title: String,
        state: String,
        draft: bool,
        source_branch: String,
        target_branch: String,
        web_url: String,
    },
    CommitNote {
        note: String,
        sha: String,
        message: String,
        author_name: Option<String>,
        web_url: String,
    },
    Other {
        object_kind: String,
    },
}

/// Normalized GitLab webhook event across push, merge request, pipeline, deployment, and issue hooks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NormalizedGitLabEvent {
    pub event_name: String,
    pub repo_path: String,
    pub repo_web_url: Option<String>,
    pub actor_name: Option<String>,
    pub actor_username: Option<String>,
    pub actor_email: Option<String>,
    pub issue_keys: Vec<String>,
    pub kind: GitLabWebhookKind,
    pub raw_payload: Value,
}

impl NormalizedGitLabEvent {
    /// Converts this GitLab-specific normalized event into the SDK-level [`ScmWebhookEvent`].
    pub fn to_scm_webhook_event(&self) -> ScmWebhookEvent {
        let (branch, commit_messages) = match &self.kind {
            GitLabWebhookKind::Push { branch, commits, .. } => (
                (!branch.is_empty()).then(|| branch.clone()),
                commits.iter().map(|c| c.message.clone()).collect(),
            ),
            GitLabWebhookKind::MergeRequest { source_branch, .. } => {
                ((!source_branch.is_empty()).then(|| source_branch.clone()), Vec::new())
            }
            GitLabWebhookKind::Pipeline { git_ref, .. } => ((!git_ref.is_empty()).then(|| git_ref.clone()), Vec::new()),
            GitLabWebhookKind::Deployment { git_ref, .. } => {
                ((!git_ref.is_empty()).then(|| git_ref.clone()), Vec::new())
            }
            GitLabWebhookKind::MergeRequestNote { source_branch, .. } => {
                ((!source_branch.is_empty()).then(|| source_branch.clone()), Vec::new())
            }
            GitLabWebhookKind::CommitNote { .. }
            | GitLabWebhookKind::Issue { .. }
            | GitLabWebhookKind::Other { .. } => (None, Vec::new()),
        };

        ScmWebhookEvent {
            event_type: self.event_name.clone(),
            repo: self.repo_path.clone(),
            actor: self.actor_username.clone().or_else(|| self.actor_name.clone()),
            branch,
            commit_messages,
            issue_keys: self.issue_keys.clone(),
            raw_payload: self.raw_payload.clone(),
        }
    }
}

/// Looks up a header value case-insensitively.
pub fn find_header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// Normalizes a GitLab webhook request (`X-Gitlab-Event` + JSON body) into a [`NormalizedGitLabEvent`].
pub fn normalize_gitlab_webhook(headers: &[(String, String)], body: &[u8]) -> SdkResult<NormalizedGitLabEvent> {
    let payload: Value = serde_json::from_slice(body)
        .map_err(|err| SdkError::InvalidConfig(format!("invalid GitLab webhook JSON payload: {err}")))?;

    let header_event = find_header(headers, "x-gitlab-event")
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let object_kind = payload
        .get("object_kind")
        .and_then(Value::as_str)
        .or_else(|| payload.get("event_name").and_then(Value::as_str))
        .unwrap_or("");

    let event_name = header_event.map(str::to_owned).unwrap_or_else(|| match object_kind {
        "push" => "Push Hook".to_owned(),
        "merge_request" => "Merge Request Hook".to_owned(),
        "pipeline" => "Pipeline Hook".to_owned(),
        "deployment" => "Deployment Hook".to_owned(),
        "issue" => "Issue Hook".to_owned(),
        "note" => "Note Hook".to_owned(),
        other if !other.is_empty() => other.to_owned(),
        _ => "unknown".to_owned(),
    });

    let repo_path = payload
        .pointer("/project/path_with_namespace")
        .and_then(Value::as_str)
        .or_else(|| payload.pointer("/project/name").and_then(Value::as_str))
        .or_else(|| payload.pointer("/repository/name").and_then(Value::as_str))
        .unwrap_or("unknown/repo")
        .to_owned();
    let repo_web_url = payload
        .pointer("/project/web_url")
        .and_then(Value::as_str)
        .map(str::to_owned);

    let actor_name = payload
        .get("user_name")
        .and_then(Value::as_str)
        .or_else(|| payload.pointer("/user/name").and_then(Value::as_str))
        .map(str::to_owned);
    let actor_username = payload
        .get("user_username")
        .and_then(Value::as_str)
        .or_else(|| payload.pointer("/user/username").and_then(Value::as_str))
        .map(str::to_owned);
    let actor_email = payload
        .get("user_email")
        .and_then(Value::as_str)
        .or_else(|| payload.pointer("/user/email").and_then(Value::as_str))
        .map(str::to_owned);

    let mut issue_keys = Vec::new();
    let mut seen_keys = HashSet::new();
    let mut push_keys_from = |text: &str| {
        for key in extract_issue_keys(text) {
            if seen_keys.insert(key.clone()) {
                issue_keys.push(key);
            }
        }
    };

    let is_push = event_name.eq_ignore_ascii_case("Push Hook") || object_kind == "push";
    let is_mr = event_name.eq_ignore_ascii_case("Merge Request Hook") || object_kind == "merge_request";
    let is_pipeline = event_name.eq_ignore_ascii_case("Pipeline Hook") || object_kind == "pipeline";
    let is_deployment = event_name.eq_ignore_ascii_case("Deployment Hook") || object_kind == "deployment";
    let is_issue = event_name.eq_ignore_ascii_case("Issue Hook") || object_kind == "issue";

    let note = (object_kind == "note")
        .then(|| normalize_note(&payload, repo_web_url.as_deref()))
        .flatten();

    let kind = if let Some(kind) = note {
        if let GitLabWebhookKind::MergeRequestNote { note, .. } | GitLabWebhookKind::CommitNote { note, .. } = &kind {
            push_keys_from(note);
        }
        kind
    } else if is_push {
        let git_ref = payload.get("ref").and_then(Value::as_str).unwrap_or("").to_owned();
        let branch = git_ref.strip_prefix("refs/heads/").unwrap_or(&git_ref).to_owned();
        let after_sha = payload.get("after").and_then(Value::as_str).unwrap_or("").to_owned();
        push_keys_from(&branch);

        let mut commits = Vec::new();
        let mut all_smart_commits = Vec::new();
        if let Some(arr) = payload.get("commits").and_then(Value::as_array) {
            for c in arr {
                let sha = c.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
                let message = c.get("message").and_then(Value::as_str).unwrap_or("").to_owned();
                let url = c
                    .get("url")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        repo_web_url
                            .as_deref()
                            .map(|base| format!("{base}/-/commit/{sha}"))
                            .unwrap_or_default()
                    });
                let c_author_name = c.pointer("/author/name").and_then(Value::as_str).map(str::to_owned);
                let c_author_email = c.pointer("/author/email").and_then(Value::as_str).map(str::to_owned);
                let timestamp = c.get("timestamp").and_then(Value::as_str).map(str::to_owned);

                push_keys_from(&message);
                let c_keys = extract_issue_keys(&message);
                let c_smart = parse_smart_commits(&message);
                all_smart_commits.extend(c_smart.clone());

                commits.push(NormalizedGitLabCommit {
                    sha,
                    message,
                    url,
                    author_name: c_author_name,
                    author_email: c_author_email,
                    timestamp,
                    issue_keys: c_keys,
                    smart_commits: c_smart,
                });
            }
        }

        GitLabWebhookKind::Push {
            git_ref,
            branch,
            after_sha,
            commits,
            smart_commits: all_smart_commits,
        }
    } else if is_mr {
        let attrs = payload.get("object_attributes").unwrap_or(&Value::Null);
        let id = attrs.get("id").and_then(Value::as_u64).unwrap_or(0);
        let iid = attrs.get("iid").and_then(Value::as_u64).unwrap_or(0);
        let title = attrs.get("title").and_then(Value::as_str).unwrap_or("").to_owned();
        let description = attrs.get("description").and_then(Value::as_str).map(str::to_owned);
        let action = attrs.get("action").and_then(Value::as_str).unwrap_or("").to_owned();
        let raw_state = attrs.get("state").and_then(Value::as_str).unwrap_or("opened");
        let state = if raw_state == "merged" || action == "merge" {
            "merged".to_owned()
        } else {
            raw_state.to_owned()
        };
        let draft = attrs
            .get("draft")
            .and_then(Value::as_bool)
            .or_else(|| attrs.get("work_in_progress").and_then(Value::as_bool))
            .unwrap_or_else(|| title.starts_with("Draft:") || title.starts_with("WIP:"));
        let merge_status = attrs
            .get("detailed_merge_status")
            .and_then(Value::as_str)
            .or_else(|| attrs.get("merge_status").and_then(Value::as_str))
            .unwrap_or("unchecked")
            .to_owned();
        let has_conflicts = attrs
            .get("has_conflicts")
            .and_then(Value::as_bool)
            .unwrap_or_else(|| merge_status == "conflict");
        let source_branch = attrs
            .get("source_branch")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let target_branch = attrs
            .get("target_branch")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let web_url = attrs.get("url").and_then(Value::as_str).unwrap_or("").to_owned();

        push_keys_from(&title);
        if let Some(ref desc) = description {
            push_keys_from(desc);
        }
        for key in extract_branch_issue_keys(&source_branch) {
            push_keys_from(&key);
        }

        GitLabWebhookKind::MergeRequest {
            id,
            iid,
            title,
            description,
            state,
            action,
            draft,
            merge_status,
            has_conflicts,
            source_branch,
            target_branch,
            web_url,
        }
    } else if is_pipeline {
        let attrs = payload.get("object_attributes").unwrap_or(&Value::Null);
        let pipeline_id = attrs.get("id").and_then(Value::as_u64).unwrap_or(0);
        let git_ref = attrs.get("ref").and_then(Value::as_str).unwrap_or("").to_owned();
        let sha = attrs.get("sha").and_then(Value::as_str).unwrap_or("").to_owned();
        let status = normalize_ci_attempt_status(attrs.get("status").and_then(Value::as_str).unwrap_or("unknown"));
        let duration_secs = attrs
            .get("duration")
            .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64)));
        let web_url = attrs
            .get("url")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| {
                repo_web_url
                    .as_deref()
                    .map(|base| format!("{base}/-/pipelines/{pipeline_id}"))
                    .unwrap_or_default()
            });

        push_keys_from(&git_ref);
        if let Some(commit_msg) = payload.pointer("/commit/message").and_then(Value::as_str) {
            push_keys_from(commit_msg);
        }

        let jobs = payload
            .get("builds")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .map(|b| {
                        let job_id = b.get("id").and_then(Value::as_u64).unwrap_or(0);
                        GitLabPipelineJob {
                            id: job_id,
                            name: b.get("name").and_then(Value::as_str).unwrap_or("").to_owned(),
                            stage: b.get("stage").and_then(Value::as_str).unwrap_or("").to_owned(),
                            status: b.get("status").and_then(Value::as_str).unwrap_or("").to_owned(),
                            web_url: repo_web_url
                                .as_deref()
                                .map(|base| format!("{base}/-/jobs/{job_id}"))
                                .unwrap_or_default(),
                            duration_secs: b
                                .get("duration")
                                .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64))),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();

        GitLabWebhookKind::Pipeline {
            pipeline_id,
            git_ref,
            sha,
            status,
            duration_secs,
            web_url,
            jobs,
        }
    } else if is_deployment {
        let deployment_id = payload
            .get("deployment_id")
            .and_then(Value::as_u64)
            .or_else(|| payload.pointer("/object_attributes/id").and_then(Value::as_u64))
            .unwrap_or(0);
        let environment_name = payload
            .get("environment")
            .and_then(Value::as_str)
            .or_else(|| payload.pointer("/environment/name").and_then(Value::as_str))
            .unwrap_or("")
            .to_owned();
        let status = normalize_ci_attempt_status(payload.get("status").and_then(Value::as_str).unwrap_or("unknown"));
        let git_ref = payload.get("ref").and_then(Value::as_str).unwrap_or("").to_owned();
        let sha = payload.get("sha").and_then(Value::as_str).unwrap_or("").to_owned();
        let deployable_url = payload.get("deployable_url").and_then(Value::as_str).map(str::to_owned);
        let occurred_at = payload
            .get("status_changed_at")
            .and_then(Value::as_str)
            .or_else(|| payload.get("created_at").and_then(Value::as_str))
            .map(str::to_owned);

        push_keys_from(&git_ref);
        if let Some(title) = payload.get("commit_title").and_then(Value::as_str) {
            push_keys_from(title);
        }

        GitLabWebhookKind::Deployment {
            deployment_id,
            environment_name,
            status,
            git_ref,
            sha,
            deployable_url,
            occurred_at,
        }
    } else if is_issue {
        let attrs = payload.get("object_attributes").unwrap_or(&Value::Null);
        let id = attrs.get("id").and_then(Value::as_u64).unwrap_or(0);
        let iid = attrs.get("iid").and_then(Value::as_u64).unwrap_or(0);
        let title = attrs.get("title").and_then(Value::as_str).unwrap_or("").to_owned();
        let description = attrs.get("description").and_then(Value::as_str).map(str::to_owned);
        let state = attrs
            .get("state")
            .and_then(Value::as_str)
            .unwrap_or("opened")
            .to_owned();
        let action = attrs.get("action").and_then(Value::as_str).unwrap_or("").to_owned();
        let web_url = attrs.get("url").and_then(Value::as_str).unwrap_or("").to_owned();
        let labels = payload
            .get("labels")
            .and_then(Value::as_array)
            .or_else(|| attrs.get("labels").and_then(Value::as_array))
            .map(|arr| {
                arr.iter()
                    .filter_map(|l| {
                        l.as_str()
                            .map(str::to_owned)
                            .or_else(|| l.get("title").and_then(Value::as_str).map(str::to_owned))
                    })
                    .collect()
            })
            .unwrap_or_default();

        push_keys_from(&title);
        if let Some(ref desc) = description {
            push_keys_from(desc);
        }

        GitLabWebhookKind::Issue {
            id,
            iid,
            title,
            description,
            state,
            action,
            labels,
            web_url,
        }
    } else {
        GitLabWebhookKind::Other {
            object_kind: object_kind.to_owned(),
        }
    };

    Ok(NormalizedGitLabEvent {
        event_name,
        repo_path,
        repo_web_url,
        actor_name,
        actor_username,
        actor_email,
        issue_keys,
        kind,
        raw_payload: payload,
    })
}

/// Reads a public comment on a merge request or commit. Internal notes and GitLab's own activity lines are ignored,
/// because their text must not reach people who only see the issue.
fn normalize_note(payload: &Value, repo_web_url: Option<&str>) -> Option<GitLabWebhookKind> {
    let text = |value: &Value, name: &str| value.get(name).and_then(Value::as_str).unwrap_or("").to_owned();
    let flag = |value: &Value, name: &str| value.get(name).and_then(Value::as_bool).unwrap_or(false);
    let attrs = payload.get("object_attributes")?;
    if flag(attrs, "system") || flag(attrs, "internal") || flag(attrs, "confidential") {
        return None;
    }
    let note = text(attrs, "note");
    let note_url = text(attrs, "url");
    let page_url = note_url.split('#').next().unwrap_or("").to_owned();
    let base = repo_web_url.unwrap_or("").trim_end_matches('/');
    match attrs.get("noteable_type").and_then(Value::as_str)? {
        "MergeRequest" => {
            let merge_request = payload.get("merge_request")?;
            let iid = merge_request.get("iid").and_then(Value::as_u64)?;
            Some(GitLabWebhookKind::MergeRequestNote {
                note,
                iid,
                title: text(merge_request, "title"),
                state: text(merge_request, "state"),
                draft: flag(merge_request, "draft") || flag(merge_request, "work_in_progress"),
                source_branch: text(merge_request, "source_branch"),
                target_branch: text(merge_request, "target_branch"),
                web_url: if page_url.is_empty() {
                    format!("{base}/-/merge_requests/{iid}")
                } else {
                    page_url
                },
            })
        }
        "Commit" => {
            let commit = payload.get("commit")?;
            let sha = commit.get("id").and_then(Value::as_str)?.to_owned();
            let commit_url = text(commit, "url");
            Some(GitLabWebhookKind::CommitNote {
                note,
                message: text(commit, "message"),
                author_name: commit
                    .pointer("/author/name")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                web_url: if commit_url.is_empty() {
                    format!("{base}/-/commit/{sha}")
                } else {
                    commit_url
                },
                sha,
            })
        }
        _ => None,
    }
}
