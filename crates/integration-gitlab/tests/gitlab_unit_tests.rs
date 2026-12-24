use std::collections::BTreeMap;

use hmac::{Hmac, KeyInit, Mac};
use integration_gitlab::{
    AlertProviderKind, CiProviderKind, GitLabClient, GitLabEnvDefaults, GitLabOAuthTokenResponse, GitLabWebhookKind,
    SmartCommitCommand, compute_deterministic_fingerprint, encode_gitlab_id, extract_issue_keys,
    normalize_alert_webhook, normalize_alert_webhook_batch, normalize_ci_webhook, normalize_gitlab_webhook,
    parse_duration_sequence, parse_smart_commits, verify_gitlab_token, verify_hmac_sha256_or_bearer,
    verify_sentry_signature,
};
use serde_json::json;
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

fn sign_hmac_sha256_hex(secret: &str, body: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(body);
    hex::encode(mac.finalize().into_bytes())
}

#[test]
fn gitlab_env_defaults_redacts_secrets_and_supports_fallback_webhook_secret() {
    let env = GitLabEnvDefaults::from_lookup(|k| match k {
        "GITLAB_URL" => Some("https://gitlab.example.com/".to_owned()),
        "GITLAB_TOKEN" => Some("glpat-super-secret-token-xyz".to_owned()),
        "GITLAB_WEBHOOK_DEFAULT_SECRET" => Some("whsec-fallback-secret".to_owned()),
        "GITLAB_CA_CERT_PEM" => Some("-----BEGIN CERTIFICATE-----\nFAKE\n-----END CERTIFICATE-----".to_owned()),
        "GITLAB_ALLOW_INSECURE_TLS" => Some("true".to_owned()),
        "GITLAB_SSRF_ALLOWLIST" => Some("gitlab.example.com, 10.20.0.0/16".to_owned()),
        _ => None,
    });

    assert!(env.is_configured());
    assert_eq!(env.base_url.as_deref(), Some("https://gitlab.example.com"));
    assert_eq!(env.webhook_secret.as_deref(), Some("whsec-fallback-secret"));
    assert!(env.allow_insecure_tls);
    assert_eq!(env.ssrf_allowlist, vec!["gitlab.example.com", "10.20.0.0/16"]);

    let debug_str = format!("{env:?}");
    assert!(!debug_str.contains("glpat-super-secret-token-xyz"));
    assert!(!debug_str.contains("whsec-fallback-secret"));
    assert!(debug_str.contains("[REDACTED]"));

    let sanitized = env.to_sanitized_json();
    let sanitized_str = sanitized.to_string();
    assert!(!sanitized_str.contains("glpat-super-secret-token-xyz"));
    assert!(!sanitized_str.contains("whsec-fallback-secret"));
    assert_eq!(sanitized["configured"], true);
    assert_eq!(sanitized["has_token"], true);
    assert_eq!(sanitized["has_webhook_secret"], true);
    assert_eq!(sanitized["has_custom_ca_pem"], true);
    assert_eq!(sanitized["allow_insecure_tls"], true);

    let ctx = env.to_plugin_context(vec!["127.0.0.1".to_owned(), "gitlab.example.com".to_owned()]);
    assert_eq!(ctx.secrets.get("api_token"), Some("glpat-super-secret-token-xyz"));
    assert_eq!(ctx.secrets.get("webhook_secret"), Some("whsec-fallback-secret"));
    assert_eq!(ctx.ssrf_policy.allowlist.len(), 3);
}

#[test]
fn oauth_token_response_debug_redacts_tokens() {
    let resp = GitLabOAuthTokenResponse {
        access_token: "oauth-at-secret-123".to_owned(),
        refresh_token: Some("oauth-rt-secret-456".to_owned()),
        token_type: "Bearer".to_owned(),
        expires_in: Some(7200),
        created_at: Some(1_700_000_000),
    };
    let dbg = format!("{resp:?}");
    assert!(!dbg.contains("oauth-at-secret-123"));
    assert!(!dbg.contains("oauth-rt-secret-456"));
    assert!(dbg.contains("[REDACTED]"));
}

#[test]
fn oauth_authorize_url_encodes_query_params_and_validates_inputs() {
    let url = GitLabClient::build_oauth_authorize_url(
        "https://gitlab.example.com/",
        "client-123",
        "https://jira.example.com/admin/gitlab-instances/5/oauth/callback",
        "state-xyz",
        "api read_user",
    )
    .unwrap();

    assert!(url.starts_with("https://gitlab.example.com/oauth/authorize?"));
    let parsed = url::Url::parse(&url).unwrap();
    let qp: std::collections::HashMap<_, _> = parsed.query_pairs().into_owned().collect();
    assert_eq!(qp["client_id"], "client-123");
    assert_eq!(qp["response_type"], "code");
    assert_eq!(qp["state"], "state-xyz");
    assert_eq!(qp["scope"], "api read_user");

    assert!(GitLabClient::build_authorize_url("", "id", "https://cb", "st", "").is_err());
    assert!(GitLabClient::build_authorize_url("https://gitlab.example.com", "", "https://cb", "st", "").is_err());
}

#[test]
fn encode_gitlab_id_preserves_numeric_and_encodes_nested_paths() {
    assert_eq!(encode_gitlab_id("42"), "42");
    assert_eq!(
        encode_gitlab_id("/acme/platform/core-api/"),
        "acme%2Fplatform%2Fcore-api"
    );
}

#[test]
fn extract_issue_keys_enforces_boundaries_and_prefix_length() {
    let text = "Fix PROJ-12 and A1-9, ignore LONGTEN1234-1, lowercase abc-1, and xPROJ-99, keep PROJ-12 deduped.";
    assert_eq!(extract_issue_keys(text), vec!["PROJ-12", "A1-9"]);
}

#[test]
fn branch_keys_ignore_case_but_prose_does_not() {
    use integration_gitlab::extract_branch_issue_keys;
    assert_eq!(extract_branch_issue_keys("feat/kan-12-login"), vec!["KAN-12"]);
    assert_eq!(extract_branch_issue_keys("KAN-7"), vec!["KAN-7"]);
    assert!(extract_issue_keys("switch to utf-8").is_empty());
}

#[test]
fn merge_request_delivers_only_titled_branched_or_closed_keys() {
    use integration_gitlab::merge_request_delivered_keys;
    assert_eq!(
        merge_request_delivered_keys(
            "KAN-1: login",
            "feat/kan-2-form",
            Some("Related to KAN-9\nCloses KAN-3, KAN-1\nprefix KAN-8"),
        ),
        vec!["KAN-1", "KAN-2", "KAN-3"]
    );
}

#[test]
fn numeric_references_link_anywhere_but_deliver_only_after_a_keyword() {
    use integration_gitlab::{extract_numeric_references, merge_request_delivered_numbers};
    assert_eq!(
        extract_numeric_references("#1234 sửa lỗi #56\nsee #99, other/repo#7, page/#8, #12abc and #56"),
        vec!["1234", "56", "99"]
    );
    assert_eq!(
        merge_request_delivered_numbers("Refs #1: top #2 rows", Some("See #3\nRefs #4\nCloses #5, #1")),
        vec!["1", "2", "5"]
    );
    assert!(merge_request_delivered_numbers("Show top #10 rows", None).is_empty());
}

#[test]
fn hash_prefixed_keys_are_references_in_any_case_and_accept_commands() {
    assert_eq!(
        extract_issue_keys("sửa #kan-12, #KAN-13; not page#kan-14 or utf-8"),
        vec!["KAN-12", "KAN-13"]
    );
    for message in [
        "#KAN-12 #time 1h #done",
        "#kan-12 #time 1h #done",
        "Fix #kan-12\n#time 1h #done",
    ] {
        let commands = parse_smart_commits(message);
        assert_eq!(commands.len(), 1, "{message}");
        assert_eq!(commands[0].issue_key, "KAN-12");
        assert_eq!(commands[0].time_minutes, Some(60));
        assert_eq!(commands[0].transition_slug.as_deref(), Some("done"));
    }
    let numbered_status = parse_smart_commits("KAN-1 #phase-2");
    assert_eq!(numbered_status[0].transition_slug.as_deref(), Some("phase-2"));
}

#[test]
fn pasted_addresses_resolve_only_inside_the_mapped_repository() {
    use integration_gitlab::{GitLabResource, parse_gitlab_resource_url};
    let parse = |address: &str| parse_gitlab_resource_url("https://git.example.com/acme/web", address);
    assert_eq!(
        parse("https://git.example.com/acme/web/-/merge_requests/7/diffs?tab=x#note_1"),
        Some(GitLabResource::MergeRequest(7))
    );
    assert_eq!(
        parse("https://git.example.com/acme/web/-/commit/abcdef123456"),
        Some(GitLabResource::Commit("abcdef123456".to_owned()))
    );
    assert_eq!(
        parse("https://git.example.com/acme/web/-/tree/feat/s%E1%BB%ADa?ref_type=heads"),
        Some(GitLabResource::Branch("feat/sửa".to_owned()))
    );
    for other in [
        "https://git.example.com/acme/website/-/merge_requests/7",
        "https://evil.example.com/acme/web/-/merge_requests/7",
        "https://git.example.com/acme/web/-/issues/7",
        "https://git.example.com/acme/web",
    ] {
        assert_eq!(parse(other), None, "{other}");
    }
}

#[test]
fn only_public_comments_are_read() {
    let body = |extra: serde_json::Value| {
        let mut attributes = json!({
            "note": "xem #kan-12",
            "noteable_type": "MergeRequest",
            "url": "https://git.example.com/acme/web/-/merge_requests/7#note_1",
        });
        attributes
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::to_vec(&json!({
            "object_kind": "note",
            "project": { "path_with_namespace": "acme/web" },
            "object_attributes": attributes,
            "merge_request": { "iid": 7, "title": "Login", "state": "opened", "source_branch": "login" },
        }))
        .unwrap()
    };
    let public = normalize_gitlab_webhook(&[], &body(json!({}))).unwrap();
    assert_eq!(public.issue_keys, vec!["KAN-12"]);
    assert!(matches!(
        public.kind,
        GitLabWebhookKind::MergeRequestNote { iid: 7, ref web_url, .. } if web_url.ends_with("/merge_requests/7")
    ));
    for hidden in [json!({ "internal": true }), json!({ "system": true })] {
        let event = normalize_gitlab_webhook(&[], &body(hidden)).unwrap();
        assert!(event.issue_keys.is_empty());
    }
}

#[test]
fn parse_duration_sequence_supports_weeks_days_hours_minutes() {
    assert_eq!(parse_duration_sequence("1h30m"), Some(90));
    assert_eq!(parse_duration_sequence("1.5h"), Some(90));
    assert_eq!(parse_duration_sequence("0.25d"), Some(120));
    assert_eq!(parse_duration_sequence("1.5w 1.5h30m"), Some(3600 + 120));
    assert_eq!(parse_duration_sequence("1w 2d 3h 45m"), Some(2400 + 960 + 180 + 45));
    assert_eq!(parse_duration_sequence("2d4h and more text"), Some(16 * 60 + 240));
    assert_eq!(parse_duration_sequence("0m"), None);
    assert_eq!(parse_duration_sequence("0.0h"), None);
    assert_eq!(parse_duration_sequence("-1h"), None);
    assert_eq!(parse_duration_sequence("1.h"), None);
    assert_eq!(parse_duration_sequence("99999999w"), None);
    assert_eq!(parse_duration_sequence("300000m 300000m"), None);
    assert_eq!(parse_duration_sequence("not-a-duration"), None);
}

#[test]
fn smart_commits_parser_handles_multiple_commands_multiple_keys_and_ignores_numeric_refs() {
    let msg1 = "PROJ-123 #time 1h30m #comment Fixed race condition (see #42) #in-review";
    let cmds1 = parse_smart_commits(msg1);
    assert_eq!(
        cmds1,
        vec![SmartCommitCommand {
            issue_key: "PROJ-123".to_owned(),
            time_minutes: Some(90),
            comment: Some("Fixed race condition (see #42)".to_owned()),
            transition_slug: Some("in-review".to_owned()),
        }]
    );

    let msg2 = "\
PROJ-101 #time 2h #comment Backend API ready
PROJ-102 #TIME 45m #done #COMMENT Closed via commit
https://gitlab.example.com/org/repo#anchor
PROJ-103 PROJ-104 #time 1d #in-progress";
    let cmds2 = parse_smart_commits(msg2);
    assert_eq!(cmds2.len(), 4);
    assert_eq!(cmds2[0].issue_key, "PROJ-101");
    assert_eq!(cmds2[0].time_minutes, Some(120));
    assert_eq!(cmds2[0].comment.as_deref(), Some("Backend API ready"));

    assert_eq!(cmds2[1].issue_key, "PROJ-102");
    assert_eq!(cmds2[1].time_minutes, Some(45));
    assert_eq!(cmds2[1].transition_slug.as_deref(), Some("done"));
    assert_eq!(cmds2[1].comment.as_deref(), Some("Closed via commit"));

    assert_eq!(cmds2[2].issue_key, "PROJ-103");
    assert_eq!(cmds2[2].time_minutes, Some(480));
    assert_eq!(cmds2[2].transition_slug.as_deref(), Some("in-progress"));

    assert_eq!(cmds2[3].issue_key, "PROJ-104");
    assert_eq!(cmds2[3].time_minutes, Some(480));
    assert_eq!(cmds2[3].transition_slug.as_deref(), Some("in-progress"));

    // Continuation command lines inherit active issue key
    let msg3 = "PROJ-55: refactor client\n#time 30m\n#comment Cleaned up retries\n#done";
    let cmds3 = parse_smart_commits(msg3);
    assert_eq!(
        cmds3,
        vec![SmartCommitCommand {
            issue_key: "PROJ-55".to_owned(),
            time_minutes: Some(30),
            comment: Some("Cleaned up retries".to_owned()),
            transition_slug: Some("done".to_owned()),
        }]
    );
}

#[test]
fn smart_commits_handles_trailing_punctuation_and_comment_hashtags() {
    // Trailing punctuation on transitions (#done., #done,) and #comment hashtags
    let cmds = parse_smart_commits("KEY-1 #done.");
    assert_eq!(
        cmds,
        vec![SmartCommitCommand {
            issue_key: "KEY-1".to_owned(),
            time_minutes: None,
            comment: None,
            transition_slug: Some("done".to_owned()),
        }]
    );

    let cmds_comma = parse_smart_commits("KEY-2 #in-review, #time 1.5h");
    assert_eq!(
        cmds_comma,
        vec![SmartCommitCommand {
            issue_key: "KEY-2".to_owned(),
            time_minutes: Some(90),
            comment: None,
            transition_slug: Some("in-review".to_owned()),
        }]
    );

    // Dotted or slash tokens like #foo.bar or #foo/bar must NOT be parsed as transitions
    let cmds_non_cmd = parse_smart_commits("KEY-3 #comment Check #foo.bar and #branch/name #done!");
    assert_eq!(
        cmds_non_cmd,
        vec![SmartCommitCommand {
            issue_key: "KEY-3".to_owned(),
            time_minutes: None,
            comment: Some("Check #foo.bar and #branch/name".to_owned()),
            transition_slug: Some("done".to_owned()),
        }]
    );

    // Unknown hashtags inside #comment prose do not hijack transitions or truncate comment
    let cmds_inline = parse_smart_commits("KEY-4 #comment Fix #todo item");
    assert_eq!(
        cmds_inline,
        vec![SmartCommitCommand {
            issue_key: "KEY-4".to_owned(),
            time_minutes: None,
            comment: Some("Fix #todo item".to_owned()),
            transition_slug: None,
        }]
    );

    // Inline hashtags inside #comment + trailing command at end of line
    let cmds_mixed = parse_smart_commits("KEY-5 #comment Fix #todo item and #time complexity #time 45m #done.");
    assert_eq!(
        cmds_mixed,
        vec![SmartCommitCommand {
            issue_key: "KEY-5".to_owned(),
            time_minutes: Some(45),
            comment: Some("Fix #todo item and #time complexity".to_owned()),
            transition_slug: Some("done".to_owned()),
        }]
    );
}

#[test]
fn gitlab_webhook_token_verification_is_fail_closed() {
    assert!(verify_gitlab_token("super-secret", Some("super-secret")));
    assert!(!verify_gitlab_token("super-secret", Some("wrong-secret")));
    assert!(!verify_gitlab_token("super-secret", None));
    assert!(!verify_gitlab_token("", Some("")));
    assert!(!verify_gitlab_token("", None));
}

#[test]
fn gitlab_webhook_normalizer_parses_push_mr_pipeline_deployment_and_issue_events() {
    // 1. Push Hook
    let push_body = serde_json::to_vec(&json!({
        "object_kind": "push",
        "ref": "refs/heads/feature/PROJ-11-auth",
        "after": "deadbeef123",
        "user_name": "Alice",
        "user_username": "alice",
        "user_email": "alice@example.com",
        "project": {
            "path_with_namespace": "acme/backend",
            "web_url": "https://gitlab.example.com/acme/backend"
        },
        "commits": [{
            "id": "deadbeef123",
            "message": "PROJ-11 #time 1h #comment Implement OAuth #in-review",
            "url": "https://gitlab.example.com/acme/backend/-/commit/deadbeef123",
            "author": { "name": "Alice", "email": "alice@example.com" }
        }]
    }))
    .unwrap();
    let push_ev =
        normalize_gitlab_webhook(&[("X-Gitlab-Event".to_owned(), "Push Hook".to_owned())], &push_body).unwrap();
    assert_eq!(push_ev.repo_path, "acme/backend");
    assert_eq!(push_ev.issue_keys, vec!["PROJ-11"]);
    match &push_ev.kind {
        GitLabWebhookKind::Push {
            branch,
            commits,
            smart_commits,
            ..
        } => {
            assert_eq!(branch, "feature/PROJ-11-auth");
            assert_eq!(commits.len(), 1);
            assert_eq!(smart_commits.len(), 1);
            assert_eq!(smart_commits[0].time_minutes, Some(60));
        }
        other => panic!("unexpected kind: {other:?}"),
    }
    let scm_ev = push_ev.to_scm_webhook_event();
    assert_eq!(scm_ev.branch.as_deref(), Some("feature/PROJ-11-auth"));
    assert_eq!(scm_ev.issue_keys, vec!["PROJ-11"]);

    // 2. Merge Request Hook
    let mr_body = serde_json::to_vec(&json!({
        "object_kind": "merge_request",
        "user": { "username": "bob", "name": "Bob" },
        "project": { "path_with_namespace": "acme/backend" },
        "object_attributes": {
            "id": 9001,
            "iid": 42,
            "title": "Draft: PROJ-22 Add SSO",
            "description": "Fixes PROJ-23",
            "state": "opened",
            "action": "open",
            "draft": true,
            "detailed_merge_status": "conflict",
            "has_conflicts": true,
            "source_branch": "feature/PROJ-22",
            "target_branch": "main",
            "url": "https://gitlab.example.com/acme/backend/-/merge_requests/42"
        }
    }))
    .unwrap();
    let mr_ev = normalize_gitlab_webhook(
        &[("X-Gitlab-Event".to_owned(), "Merge Request Hook".to_owned())],
        &mr_body,
    )
    .unwrap();
    assert_eq!(mr_ev.issue_keys, vec!["PROJ-22", "PROJ-23"]);
    match mr_ev.kind {
        GitLabWebhookKind::MergeRequest {
            iid,
            draft,
            has_conflicts,
            merge_status,
            ..
        } => {
            assert_eq!(iid, 42);
            assert!(draft);
            assert!(has_conflicts);
            assert_eq!(merge_status, "conflict");
        }
        other => panic!("unexpected kind: {other:?}"),
    }

    // 3. Pipeline Hook
    let pipe_body = serde_json::to_vec(&json!({
        "object_kind": "pipeline",
        "project": { "path_with_namespace": "acme/backend", "web_url": "https://gitlab.example.com/acme/backend" },
        "object_attributes": { "id": 777, "ref": "feature/PROJ-30", "sha": "abc", "status": "success", "duration": 142 },
        "builds": [{ "id": 1, "name": "cargo-test", "stage": "test", "status": "success", "duration": 95.4 }]
    }))
    .unwrap();
    let pipe_ev =
        normalize_gitlab_webhook(&[("X-Gitlab-Event".to_owned(), "Pipeline Hook".to_owned())], &pipe_body).unwrap();
    assert_eq!(pipe_ev.issue_keys, vec!["PROJ-30"]);
    match pipe_ev.kind {
        GitLabWebhookKind::Pipeline {
            pipeline_id,
            duration_secs,
            jobs,
            ..
        } => {
            assert_eq!(pipeline_id, 777);
            assert_eq!(duration_secs, Some(142));
            assert_eq!(jobs.len(), 1);
            assert_eq!(jobs[0].duration_secs, Some(95));
        }
        other => panic!("unexpected kind: {other:?}"),
    }

    // 4. Deployment Hook
    let deploy_body = serde_json::to_vec(&json!({
        "object_kind": "deployment",
        "deployment_id": 55,
        "status": "success",
        "environment": "production",
        "ref": "release/PROJ-40",
        "sha": "cafebabe",
        "deployable_url": "https://gitlab.example.com/acme/backend/-/jobs/88",
        "project": { "path_with_namespace": "acme/backend" },
        "user": { "username": "ci-bot" }
    }))
    .unwrap();
    let deploy_ev = normalize_gitlab_webhook(
        &[("X-Gitlab-Event".to_owned(), "Deployment Hook".to_owned())],
        &deploy_body,
    )
    .unwrap();
    assert_eq!(deploy_ev.issue_keys, vec!["PROJ-40"]);
    match deploy_ev.kind {
        GitLabWebhookKind::Deployment {
            deployment_id,
            environment_name,
            status,
            ..
        } => {
            assert_eq!(deployment_id, 55);
            assert_eq!(environment_name, "production");
            assert_eq!(status, "success");
        }
        other => panic!("unexpected kind: {other:?}"),
    }

    // 5. Issue Hook
    let issue_body = serde_json::to_vec(&json!({
        "object_kind": "issue",
        "project": { "path_with_namespace": "acme/backend" },
        "object_attributes": {
            "id": 999,
            "iid": 12,
            "title": "Login crash on Safari",
            "description": "Linked PROJ-50",
            "state": "opened",
            "action": "open",
            "url": "https://gitlab.example.com/acme/backend/-/issues/12"
        },
        "labels": [{ "title": "bug" }, { "title": "p1" }]
    }))
    .unwrap();
    let issue_ev =
        normalize_gitlab_webhook(&[("X-Gitlab-Event".to_owned(), "Issue Hook".to_owned())], &issue_body).unwrap();
    assert_eq!(issue_ev.issue_keys, vec!["PROJ-50"]);
    match issue_ev.kind {
        GitLabWebhookKind::Issue {
            iid, labels, action, ..
        } => {
            assert_eq!(iid, 12);
            assert_eq!(action, "open");
            assert_eq!(labels, vec!["bug", "p1"]);
        }
        other => panic!("unexpected kind: {other:?}"),
    }
}

#[test]
fn ci_normalizers_and_verifiers_cover_jenkins_github_gitlab_and_generic() {
    let body = b"{\"hello\":\"world\"}";
    let secret = "ci-secret-key";
    let sig = sign_hmac_sha256_hex(secret, body);

    assert!(verify_sentry_signature(secret, Some(&sig), body));
    assert!(verify_sentry_signature(secret, Some(&format!("sha256={sig}")), body));
    assert!(!verify_sentry_signature("", Some(&sig), body));
    assert!(!verify_sentry_signature(secret, Some("deadbeef"), body));

    assert!(verify_hmac_sha256_or_bearer(
        secret,
        &[("X-Hub-Signature-256".to_owned(), format!("sha256={sig}"))],
        body,
    ));
    assert!(verify_hmac_sha256_or_bearer(
        secret,
        &[("Authorization".to_owned(), format!("Bearer {secret}"))],
        body,
    ));
    assert!(!verify_hmac_sha256_or_bearer(
        "",
        &[("X-Webhook-Token".to_owned(), "".to_owned())],
        body
    ));

    // Jenkins
    let jenkins_body = serde_json::to_vec(&json!({
        "name": "payments-service",
        "environment": "staging",
        "build": {
            "number": 108,
            "status": "SUCCESS",
            "full_url": "https://jenkins.internal/job/payments/108/",
            "scm": { "branch": "origin/PROJ-70", "commit": "abc123" }
        }
    }))
    .unwrap();
    let j_ev = normalize_ci_webhook(CiProviderKind::Jenkins, &[], &jenkins_body).unwrap();
    assert_eq!(j_ev.external_id, "jenkins:payments-service:108");
    assert_eq!(j_ev.status, "success");
    assert_eq!(j_ev.status_attempt, Some(108));
    assert_eq!(j_ev.environment_name.as_deref(), Some("staging"));
    assert_eq!(j_ev.issue_keys, vec!["PROJ-70"]);

    // GitHub Actions deployment_status
    let gh_body = serde_json::to_vec(&json!({
        "repository": { "full_name": "acme/web" },
        "sender": { "login": "octocat" },
        "deployment": { "id": 500, "environment": "production", "ref": "release/PROJ-80", "sha": "f00d" },
        "deployment_status": { "id": 501, "state": "success", "target_url": "https://github.com/acme/web/deployments/500" }
    }))
    .unwrap();
    let gh_ev = normalize_ci_webhook(
        CiProviderKind::GitHubActions,
        &[("X-GitHub-Event".to_owned(), "deployment_status".to_owned())],
        &gh_body,
    )
    .unwrap();
    assert_eq!(gh_ev.external_id, "gh-deploy:500");
    assert_eq!(gh_ev.environment_name.as_deref(), Some("production"));
    assert_eq!(gh_ev.issue_keys, vec!["PROJ-80"]);
    assert_eq!(gh_ev.status_attempt, None);

    // GitLab CI deployment
    let gl_body = serde_json::to_vec(&json!({
        "object_kind": "deployment",
        "deployment_id": 91,
        "status": "failed",
        "environment": "prod",
        "ref": "hotfix/PROJ-90",
        "sha": "112233",
        "project": { "path_with_namespace": "acme/api" },
        "user": { "username": "deployer" }
    }))
    .unwrap();
    let gl_ev = normalize_ci_webhook(CiProviderKind::GitLabCi, &[], &gl_body).unwrap();
    assert_eq!(gl_ev.external_id, "gl-deploy:91");
    assert_eq!(gl_ev.status, "failed");
    assert_eq!(gl_ev.issue_keys, vec!["PROJ-90"]);
}

#[test]
fn ci_status_progress_requires_an_identifiable_attempt_and_explicit_outcome() {
    for (attempt, conclusion, expected_status) in [(Some(2), None, "completed"), (None, Some("success"), "success")] {
        let body = serde_json::to_vec(&json!({
            "repository": { "full_name": "acme/web" },
            "workflow_run": { "id": 500, "run_attempt": attempt, "status": "completed", "conclusion": conclusion }
        }))
        .unwrap();
        let event = normalize_ci_webhook(CiProviderKind::GitHubActions, &[], &body).unwrap();
        assert_eq!(event.status_attempt, attempt);
        assert_eq!(event.status, expected_status);
    }
    let jenkins = normalize_ci_webhook(
        CiProviderKind::Jenkins,
        &[],
        br#"{"name":"acme/api","build":{"number":7}}"#,
    )
    .unwrap();
    assert_eq!(jenkins.status_attempt, Some(7));
    assert_eq!(jenkins.status, "unknown");
}

#[test]
fn alert_normalizers_cover_sentry_prometheus_grafana_and_deterministic_fingerprints() {
    // 1. Sentry firing + resolved
    let sentry_firing = serde_json::to_vec(&json!({
        "action": "created",
        "data": {
            "issue": {
                "id": "SENTRY-1001",
                "title": "Panic in checkout handler",
                "culprit": "src/checkout.rs:88",
                "level": "fatal",
                "permalink": "https://sentry.io/issues/1001/"
            }
        }
    }))
    .unwrap();
    let s_ev = normalize_alert_webhook(AlertProviderKind::Sentry, &[], &sentry_firing).unwrap();
    assert_eq!(s_ev.fingerprint, "SENTRY-1001");
    assert_eq!(s_ev.status, "firing");
    assert_eq!(s_ev.severity, "critical");

    let sentry_resolved = serde_json::to_vec(&json!({
        "action": "resolved",
        "data": { "issue": { "id": "SENTRY-1001", "title": "Panic in checkout handler", "status": "resolved" } }
    }))
    .unwrap();
    let s_res = normalize_alert_webhook(AlertProviderKind::Sentry, &[], &sentry_resolved).unwrap();
    assert_eq!(s_res.status, "resolved");
    assert_eq!(s_res.fingerprint, "SENTRY-1001");

    // 2. Prometheus Alertmanager with omitted fingerprint -> deterministic SHA-256 regardless of JSON key order
    let prom_a = serde_json::to_vec(&json!({
        "status": "firing",
        "alerts": [{
            "status": "firing",
            "labels": { "alertname": "HighErrorRate", "severity": "critical", "service": "api" },
            "annotations": { "summary": "5xx spike on api", "description": "Error rate > 5%" }
        }]
    }))
    .unwrap();
    let prom_b = serde_json::to_vec(&json!({
        "status": "firing",
        "alerts": [{
            "status": "firing",
            "labels": { "service": "api", "severity": "critical", "alertname": "HighErrorRate" },
            "annotations": { "summary": "5xx spike on api", "description": "Error rate > 5%" }
        }]
    }))
    .unwrap();
    let p_a = normalize_alert_webhook(AlertProviderKind::Prometheus, &[], &prom_a).unwrap();
    let p_b = normalize_alert_webhook(AlertProviderKind::Prometheus, &[], &prom_b).unwrap();
    assert_eq!(p_a.fingerprint.len(), 64);
    assert_eq!(p_a.fingerprint, p_b.fingerprint);
    assert_eq!(p_a.severity, "critical");

    // 3. Multi-alert Prometheus batch
    let prom_batch = serde_json::to_vec(&json!({
        "status": "firing",
        "alerts": [
            { "status": "firing", "fingerprint": "fp-1", "labels": { "alertname": "A1" } },
            { "status": "resolved", "fingerprint": "fp-2", "labels": { "alertname": "A2" } }
        ]
    }))
    .unwrap();
    let batch = normalize_alert_webhook_batch(AlertProviderKind::Prometheus, &[], &prom_batch).unwrap();
    assert_eq!(batch.len(), 2);
    assert_eq!(batch[0].fingerprint, "fp-1");
    assert_eq!(batch[1].status, "resolved");

    // 4. Grafana unified & legacy
    let grafana_legacy = serde_json::to_vec(&json!({
        "state": "alerting",
        "ruleName": "Redis Memory High",
        "message": "Memory > 90%",
        "ruleUrl": "https://grafana.internal/d/redis",
        "tags": { "env": "prod", "severity": "high" }
    }))
    .unwrap();
    let g_ev = normalize_alert_webhook(AlertProviderKind::Grafana, &[], &grafana_legacy).unwrap();
    assert_eq!(g_ev.status, "firing");
    assert_eq!(g_ev.severity, "high");
    assert_eq!(g_ev.fingerprint.len(), 64);

    let mut labels = BTreeMap::new();
    labels.insert("env".to_owned(), "prod".to_owned());
    labels.insert("severity".to_owned(), "high".to_owned());
    assert_eq!(
        g_ev.fingerprint,
        compute_deterministic_fingerprint("grafana", "Redis Memory High", "Memory > 90%", &labels)
    );
}
