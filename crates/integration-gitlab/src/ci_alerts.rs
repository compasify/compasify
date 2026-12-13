use std::collections::{BTreeMap, HashSet};

use hmac::{Hmac, KeyInit, Mac};
use integration_sdk::{SdkError, SdkResult, constant_time_eq};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::smart_commits::extract_issue_keys;
use crate::webhooks::find_header;

type HmacSha256 = Hmac<Sha256>;

/// Supported CI/CD webhook providers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CiProviderKind {
    Jenkins,
    GitHubActions,
    GitLabCi,
    Generic,
}

impl CiProviderKind {
    /// Parses a provider slug string (`jenkins`, `github_actions`, `github`, `gitlab_ci`, `gitlab`, `generic`).
    pub fn from_slug(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "jenkins" => Self::Jenkins,
            "github" | "github_actions" | "github-actions" => Self::GitHubActions,
            "gitlab" | "gitlab_ci" | "gitlab-ci" => Self::GitLabCi,
            _ => Self::Generic,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Jenkins => "jenkins",
            Self::GitHubActions => "github_actions",
            Self::GitLabCi => "gitlab_ci",
            Self::Generic => "generic",
        }
    }
}

/// Supported Alerting / Monitoring webhook providers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertProviderKind {
    Sentry,
    Prometheus,
    Grafana,
    Generic,
}

impl AlertProviderKind {
    /// Parses a provider slug string (`sentry`, `prometheus`, `alertmanager`, `grafana`, `generic`).
    pub fn from_slug(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "sentry" => Self::Sentry,
            "prometheus" | "alertmanager" => Self::Prometheus,
            "grafana" => Self::Grafana,
            _ => Self::Generic,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Sentry => "sentry",
            Self::Prometheus => "prometheus",
            Self::Grafana => "grafana",
            Self::Generic => "generic",
        }
    }
}

/// Normalized CI/CD pipeline or deployment webhook event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedCiDeploymentEvent {
    pub provider: CiProviderKind,
    pub external_id: String,
    pub repo_name: String,
    pub environment_name: Option<String>,
    pub git_ref: String,
    pub commit_sha: Option<String>,
    pub status: String,
    pub pipeline_url: Option<String>,
    pub actor_name: Option<String>,
    pub issue_keys: Vec<String>,
    pub occurred_at_iso: String,
    #[serde(skip)]
    pub status_attempt: Option<u64>,
}

/// Normalized alerting webhook event with deterministic deduplication fingerprint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NormalizedAlertEvent {
    pub provider: AlertProviderKind,
    pub fingerprint: String,
    pub status: String,
    pub severity: String,
    pub title: String,
    pub summary: String,
    pub external_url: Option<String>,
    pub labels: BTreeMap<String, String>,
    pub raw_payload: Value,
}

/// Verifies Sentry's `Sentry-Hook-Signature` HMAC-SHA256 hex signature over the raw body.
///
/// Fails closed if `secret` is empty or the signature header is missing/malformed.
pub fn verify_sentry_signature(secret: &str, signature_header: Option<&str>, body: &[u8]) -> bool {
    if secret.is_empty() {
        return false;
    }
    let Some(raw_sig) = signature_header.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let hex_sig = raw_sig.strip_prefix("sha256=").unwrap_or(raw_sig).trim();
    let Ok(sig_bytes) = hex::decode(hex_sig) else {
        return false;
    };
    let Ok(mut mac) = HmacSha256::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(body);
    mac.verify_slice(&sig_bytes).is_ok()
}

/// Verifies an incoming CI/Alert webhook against `secret` using either an HMAC-SHA256 signature
/// header (`X-Hub-Signature-256`, `X-Signature-256`, `X-Webhook-Signature`, `Sentry-Hook-Signature`)
/// or a bearer/token header (`Authorization: Bearer ...`, `X-Webhook-Token`, `X-Gitlab-Token`, `X-Jenkins-Token`).
///
/// Fails closed if `secret` is empty or no valid signature/token header matches.
pub fn verify_hmac_sha256_or_bearer(secret: &str, headers: &[(String, String)], body: &[u8]) -> bool {
    if secret.is_empty() {
        return false;
    }

    for sig_header in [
        "x-hub-signature-256",
        "x-signature-256",
        "x-webhook-signature",
        "sentry-hook-signature",
    ] {
        if let Some(val) = find_header(headers, sig_header) {
            return verify_sentry_signature(secret, Some(val), body);
        }
    }

    if let Some(auth) = find_header(headers, "authorization") {
        let trimmed = auth.trim();
        let token = trimmed
            .strip_prefix("Bearer ")
            .or_else(|| trimmed.strip_prefix("bearer "))
            .unwrap_or(trimmed);
        return constant_time_eq(secret.as_bytes(), token.as_bytes());
    }

    for token_header in ["x-webhook-token", "x-gitlab-token", "x-jenkins-token", "x-api-key"] {
        if let Some(token) = find_header(headers, token_header) {
            return constant_time_eq(secret.as_bytes(), token.trim().as_bytes());
        }
    }

    false
}

/// Normalizes a CI/CD webhook payload from Jenkins, GitHub Actions, GitLab CI, or Generic JSON.
pub fn normalize_ci_webhook(
    provider: CiProviderKind,
    headers: &[(String, String)],
    body: &[u8],
) -> SdkResult<NormalizedCiDeploymentEvent> {
    let payload: Value = serde_json::from_slice(body)
        .map_err(|err| SdkError::InvalidConfig(format!("invalid CI webhook JSON payload: {err}")))?;

    let now_iso = jiff::Timestamp::now().to_string();

    let mut search_texts = Vec::new();
    let event = match provider {
        CiProviderKind::Jenkins => {
            let job_name = pick_str(&payload, &["/name", "/job_name", "/project/name", "/repository"]);
            let repo_name = job_name.unwrap_or("jenkins/job").to_owned();
            let build_num = payload
                .pointer("/build/number")
                .and_then(value_to_id_string)
                .or_else(|| payload.pointer("/build_number").and_then(value_to_id_string));
            let status_attempt = build_num
                .as_deref()
                .and_then(|id| id.parse::<u64>().ok())
                .filter(|id| *id > 0 && job_name.is_some());
            let build_num = build_num
                .or_else(|| payload.pointer("/id").and_then(value_to_id_string))
                .unwrap_or_else(|| deterministic_short_hash(body));
            let external_id = if build_num.starts_with("jenkins:") {
                build_num
            } else {
                format!("jenkins:{repo_name}:{build_num}")
            };
            let raw_status = pick_str(&payload, &["/build/status", "/result", "/status", "/build/phase"])
                .unwrap_or(if status_attempt.is_some() { "unknown" } else { "running" });
            let status = normalize_ci_attempt_status(raw_status);
            let git_ref = pick_str(&payload, &["/build/scm/branch", "/branch", "/git_ref", "/ref"])
                .unwrap_or("main")
                .trim_start_matches("refs/heads/")
                .to_owned();
            let commit_sha = pick_str(&payload, &["/build/scm/commit", "/commit", "/sha"]).map(str::to_owned);
            let environment_name =
                pick_str(&payload, &["/environment", "/env", "/build/parameters/ENVIRONMENT"]).map(str::to_owned);
            let pipeline_url = pick_str(&payload, &["/build/full_url", "/build/url", "/url"]).map(str::to_owned);
            let actor_name = pick_str(&payload, &["/actor", "/user", "/triggered_by"]).map(str::to_owned);
            let occurred_at_iso = pick_str(&payload, &["/occurred_at", "/timestamp"])
                .map(str::to_owned)
                .unwrap_or(now_iso);

            search_texts.push(git_ref.clone());
            search_texts.push(repo_name.clone());
            collect_text_fields(
                &payload,
                &["/commit_message", "/message", "/build/notes"],
                &mut search_texts,
            );

            NormalizedCiDeploymentEvent {
                provider,
                external_id,
                repo_name,
                environment_name,
                git_ref,
                commit_sha,
                status,
                pipeline_url,
                actor_name,
                issue_keys: Vec::new(),
                occurred_at_iso,
                status_attempt,
            }
        }
        CiProviderKind::GitHubActions => {
            let gh_event = find_header(headers, "x-github-event").unwrap_or("");
            let repo_name = pick_str(&payload, &["/repository/full_name", "/repository/name", "/repo_name"])
                .unwrap_or("unknown/repo")
                .to_owned();
            let mut status_attempt = None;

            let (external_id, environment_name, git_ref, commit_sha, status, pipeline_url, actor_name, occurred_at_iso) =
                if payload.get("deployment_status").is_some() || gh_event == "deployment_status" {
                    let ext_id = payload
                        .pointer("/deployment/id")
                        .and_then(value_to_id_string)
                        .or_else(|| payload.pointer("/deployment_status/id").and_then(value_to_id_string))
                        .unwrap_or_else(|| deterministic_short_hash(body));
                    let env = pick_str(&payload, &["/deployment_status/environment", "/deployment/environment"])
                        .map(str::to_owned);
                    let git_ref = pick_str(&payload, &["/deployment/ref"])
                        .unwrap_or("main")
                        .trim_start_matches("refs/heads/")
                        .to_owned();
                    let sha = pick_str(&payload, &["/deployment/sha"]).map(str::to_owned);
                    let st =
                        normalize_ci_status(pick_str(&payload, &["/deployment_status/state"]).unwrap_or("pending"));
                    let url = pick_str(
                        &payload,
                        &["/deployment_status/target_url", "/deployment_status/environment_url"],
                    )
                    .map(str::to_owned);
                    let actor = pick_str(&payload, &["/sender/login", "/deployment/creator/login"]).map(str::to_owned);
                    let ts = pick_str(
                        &payload,
                        &["/deployment_status/updated_at", "/deployment_status/created_at"],
                    )
                    .map(str::to_owned)
                    .unwrap_or(now_iso);
                    (format!("gh-deploy:{ext_id}"), env, git_ref, sha, st, url, actor, ts)
                } else if payload.get("workflow_run").is_some() || gh_event == "workflow_run" {
                    let ext_id = payload.pointer("/workflow_run/id").and_then(value_to_id_string);
                    if ext_id
                        .as_deref()
                        .and_then(|id| id.parse::<u64>().ok())
                        .is_some_and(|id| id > 0)
                        && pick_str(&payload, &["/repository/full_name"]).is_some()
                    {
                        status_attempt = payload
                            .pointer("/workflow_run/run_attempt")
                            .and_then(Value::as_u64)
                            .filter(|id| *id > 0);
                    }
                    let ext_id = ext_id.unwrap_or_else(|| deterministic_short_hash(body));
                    let git_ref = pick_str(&payload, &["/workflow_run/head_branch"])
                        .unwrap_or("main")
                        .to_owned();
                    let sha = pick_str(&payload, &["/workflow_run/head_sha"]).map(str::to_owned);
                    let raw_st =
                        pick_str(&payload, &["/workflow_run/conclusion", "/workflow_run/status"]).unwrap_or("queued");
                    let st = normalize_ci_attempt_status(raw_st);
                    let url = pick_str(&payload, &["/workflow_run/html_url"]).map(str::to_owned);
                    let actor = pick_str(&payload, &["/workflow_run/actor/login", "/sender/login"]).map(str::to_owned);
                    let ts = pick_str(&payload, &["/workflow_run/updated_at", "/workflow_run/created_at"])
                        .map(str::to_owned)
                        .unwrap_or(now_iso);
                    (
                        format!("gh-workflow:{ext_id}"),
                        pick_str(&payload, &["/environment"]).map(str::to_owned),
                        git_ref,
                        sha,
                        st,
                        url,
                        actor,
                        ts,
                    )
                } else {
                    let ext_id = payload
                        .pointer("/check_run/id")
                        .and_then(value_to_id_string)
                        .or_else(|| payload.pointer("/id").and_then(value_to_id_string))
                        .unwrap_or_else(|| deterministic_short_hash(body));
                    let git_ref = pick_str(&payload, &["/check_run/check_suite/head_branch", "/git_ref", "/ref"])
                        .unwrap_or("main")
                        .trim_start_matches("refs/heads/")
                        .to_owned();
                    let sha = pick_str(&payload, &["/check_run/head_sha", "/commit_sha", "/sha"]).map(str::to_owned);
                    let st = normalize_ci_status(
                        pick_str(&payload, &["/check_run/conclusion", "/check_run/status", "/status"])
                            .unwrap_or("queued"),
                    );
                    let url = pick_str(&payload, &["/check_run/html_url", "/pipeline_url", "/url"]).map(str::to_owned);
                    let actor = pick_str(&payload, &["/sender/login", "/actor_name"]).map(str::to_owned);
                    let ts = pick_str(&payload, &["/occurred_at", "/timestamp"])
                        .map(str::to_owned)
                        .unwrap_or(now_iso);
                    (
                        format!("gh-ci:{ext_id}"),
                        pick_str(&payload, &["/environment", "/environment_name"]).map(str::to_owned),
                        git_ref,
                        sha,
                        st,
                        url,
                        actor,
                        ts,
                    )
                };

            search_texts.push(git_ref.clone());
            collect_text_fields(
                &payload,
                &[
                    "/workflow_run/head_commit/message",
                    "/workflow_run/display_title",
                    "/deployment/description",
                    "/commit_message",
                ],
                &mut search_texts,
            );

            NormalizedCiDeploymentEvent {
                provider,
                external_id,
                repo_name,
                environment_name,
                git_ref,
                commit_sha,
                status,
                pipeline_url,
                actor_name,
                issue_keys: Vec::new(),
                occurred_at_iso,
                status_attempt,
            }
        }
        CiProviderKind::GitLabCi => {
            let repo_name = pick_str(&payload, &["/project/path_with_namespace", "/project/name"])
                .unwrap_or("unknown/repo")
                .to_owned();
            let repo_web_url = pick_str(&payload, &["/project/web_url"]);
            let is_deploy = payload.get("object_kind").and_then(Value::as_str) == Some("deployment")
                || payload.get("deployment_id").is_some();

            if is_deploy {
                let dep_id = payload
                    .get("deployment_id")
                    .and_then(value_to_id_string)
                    .or_else(|| payload.pointer("/object_attributes/id").and_then(value_to_id_string))
                    .unwrap_or_else(|| deterministic_short_hash(body));
                let git_ref = pick_str(&payload, &["/ref", "/git_ref"])
                    .unwrap_or("main")
                    .trim_start_matches("refs/heads/")
                    .to_owned();
                let environment_name = pick_str(&payload, &["/environment", "/environment/name"]).map(str::to_owned);
                let commit_sha = pick_str(&payload, &["/sha", "/commit_sha"]).map(str::to_owned);
                let status = normalize_ci_attempt_status(pick_str(&payload, &["/status"]).unwrap_or("unknown"));
                let pipeline_url = pick_str(&payload, &["/deployable_url", "/url"]).map(str::to_owned);
                let actor_name = pick_str(&payload, &["/user/username", "/user/name"]).map(str::to_owned);
                let occurred_at_iso = pick_str(&payload, &["/status_changed_at", "/created_at"])
                    .map(str::to_owned)
                    .unwrap_or(now_iso);

                search_texts.push(git_ref.clone());
                collect_text_fields(&payload, &["/commit_title", "/commit/message"], &mut search_texts);

                NormalizedCiDeploymentEvent {
                    provider,
                    external_id: format!("gl-deploy:{dep_id}"),
                    repo_name,
                    environment_name,
                    git_ref,
                    commit_sha,
                    status,
                    pipeline_url,
                    actor_name,
                    issue_keys: Vec::new(),
                    occurred_at_iso,
                    status_attempt: None,
                }
            } else {
                let pid = payload
                    .pointer("/object_attributes/id")
                    .and_then(value_to_id_string)
                    .or_else(|| payload.get("id").and_then(value_to_id_string))
                    .unwrap_or_else(|| deterministic_short_hash(body));
                let git_ref = pick_str(&payload, &["/object_attributes/ref", "/ref"])
                    .unwrap_or("main")
                    .trim_start_matches("refs/heads/")
                    .to_owned();
                let commit_sha = pick_str(&payload, &["/object_attributes/sha", "/sha"]).map(str::to_owned);
                let status = normalize_ci_attempt_status(
                    pick_str(&payload, &["/object_attributes/status", "/status"]).unwrap_or("unknown"),
                );
                let pipeline_url = pick_str(&payload, &["/object_attributes/url", "/url"])
                    .map(str::to_owned)
                    .or_else(|| repo_web_url.map(|base| format!("{base}/-/pipelines/{pid}")));
                let actor_name = pick_str(&payload, &["/user/username", "/user/name"]).map(str::to_owned);
                let occurred_at_iso = pick_str(&payload, &["/object_attributes/created_at", "/created_at"])
                    .map(str::to_owned)
                    .unwrap_or(now_iso);

                search_texts.push(git_ref.clone());
                collect_text_fields(&payload, &["/commit/message", "/commit/title"], &mut search_texts);

                NormalizedCiDeploymentEvent {
                    provider,
                    external_id: format!("gl-pipeline:{pid}"),
                    repo_name,
                    environment_name: pick_str(&payload, &["/environment"]).map(str::to_owned),
                    git_ref,
                    commit_sha,
                    status,
                    pipeline_url,
                    actor_name,
                    issue_keys: Vec::new(),
                    occurred_at_iso,
                    status_attempt: None,
                }
            }
        }
        CiProviderKind::Generic => {
            let repo_name = pick_str(&payload, &["/repo_name", "/repo", "/repository"])
                .unwrap_or("generic/repo")
                .to_owned();
            let external_id = payload
                .get("external_id")
                .and_then(value_to_id_string)
                .or_else(|| payload.get("id").and_then(value_to_id_string))
                .or_else(|| payload.get("run_id").and_then(value_to_id_string))
                .unwrap_or_else(|| deterministic_short_hash(body));
            let environment_name = pick_str(&payload, &["/environment_name", "/environment"]).map(str::to_owned);
            let git_ref = pick_str(&payload, &["/git_ref", "/branch", "/ref"])
                .unwrap_or("main")
                .trim_start_matches("refs/heads/")
                .to_owned();
            let commit_sha = pick_str(&payload, &["/commit_sha", "/sha", "/commit"]).map(str::to_owned);
            let status = normalize_ci_status(pick_str(&payload, &["/status", "/state"]).unwrap_or("success"));
            let pipeline_url = pick_str(&payload, &["/pipeline_url", "/web_url", "/url"]).map(str::to_owned);
            let actor_name = pick_str(&payload, &["/actor_name", "/actor", "/user"]).map(str::to_owned);
            let occurred_at_iso = pick_str(&payload, &["/occurred_at_iso", "/occurred_at", "/timestamp"])
                .map(str::to_owned)
                .unwrap_or(now_iso);

            search_texts.push(git_ref.clone());
            collect_text_fields(&payload, &["/message", "/commit_message", "/title"], &mut search_texts);

            NormalizedCiDeploymentEvent {
                provider,
                external_id,
                repo_name,
                environment_name,
                git_ref,
                commit_sha,
                status,
                pipeline_url,
                actor_name,
                issue_keys: Vec::new(),
                occurred_at_iso,
                status_attempt: None,
            }
        }
    };

    let mut issue_keys = Vec::new();
    let mut seen = HashSet::new();
    for text in &search_texts {
        for key in extract_issue_keys(text) {
            if seen.insert(key.clone()) {
                issue_keys.push(key);
            }
        }
    }

    Ok(NormalizedCiDeploymentEvent { issue_keys, ..event })
}

/// Normalizes an alerting webhook payload (Sentry, Prometheus Alertmanager, Grafana, or Generic)
/// into a [`NormalizedAlertEvent`] with a deterministic SHA-256 deduplication fingerprint.
pub fn normalize_alert_webhook(
    provider: AlertProviderKind,
    _headers: &[(String, String)],
    body: &[u8],
) -> SdkResult<NormalizedAlertEvent> {
    let batch = normalize_alert_webhook_batch(provider, _headers, body)?;
    batch
        .into_iter()
        .next()
        .ok_or_else(|| SdkError::InvalidConfig("alert webhook payload produced zero events".to_owned()))
}

/// Normalizes a single or multi-alert webhook payload (e.g. Prometheus Alertmanager `alerts[]` or
/// Grafana `alerts[]`) into one or more [`NormalizedAlertEvent`] items.
pub fn normalize_alert_webhook_batch(
    provider: AlertProviderKind,
    _headers: &[(String, String)],
    body: &[u8],
) -> SdkResult<Vec<NormalizedAlertEvent>> {
    let payload: Value = serde_json::from_slice(body)
        .map_err(|err| SdkError::InvalidConfig(format!("invalid alert webhook JSON payload: {err}")))?;

    match provider {
        AlertProviderKind::Sentry => {
            let action = pick_str(&payload, &["/action"]).unwrap_or("created");
            let issue_status = pick_str(&payload, &["/data/issue/status", "/data/event/status"]).unwrap_or("");
            let status = if matches!(action, "resolved" | "ignored") || issue_status == "resolved" {
                "resolved".to_owned()
            } else {
                "firing".to_owned()
            };

            let raw_sev = pick_str(&payload, &["/data/issue/level", "/data/event/level", "/level"]).unwrap_or("error");
            let severity = normalize_alert_severity(raw_sev);

            let title = pick_str(
                &payload,
                &[
                    "/data/issue/title",
                    "/data/event/title",
                    "/data/metric_alert/alert_rule/name",
                    "/message",
                    "/title",
                ],
            )
            .unwrap_or("Sentry Alert")
            .to_owned();

            let summary = pick_str(
                &payload,
                &[
                    "/data/issue/culprit",
                    "/data/event/culprit",
                    "/data/issue/metadata/value",
                    "/message",
                ],
            )
            .unwrap_or(&title)
            .to_owned();

            let external_url = pick_str(
                &payload,
                &["/data/issue/permalink", "/data/event/web_url", "/data/web_url", "/url"],
            )
            .map(str::to_owned);

            let mut labels = extract_string_map(payload.pointer("/data/event/tags"));
            if let Some(proj) = pick_str(&payload, &["/data/issue/project/slug", "/project_slug"]) {
                labels.insert("project".to_owned(), proj.to_owned());
            }

            let explicit_fp = pick_str(
                &payload,
                &[
                    "/fingerprint",
                    "/data/issue/id",
                    "/data/issue/shortId",
                    "/data/event/event_id",
                ],
            )
            .map(str::to_owned);

            let fingerprint =
                explicit_fp.unwrap_or_else(|| compute_deterministic_fingerprint("sentry", &title, &summary, &labels));

            Ok(vec![NormalizedAlertEvent {
                provider,
                fingerprint,
                status,
                severity,
                title,
                summary,
                external_url,
                labels,
                raw_payload: payload,
            }])
        }
        AlertProviderKind::Prometheus => {
            let group_status = pick_str(&payload, &["/status"]).unwrap_or("firing");
            let common_labels = extract_string_map(payload.get("commonLabels"));
            let common_annotations = extract_string_map(payload.get("commonAnnotations"));
            let external_url = pick_str(&payload, &["/externalURL"]).map(str::to_owned);

            if let Some(alerts) = payload.get("alerts").and_then(Value::as_array)
                && !alerts.is_empty()
            {
                let mut out = Vec::with_capacity(alerts.len());
                for alert in alerts {
                    let mut labels = common_labels.clone();
                    labels.extend(extract_string_map(alert.get("labels")));

                    let mut annotations = common_annotations.clone();
                    annotations.extend(extract_string_map(alert.get("annotations")));

                    let status = normalize_alert_status(pick_str(alert, &["/status"]).unwrap_or(group_status));
                    let severity =
                        normalize_alert_severity(labels.get("severity").map(String::as_str).unwrap_or("warning"));
                    let title = annotations
                        .get("summary")
                        .cloned()
                        .or_else(|| labels.get("alertname").cloned())
                        .unwrap_or_else(|| "Prometheus Alert".to_owned());
                    let summary = annotations
                        .get("description")
                        .cloned()
                        .or_else(|| annotations.get("summary").cloned())
                        .unwrap_or_else(|| title.clone());
                    let url = pick_str(alert, &["/generatorURL"])
                        .map(str::to_owned)
                        .or_else(|| external_url.clone());

                    let explicit_fp = pick_str(alert, &["/fingerprint"])
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned);
                    let fingerprint = explicit_fp
                        .unwrap_or_else(|| compute_deterministic_fingerprint("prometheus", &title, "", &labels));

                    out.push(NormalizedAlertEvent {
                        provider,
                        fingerprint,
                        status,
                        severity,
                        title,
                        summary,
                        external_url: url,
                        labels,
                        raw_payload: alert.clone(),
                    });
                }
                return Ok(out);
            }

            let severity =
                normalize_alert_severity(common_labels.get("severity").map(String::as_str).unwrap_or("warning"));
            let title = common_annotations
                .get("summary")
                .cloned()
                .or_else(|| common_labels.get("alertname").cloned())
                .unwrap_or_else(|| "Prometheus Alert".to_owned());
            let summary = common_annotations
                .get("description")
                .cloned()
                .unwrap_or_else(|| title.clone());
            let explicit_fp = pick_str(&payload, &["/fingerprint", "/groupKey"]).map(str::to_owned);
            let fingerprint = explicit_fp
                .unwrap_or_else(|| compute_deterministic_fingerprint("prometheus", &title, "", &common_labels));

            Ok(vec![NormalizedAlertEvent {
                provider,
                fingerprint,
                status: normalize_alert_status(group_status),
                severity,
                title,
                summary,
                external_url,
                labels: common_labels,
                raw_payload: payload,
            }])
        }
        AlertProviderKind::Grafana => {
            if let Some(alerts) = payload.get("alerts").and_then(Value::as_array)
                && !alerts.is_empty()
            {
                let group_status = pick_str(&payload, &["/status"]).unwrap_or("firing");
                let common_labels = extract_string_map(payload.get("commonLabels"));
                let common_annotations = extract_string_map(payload.get("commonAnnotations"));
                let external_url = pick_str(&payload, &["/externalURL"]).map(str::to_owned);

                let mut out = Vec::with_capacity(alerts.len());
                for alert in alerts {
                    let mut labels = common_labels.clone();
                    labels.extend(extract_string_map(alert.get("labels")));
                    let mut annotations = common_annotations.clone();
                    annotations.extend(extract_string_map(alert.get("annotations")));

                    let status = normalize_alert_status(pick_str(alert, &["/status"]).unwrap_or(group_status));
                    let severity =
                        normalize_alert_severity(labels.get("severity").map(String::as_str).unwrap_or("warning"));
                    let title = annotations
                        .get("summary")
                        .cloned()
                        .or_else(|| pick_str(&payload, &["/title"]).map(str::to_owned))
                        .or_else(|| labels.get("alertname").cloned())
                        .unwrap_or_else(|| "Grafana Alert".to_owned());
                    let summary = annotations
                        .get("description")
                        .cloned()
                        .or_else(|| pick_str(&payload, &["/message"]).map(str::to_owned))
                        .unwrap_or_else(|| title.clone());
                    let url = pick_str(alert, &["/panelURL", "/dashboardURL", "/generatorURL"])
                        .map(str::to_owned)
                        .or_else(|| external_url.clone());

                    let explicit_fp = pick_str(alert, &["/fingerprint"])
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned);
                    let fingerprint = explicit_fp
                        .unwrap_or_else(|| compute_deterministic_fingerprint("grafana", &title, "", &labels));

                    out.push(NormalizedAlertEvent {
                        provider,
                        fingerprint,
                        status,
                        severity,
                        title,
                        summary,
                        external_url: url,
                        labels,
                        raw_payload: alert.clone(),
                    });
                }
                return Ok(out);
            }

            // Legacy Grafana alert webhook
            let raw_status = pick_str(&payload, &["/state", "/status"]).unwrap_or("alerting");
            let status = normalize_alert_status(raw_status);
            let labels = extract_string_map(payload.get("tags").or_else(|| payload.get("commonLabels")));
            let severity = normalize_alert_severity(
                pick_str(&payload, &["/severity"])
                    .or_else(|| labels.get("severity").map(String::as_str))
                    .unwrap_or("warning"),
            );
            let title = pick_str(&payload, &["/ruleName", "/title"])
                .unwrap_or("Grafana Alert")
                .to_owned();
            let summary = pick_str(&payload, &["/message", "/summary"])
                .unwrap_or(&title)
                .to_owned();
            let external_url = pick_str(&payload, &["/ruleUrl", "/externalURL"]).map(str::to_owned);
            let explicit_fp = pick_str(&payload, &["/fingerprint", "/groupKey"])
                .map(str::to_owned)
                .or_else(|| {
                    payload
                        .get("ruleId")
                        .and_then(value_to_id_string)
                        .map(|id| format!("grafana-rule-{id}"))
                });
            let fingerprint =
                explicit_fp.unwrap_or_else(|| compute_deterministic_fingerprint("grafana", &title, &summary, &labels));

            Ok(vec![NormalizedAlertEvent {
                provider,
                fingerprint,
                status,
                severity,
                title,
                summary,
                external_url,
                labels,
                raw_payload: payload,
            }])
        }
        AlertProviderKind::Generic => {
            let status =
                normalize_alert_status(pick_str(&payload, &["/status", "/state", "/action"]).unwrap_or("firing"));
            let severity = normalize_alert_severity(pick_str(&payload, &["/severity", "/level"]).unwrap_or("medium"));
            let title = pick_str(&payload, &["/title", "/alertname", "/name"])
                .unwrap_or("Alert Incident")
                .to_owned();
            let summary = pick_str(&payload, &["/summary", "/description", "/message"])
                .unwrap_or(&title)
                .to_owned();
            let external_url = pick_str(&payload, &["/external_url", "/url", "/link"]).map(str::to_owned);
            let labels = extract_string_map(payload.get("labels"));

            let explicit_fp =
                pick_str(&payload, &["/fingerprint", "/dedup_key", "/incident_key", "/id"]).map(str::to_owned);
            let fingerprint =
                explicit_fp.unwrap_or_else(|| compute_deterministic_fingerprint("generic", &title, &summary, &labels));

            Ok(vec![NormalizedAlertEvent {
                provider,
                fingerprint,
                status,
                severity,
                title,
                summary,
                external_url,
                labels,
                raw_payload: payload,
            }])
        }
    }
}

/// Computes a deterministic 64-char lowercase SHA-256 hex deduplication fingerprint from provider,
/// title, summary, and sorted labels.
pub fn compute_deterministic_fingerprint(
    provider: &str,
    title: &str,
    summary: &str,
    labels: &BTreeMap<String, String>,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(provider.as_bytes());
    hasher.update(b"\n");
    hasher.update(title.trim().as_bytes());
    hasher.update(b"\n");
    hasher.update(summary.trim().as_bytes());
    for (k, v) in labels {
        hasher.update(b"\n");
        hasher.update(k.as_bytes());
        hasher.update(b"=");
        hasher.update(v.as_bytes());
    }
    hex::encode(hasher.finalize())
}

fn deterministic_short_hash(bytes: &[u8]) -> String {
    let full = hex::encode(Sha256::digest(bytes));
    full.chars().take(16).collect()
}

fn pick_str<'a>(val: &'a Value, pointers: &[&str]) -> Option<&'a str> {
    for ptr in pointers {
        if let Some(s) = val.pointer(ptr).and_then(Value::as_str) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

fn value_to_id_string(val: &Value) -> Option<String> {
    if let Some(s) = val.as_str() {
        let trimmed = s.trim();
        return (!trimmed.is_empty()).then(|| trimmed.to_owned());
    }
    if let Some(n) = val.as_u64() {
        return Some(n.to_string());
    }
    if let Some(n) = val.as_i64() {
        return Some(n.to_string());
    }
    None
}

fn collect_text_fields(val: &Value, pointers: &[&str], out: &mut Vec<String>) {
    for ptr in pointers {
        if let Some(s) = val.pointer(ptr).and_then(Value::as_str)
            && !s.trim().is_empty()
        {
            out.push(s.to_owned());
        }
    }
}

fn extract_string_map(val: Option<&Value>) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Some(val) = val else {
        return map;
    };
    if let Some(obj) = val.as_object() {
        for (k, v) in obj {
            if let Some(s) = value_to_id_string(v) {
                map.insert(k.clone(), s);
            }
        }
    } else if let Some(arr) = val.as_array() {
        // Sentry tags often arrive as `[["key", "value"], ...]`
        for entry in arr {
            if let Some(pair) = entry.as_array()
                && pair.len() >= 2
                && let (Some(k), Some(v)) = (pair[0].as_str(), value_to_id_string(&pair[1]))
            {
                map.insert(k.to_owned(), v);
            }
        }
    }
    map
}

fn normalize_ci_status(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "success" | "succeeded" | "passed" | "completed" => "success".to_owned(),
        "failure" | "failed" | "error" | "unstable" | "timed_out" => "failed".to_owned(),
        "cancelled" | "canceled" | "aborted" | "skipped" => "canceled".to_owned(),
        "running" | "in_progress" | "started" => "running".to_owned(),
        "queued" | "pending" | "created" | "waiting_for_resource" | "manual" => "pending".to_owned(),
        other => other.to_owned(),
    }
}

pub fn normalize_ci_attempt_status(raw: &str) -> String {
    let raw = raw.trim().to_ascii_lowercase();
    match raw.as_str() {
        // Completion alone does not establish the outcome.
        "completed" => "completed".to_owned(),
        "neutral" => "neutral".to_owned(),
        "skipped" => "skipped".to_owned(),
        _ => {
            let normalized = normalize_ci_status(&raw);
            match normalized.as_str() {
                "pending" | "running" | "success" | "failed" | "canceled" => normalized,
                _ => "unknown".to_owned(),
            }
        }
    }
}

fn normalize_alert_status(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "resolved" | "ok" | "closed" | "ignored" | "inactive" => "resolved".to_owned(),
        _ => "firing".to_owned(),
    }
}

fn normalize_alert_severity(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "fatal" | "critical" | "p1" | "sev1" => "critical".to_owned(),
        "error" | "high" | "p2" | "sev2" => "high".to_owned(),
        "warning" | "warn" | "medium" | "p3" => "medium".to_owned(),
        "info" | "low" | "debug" | "p4" => "low".to_owned(),
        other if !other.is_empty() => other.to_owned(),
        _ => "medium".to_owned(),
    }
}
