use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::jobs::IndexPageEmbeddingsJob;
use app::models::{
    AiConfigScope, AiProviderConfig, AiProviderKind, Issue, IssueType, OrgRole, Organization, OrganizationMember, Page,
    PageVerificationStatus, PageVersion, PersonalApiToken, Project, ProjectMemory, ProjectRole, ProjectRoleAssignment,
    SubjectType, User,
};
use app::services::page_ai;
use laravel::db::{self, Json as DbJson};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

static MOCK_TRANSPORT_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct MockTransportGuard {
    _guard: tokio::sync::MutexGuard<'static, ()>,
}

impl MockTransportGuard {
    async fn acquire() -> Self {
        Self {
            _guard: MOCK_TRANSPORT_LOCK.lock().await,
        }
    }
}

impl Drop for MockTransportGuard {
    fn drop(&mut self) {
        page_ai::set_mock_transport(None);
    }
}

struct RagFixture {
    org: Organization,
    owner: User,
    member: User,
    project: Project,
    member_token: String,
}

async fn create_token(user: &User, name: &str) -> laravel::Result<String> {
    create_scoped_token(user, name, None).await
}

async fn create_scoped_token(user: &User, name: &str, project_ids: Option<Vec<u64>>) -> laravel::Result<String> {
    let raw = format!("jc_test_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(raw.as_bytes()));
    create!(PersonalApiToken {
        user_id: user.id,
        name,
        token_prefix: &raw[..12],
        token_hash: &hash,
        scopes: DbJson(vec![
            "read".to_owned(),
            "write".to_owned(),
            "read:docs".to_owned(),
            "write:docs".to_owned()
        ]),
        project_ids: project_ids.map(DbJson),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    Ok(raw)
}

async fn setup_fixture(app: &Application) -> laravel::Result<RagFixture> {
    let owner = User::factory().super_admin().create().await?;
    let member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "RAG AI Org", Some("rag-ai-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "RAG", "name": "RAG Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("RAG"))
        .await?
        .unwrap();
    let dev_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: dev_role.id,
        subject_type: SubjectType::User,
        subject_id: member.id,
    })
    .await?;

    let member_token = create_token(&member, "member-rag-tok").await?;
    Ok(RagFixture {
        org,
        owner,
        member,
        project,
        member_token,
    })
}

fn deterministic_vec(text: &str) -> Vec<f64> {
    let lower = text.to_ascii_lowercase();
    let k8s = if lower.contains("kubernetes") || lower.contains("deploy") {
        1.0
    } else {
        0.0
    };
    let phoenix = if lower.contains("phoenix") { 1.0 } else { 0.0 };
    let other = if k8s == 0.0 && phoenix == 0.0 { 1.0 } else { 0.0 };
    vec![k8s, phoenix, other, 0.0]
}

fn install_mock_ai(chat_calls: Arc<AtomicUsize>) {
    page_ai::set_mock_transport(Some(Arc::new(move |url, body| {
        if url.ends_with("/api/embed") || url.ends_with("/embeddings") {
            let inputs = body["input"].as_array().cloned().unwrap_or_default();
            let embeddings: Vec<Vec<f64>> = inputs
                .iter()
                .map(|v| deterministic_vec(v.as_str().unwrap_or("")))
                .collect();
            return Ok(json!({ "embeddings": embeddings }));
        }

        if url.ends_with("/api/chat") || url.ends_with("/chat/completions") {
            chat_calls.fetch_add(1, Ordering::SeqCst);
            let user_prompt = body["messages"][1]["content"].as_str().unwrap_or("");
            if user_prompt.contains("Return valid JSON only.") && user_prompt.contains("Diff:") {
                return Ok(json!({
                    "message": {
                        "content": json!({
                            "summary": "Added rollback verification step.",
                            "highlights": ["Added step 2 for rollback check"]
                        }).to_string()
                    }
                }));
            }
            if user_prompt.contains("Return valid JSON only.") {
                return Ok(json!({
                    "message": {
                        "content": json!({
                            "summary": "Kubernetes deployment runbook summary.",
                            "bullets": ["Verify cluster health", "Run canary rollout"],
                            "action_items": ["Confirm alerts stay green"]
                        }).to_string()
                    }
                }));
            }
            if user_prompt.contains("Context Pack")
                || user_prompt.contains("Extract concise")
                || body["messages"][0]["content"]
                    .as_str()
                    .unwrap_or("")
                    .contains("Project Memory")
            {
                return Ok(json!({
                    "message": {
                        "content": "- Always run canary rollout before full Kubernetes deployment."
                    }
                }));
            }

            // Grounded Q&A response echoing the first citation marker present in context chunks
            let first_cite = user_prompt
                .split("citation=\"")
                .nth(1)
                .and_then(|s| s.split('"').next())
                .unwrap_or("[Kubernetes Official Guide#rollout]");
            let answer = if user_prompt.contains("Project Phoenix Alpha") {
                format!("Project Phoenix Alpha is documented in {first_cite}.")
            } else {
                format!("Follow the official rollout procedure per {first_cite}.")
            };
            return Ok(json!({ "message": { "content": answer } }));
        }

        Err(format!("Unexpected mock AI endpoint: {url}"))
    })));
}

#[derive(db::FromRow)]
struct EmbeddingCountRow {
    cnt: Option<i64>,
    dim: Option<i32>,
}

#[laravel::test]
async fn permission_safe_rag_blocks_private_page_and_returns_ungrounded_with_zero_llm_calls(
    app: Application,
) -> laravel::Result<()> {
    let _guard = MockTransportGuard::acquire().await;
    let chat_calls = Arc::new(AtomicUsize::new(0));
    install_mock_ai(Arc::clone(&chat_calls));

    let f = setup_fixture(&app).await?;

    // Configure Org AI provider (Ollama local endpoint) & verify API key never leaks in response
    let cfg_res: Value = app
        .patch("/organizations/settings/ai")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "enabled": true,
            "provider": "ollama",
            "base_url": "http://127.0.0.1:11434",
            "chat_model": "llama3.1",
            "embedding_model": "nomic-embed-text",
            "api_key": "super-secret-ollama-key",
            "allow_local_endpoint": true
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(cfg_res["aiConfig"]["enabled"], json!(true));
    assert_eq!(cfg_res["aiConfig"]["has_api_key"], json!(true));
    assert!(!cfg_res.to_string().contains("super-secret-ollama-key"));

    // SSRF Guard: cloud metadata IP must still be rejected even with allow_local_endpoint = true
    app.patch("/organizations/settings/ai")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "enabled": true,
            "provider": "ollama",
            "base_url": "http://169.254.169.254/latest/meta-data",
            "chat_model": "llama3.1",
            "allow_local_endpoint": true
        }))
        .await
        .assert_status(422);

    // 1. Admin creates Private page containing "Project Phoenix Alpha"
    let private_page_res: Value = app
        .post("/docs")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "title": "Project Phoenix Alpha Vault",
            "access": "private",
            "content_markdown": "# Project Phoenix Alpha\n\n## Overview\n\nProject Phoenix Alpha is a top-secret zero-trust key rotation vault."
        }))
        .await
        .assert_status(201)
        .json();
    let private_page_id = private_page_res["id"].as_u64().unwrap();

    // 2. Create two public pages on Kubernetes Deployment (one Unverified, one Verified Official)
    let unverified_k8s_res: Value = app
        .post(format!("/projects/{}/docs", f.project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "title": "Kubernetes Deployment Draft",
            "content_markdown": "# Kubernetes Deployment\n\n## Rollout\n\nKubernetes deployment notes and rollout checklist."
        }))
        .await
        .assert_status(201)
        .json();
    let unverified_id = unverified_k8s_res["id"].as_u64().unwrap();

    let verified_k8s_res: Value = app
        .post(format!("/projects/{}/docs", f.project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "title": "Kubernetes Official Guide",
            "content_markdown": "# Kubernetes Deployment\n\n## Rollout\n\nKubernetes deployment notes and rollout checklist."
        }))
        .await
        .assert_status(201)
        .json();
    let verified_id = verified_k8s_res["id"].as_u64().unwrap();
    let mut verified_model = Page::find_or_fail(verified_id).await?;
    update!(verified_model {
        verification_status: PageVerificationStatus::Verified,
        verified_at: Some(laravel::now()),
    })
    .await?;

    // Index all 3 pages explicitly via IndexPageEmbeddingsJob
    for pid in [private_page_id, unverified_id, verified_id] {
        page_ai::index_page(pid).await?;
    }
    // Also exercise Queueable job handle directly
    (IndexPageEmbeddingsJob { page_id: verified_id }).handle().await?;

    let priv_pid = private_page_id as i64;
    let emb_row =
        db::query!("SELECT COUNT(*) AS cnt, MAX(embedding_dim) AS dim FROM page_embeddings WHERE page_id = {priv_pid}")
            .select_one_as::<EmbeddingCountRow>()
            .await?
            .unwrap();
    assert!(emb_row.cnt.unwrap_or(0) >= 1);
    assert_eq!(emb_row.dim, Some(4));

    // 3. MANDATORY PERMISSION-SAFE RAG:
    // Regular user asks "Project Phoenix Alpha là gì?" -> MUST return grounded: false, citations: [], ZERO LLM call & ZERO leak!
    let calls_before = chat_calls.load(Ordering::SeqCst);
    for res in [
        app.post("/docs/ai/ask")
            .acting_as(&f.member)
            .header("accept", "application/json")
            .json(json!({ "query": "Project Phoenix Alpha là gì?" }))
            .await
            .assert_ok()
            .json(),
        app.post("/api/v1/docs/ai/ask")
            .token(&f.member_token)
            .json(json!({ "query": "Project Phoenix Alpha là gì?" }))
            .await
            .assert_ok()
            .json(),
    ] {
        assert_eq!(res["grounded"], json!(false));
        assert_eq!(res["citations"].as_array().unwrap().len(), 0);
        assert_eq!(res["hits_count"], json!(0));
        assert!(!res["answer"].as_str().unwrap().contains("Phoenix"));
        assert!(!res["answer"].as_str().unwrap().contains("zero-trust"));
    }
    assert_eq!(
        chat_calls.load(Ordering::SeqCst),
        calls_before,
        "LLM must NOT be invoked when only Private pages match"
    );

    // Owner (who CAN view the Private page) gets grounded answer with citation
    let owner_phoenix: Value = app
        .post("/docs/ai/ask")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "query": "Project Phoenix Alpha là gì?" }))
        .await
        .assert_ok()
        .json();
    assert_eq!(owner_phoenix["grounded"], json!(true));
    assert_eq!(owner_phoenix["citations"][0]["page_id"], private_page_id);

    Ok(())
}

#[laravel::test]
async fn verified_boost_dim_isolation_and_ai_actions(app: Application) -> laravel::Result<()> {
    let _guard = MockTransportGuard::acquire().await;
    let chat_calls = Arc::new(AtomicUsize::new(0));
    install_mock_ai(chat_calls);

    let f = setup_fixture(&app).await?;
    app.patch("/organizations/settings/ai")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "enabled": true,
            "provider": "ollama",
            "base_url": "http://127.0.0.1:11434",
            "chat_model": "llama3.1",
            "embedding_model": "nomic-embed-text",
            "allow_local_endpoint": true
        }))
        .await
        .assert_ok();

    let unverified_k8s_res: Value = app
        .post(format!("/projects/{}/docs", f.project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "title": "Kubernetes Deployment Draft",
            "content_markdown": "# Kubernetes Deployment\n\n## Rollout\n\nKubernetes deployment notes and rollout checklist."
        }))
        .await
        .assert_status(201)
        .json();
    let unverified_id = unverified_k8s_res["id"].as_u64().unwrap();

    let verified_k8s_res: Value = app
        .post(format!("/projects/{}/docs", f.project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "title": "Kubernetes Official Guide",
            "content_markdown": "# Kubernetes Deployment\n\n## Rollout\n\nKubernetes deployment notes and rollout checklist."
        }))
        .await
        .assert_status(201)
        .json();
    let verified_id = verified_k8s_res["id"].as_u64().unwrap();
    let mut verified_model = Page::find_or_fail(verified_id).await?;
    update!(verified_model {
        verification_status: PageVerificationStatus::Verified,
        verified_at: Some(laravel::now()),
    })
    .await?;

    for pid in [unverified_id, verified_id] {
        page_ai::index_page(pid).await?;
    }

    // 4. Verified Official Boost: Verified Official page outranks unverified page on identical content
    let hits = page_ai::hybrid_search(&f.member, f.org.id, "Kubernetes rollout", None, None, false, None, 10)
        .await
        .expect("hybrid_search succeeds");
    assert!(hits.len() >= 2);
    assert_eq!(
        hits[0].page_id, verified_id,
        "Verified Official page must outrank unverified page: {hits:?}"
    );
    assert_eq!(hits[0].verification_status, "verified");

    let ask_k8s: Value = app
        .post("/docs/ai/ask")
        .acting_as(&f.member)
        .header("accept", "application/json")
        .json(json!({ "query": "How do we run Kubernetes rollout?" }))
        .await
        .assert_ok()
        .json();
    assert_eq!(ask_k8s["grounded"], json!(true));
    assert_eq!(ask_k8s["citations"][0]["page_id"], verified_id);
    assert_eq!(ask_k8s["citations"][0]["verification_status"], "verified");

    // 5. Dimension mismatch isolation: inject an 8-dim stale embedding on unverified_id -> search does NOT error
    let unv_pid = unverified_id as i64;
    db::query!(
        "UPDATE page_embeddings SET embedding = ARRAY[1,0,0,0,0,0,0,0]::double precision[], embedding_dim = 8 WHERE page_id = {unv_pid}"
    )
    .update()
    .await?;
    let hits_after_dim = page_ai::hybrid_search(&f.member, f.org.id, "Kubernetes rollout", None, None, false, None, 10)
        .await
        .expect("dimension mismatch must be safely ignored");
    assert_eq!(hits_after_dim[0].page_id, verified_id);

    // 6. Summarize Page, Summarize Version Diff, and Context Pack -> ProjectMemory
    let sum_res: Value = app
        .post(format!("/docs/{verified_id}/ai/summarize"))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .json(json!({}))
        .await
        .assert_ok()
        .json();
    assert_eq!(sum_res["page_id"], verified_id);
    assert_eq!(sum_res["bullets"].as_array().unwrap().len(), 2);

    // Update verified_id to create a second version so summarize-diff has v1 -> v2
    let refreshed = Page::find_or_fail(verified_id).await?;
    app.patch(format!("/docs/{verified_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "content_json": {
                "type": "doc",
                "content": [
                    { "type": "heading", "attrs": { "level": 1 }, "content": [{ "type": "text", "text": "Kubernetes Deployment" }] },
                    { "type": "paragraph", "content": [{ "type": "text", "text": "Step 1: Canary rollout." }] },
                    { "type": "paragraph", "content": [{ "type": "text", "text": "Step 2: Rollback verification check." }] }
                ]
            },
            "expected_version": refreshed.content_version
        }))
        .await
        .assert_ok();
    app.post(format!("/docs/{verified_id}/versions"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "version_name": "v2" }))
        .await
        .assert_status(201);

    let versions = PageVersion::query()
        .filter(PageVersion::page_id.eq(verified_id))
        .order_by(PageVersion::version_number.asc())
        .get()
        .await?;
    assert!(versions.len() >= 2);
    let diff_res: Value = app
        .post(format!("/docs/{verified_id}/ai/summarize-diff"))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .json(json!({
            "from_version": versions[0].id,
            "to_version": versions.last().unwrap().id
        }))
        .await
        .assert_ok()
        .json();
    assert!(diff_res["summary"].as_str().unwrap().contains("rollback"));

    let pack_res: Value = app
        .post(format!("/docs/{verified_id}/ai/context-pack"))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .json(json!({ "category": "architecture" }))
        .await
        .assert_status(201)
        .json();
    assert_eq!(pack_res["source_ref"], format!("doc:{verified_id}"));
    assert_eq!(pack_res["created"], json!(true));
    assert!(
        ProjectMemory::query()
            .filter(
                ProjectMemory::project_id.eq(f.project.id) & ProjectMemory::source_ref.eq(format!("doc:{verified_id}"))
            )
            .exists()
            .await?
    );

    // 6b. API v1 KB deflection respects project-scoped PATs (allows matching project, isolates other projects)
    app.post("/projects")
        .acting_as(&f.owner)
        .json(json!({ "key": "RAG2", "name": "RAG Other Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let rag2 = Project::first_where(Project::organization_id.eq(f.org.id) & Project::key.eq("RAG2"))
        .await?
        .unwrap();
    let dev_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(f.org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: rag2.id,
        project_role_id: dev_role.id,
        subject_type: SubjectType::User,
        subject_id: f.member.id,
    })
    .await?;
    let scoped_rag_tok = create_scoped_token(&f.member, "rag-only-tok", Some(vec![f.project.id])).await?;
    let scoped_other_tok = create_scoped_token(&f.member, "rag2-only-tok", Some(vec![rag2.id])).await?;

    let deflect_allowed: Value = app
        .post("/api/v1/docs/ai/deflect")
        .token(&scoped_rag_tok)
        .json(json!({ "title": "Kubernetes rollout" }))
        .await
        .assert_ok()
        .json();
    let deflect_ids: Vec<u64> = deflect_allowed["suggestions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["page_id"].as_u64())
        .collect();
    assert!(deflect_ids.contains(&verified_id));

    let deflect_isolated: Value = app
        .post("/api/v1/docs/ai/deflect")
        .token(&scoped_other_tok)
        .json(json!({ "title": "Kubernetes rollout" }))
        .await
        .assert_ok()
        .json();
    assert!(deflect_isolated["suggestions"].as_array().unwrap().is_empty());

    // 7. Model-change invalidation: changing embedding_model clears stale-model rows
    app.patch("/organizations/settings/ai")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "embedding_model": "bge-m3" }))
        .await
        .assert_ok();
    let org_id = f.org.id as i64;
    let old_model_count = db::query!(
        "SELECT COUNT(*) AS cnt, MAX(embedding_dim) AS dim FROM page_embeddings WHERE organization_id = {org_id} AND model_name = 'nomic-embed-text'"
    )
    .select_one_as::<EmbeddingCountRow>()
    .await?
    .unwrap();
    assert_eq!(old_model_count.cnt.unwrap_or(0), 0);

    Ok(())
}

#[laravel::test]
async fn local_openai_compatible_loopback_provider_works_without_internet(app: Application) -> laravel::Result<()> {
    let _guard = MockTransportGuard::acquire().await;
    page_ai::set_mock_transport(None);

    let f = setup_fixture(&app).await?;

    // Spin up real loopback TCP HTTP server simulating local Ollama / vLLM / OpenAI-compatible endpoint
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let (shutdown_tx, mut shutdown_rx) = tokio::sync::oneshot::channel::<()>();

    let server_handle = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut shutdown_rx => break,
                accepted = listener.accept() => {
                    let Ok((mut socket, _)) = accepted else {
                        break;
                    };
                    let mut buf = vec![0_u8; 16384];
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let resp_body = if req.contains("POST /v1/embeddings") {
                        json!({
                            "data": [{ "index": 0, "embedding": [0.9, 0.1, 0.2, 0.3] }]
                        })
                        .to_string()
                    } else {
                        json!({
                            "choices": [{
                                "message": {
                                    "content": "Local loopback answer citing [Loopback Runbook]."
                                }
                            }]
                        })
                        .to_string()
                    };
                    let http_resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        resp_body.len(),
                        resp_body
                    );
                    let _ = socket.write_all(http_resp.as_bytes()).await;
                    let _ = socket.shutdown().await;
                }
            }
        }
    });

    app.patch("/organizations/settings/ai")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "enabled": true,
            "provider": "openai_compatible",
            "base_url": format!("http://127.0.0.1:{port}/v1"),
            "chat_model": "qwen2.5:7b",
            "embedding_model": "bge-small",
            "allow_local_endpoint": true
        }))
        .await
        .assert_ok();

    let test_res: Value = app
        .post("/organizations/settings/ai/test")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({}))
        .await
        .assert_ok()
        .json();
    assert_eq!(test_res["ok"], json!(true));
    assert_eq!(test_res["chat_ok"], json!(true));
    assert_eq!(test_res["embedding_ok"], json!(true));

    // Create a visible page so ask_ai hits local provider over real loopback socket
    app.post("/docs")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "title": "Loopback Runbook",
            "content_markdown": "# Loopback Runbook\n\nAir-gapped deployment guide for offline clusters."
        }))
        .await
        .assert_status(201);

    let ask_res: Value = app
        .post("/docs/ai/ask")
        .acting_as(&f.member)
        .header("accept", "application/json")
        .json(json!({ "query": "air-gapped deployment" }))
        .await
        .assert_ok()
        .json();
    assert_eq!(ask_res["grounded"], json!(true));
    assert!(ask_res["answer"].as_str().unwrap().contains("Local loopback answer"));

    let _ = shutdown_tx.send(());
    let _ = server_handle.await;
    Ok(())
}

#[laravel::test]
async fn ai_provider_draft_probe_and_model_listing_enforce_ssrf_and_origin_guards(
    app: Application,
) -> laravel::Result<()> {
    let _guard = MockTransportGuard::acquire().await;
    page_ai::set_mock_transport(None);

    let f = setup_fixture(&app).await?;

    // Empty probe without saved config returns 422.
    app.post("/organizations/settings/ai/test")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_status(422);
    app.post("/organizations/settings/ai/models")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({}))
        .await
        .assert_status(422);

    // Non-admin member is forbidden from org & system model listing.
    app.post("/organizations/settings/ai/models")
        .acting_as(&f.member)
        .header("accept", "application/json")
        .json(json!({ "provider": "openai" }))
        .await
        .assert_status(403);
    app.post("/admin/settings/ai/models")
        .acting_as(&f.member)
        .header("accept", "application/json")
        .json(json!({ "provider": "openai" }))
        .await
        .assert_status(403);

    // Verify SSRF policy auto-allowlists configured hostname only when allow_local_endpoint is enabled.
    let strict_policy = page_ai::build_ssrf_policy_for_config(
        app::models::AiProviderKind::OpenaiCompatible,
        false,
        "https://ai.example.com/v1/models",
        &[],
    );
    assert!(!strict_policy.is_allowlisted_host("ai.example.com"));
    let local_policy = page_ai::build_ssrf_policy_for_config(
        app::models::AiProviderKind::OpenaiCompatible,
        true,
        "https://ai.example.com/v1/models",
        &[],
    );
    assert!(local_policy.is_allowlisted_host("ai.example.com"));

    let recorded = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let recorded_srv = Arc::clone(&recorded);
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let (shutdown_tx, mut shutdown_rx) = tokio::sync::oneshot::channel::<()>();

    let server_handle = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut shutdown_rx => break,
                accepted = listener.accept() => {
                    let Ok((mut socket, _)) = accepted else {
                        break;
                    };
                    let mut buf = vec![0_u8; 16384];
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                    recorded_srv.lock().unwrap().push(req.clone());
                    let resp_body = if req.starts_with("GET /v1/models ") {
                        json!({
                            "data": [
                                { "id": "qwen2.5:14b", "owned_by": "vllm" },
                                { "id": "bge-m3" },
                                { "id": "qwen2.5:14b", "owned_by": "dup" }
                            ]
                        })
                        .to_string()
                    } else if req.starts_with("GET /api/tags ") {
                        json!({
                            "models": [
                                { "name": "llama3.2:latest" },
                                { "model": "nomic-embed-text" }
                            ]
                        })
                        .to_string()
                    } else {
                        json!({
                            "choices": [{ "message": { "content": "OK" } }]
                        })
                        .to_string()
                    };
                    let http_resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        resp_body.len(),
                        resp_body
                    );
                    let _ = socket.write_all(http_resp.as_bytes()).await;
                    let _ = socket.shutdown().await;
                }
            }
        }
    });

    // Draft SSRF & cloud metadata rejections before saving.
    app.post("/organizations/settings/ai/models")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "provider": "openai_compatible",
            "base_url": format!("http://127.0.0.1:{port}/v1"),
            "allow_local_endpoint": false
        }))
        .await
        .assert_status(422);
    app.post("/organizations/settings/ai/models")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "provider": "openai_compatible",
            "base_url": "http://169.254.169.254/v1",
            "allow_local_endpoint": true
        }))
        .await
        .assert_status(422);

    // Unsaved draft fetches OpenAI-compatible models without persisting the draft key.
    let draft_models_resp = app
        .post("/organizations/settings/ai/models")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "provider": "openai_compatible",
            "base_url": format!("http://127.0.0.1:{port}/v1"),
            "api_key": "sk-draft-probe-123",
            "allow_local_endpoint": true
        }))
        .await;
    draft_models_resp.assert_ok();
    assert!(
        draft_models_resp
            .header("cache-control")
            .is_some_and(|v| v.contains("no-store"))
    );
    let draft_models: Value = draft_models_resp.json();
    assert!(!draft_models.to_string().contains("sk-draft-probe-123"));
    assert_eq!(
        draft_models["models"],
        json!([
            { "id": "bge-m3" },
            { "id": "qwen2.5:14b", "owned_by": "vllm" }
        ])
    );

    let after_draft: Value = app
        .get("/organizations/settings/ai")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(after_draft["aiConfig"]["has_api_key"], json!(false));

    // Save config, then verify draft test overrides allow_local_endpoint and chat_model while reusing same-origin key.
    app.patch("/organizations/settings/ai")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "enabled": true,
            "provider": "openai_compatible",
            "base_url": format!("http://127.0.0.1:{port}/v1"),
            "chat_model": "qwen",
            "api_key": "sk-saved-origin-key",
            "allow_local_endpoint": true
        }))
        .await
        .assert_ok();

    app.post("/organizations/settings/ai/test")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "allow_local_endpoint": false }))
        .await
        .assert_status(422);

    let draft_test: Value = app
        .post("/organizations/settings/ai/test")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "chat_model": "qwen2.5:14b" }))
        .await
        .assert_ok()
        .json();
    assert_eq!(draft_test["ok"], json!(true));
    assert_eq!(draft_test["chat_ok"], json!(true));

    let still_saved: Value = app
        .get("/organizations/settings/ai")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(still_saved["aiConfig"]["chat_model"], json!("qwen"));

    // Changing origin or provider without supplying/clearing API key is rejected to prevent silent key exfiltration.
    app.post("/organizations/settings/ai/models")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "provider": "openai_compatible",
            "base_url": format!("http://127.0.0.2:{port}/v1"),
            "allow_local_endpoint": true
        }))
        .await
        .assert_status(422);

    // Clearing key allows probing native Ollama /api/tags without leaking the saved OpenAI-compatible key.
    let ollama_models: Value = app
        .post("/organizations/settings/ai/models")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "provider": "ollama",
            "base_url": format!("http://127.0.0.1:{port}"),
            "clear_api_key": true,
            "allow_local_endpoint": true
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(
        ollama_models["models"],
        json!([
            { "id": "llama3.2:latest" },
            { "id": "nomic-embed-text" }
        ])
    );

    {
        let log = recorded.lock().unwrap();
        assert_eq!(log.len(), 3);
        assert!(
            log[0]
                .to_ascii_lowercase()
                .contains("authorization: bearer sk-draft-probe-123")
        );
        assert!(
            log[1]
                .to_ascii_lowercase()
                .contains("authorization: bearer sk-saved-origin-key")
        );
        assert!(log[1].contains("qwen2.5:14b"));
        assert!(log[2].starts_with("GET /api/tags "));
        assert!(!log[2].contains("sk-saved-origin-key"));
    }

    // System scope Anthropic model listing via mock transport parses display_name into label.
    page_ai::set_mock_transport(Some(Arc::new(|url, _body| {
        if url == "https://api.anthropic.com/v1/models" {
            Ok(json!({
                "data": [{ "id": "claude-3-5-sonnet-latest", "display_name": "Claude 3.5 Sonnet" }]
            }))
        } else {
            Err(format!("Unexpected URL: {url}"))
        }
    })));
    let sys_models: Value = app
        .post("/admin/settings/ai/models")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "provider": "anthropic",
            "api_key": "sk-ant-draft"
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(
        sys_models["models"],
        json!([{ "id": "claude-3-5-sonnet-latest", "label": "Claude 3.5 Sonnet" }])
    );

    let _ = shutdown_tx.send(());
    let _ = server_handle.await;
    Ok(())
}

#[laravel::test]
async fn ai_drafts_an_issue_without_saving_it(app: Application) -> laravel::Result<()> {
    let _guard = MockTransportGuard::acquire().await;
    let fixture = setup_fixture(&app).await?;
    let url = format!("/projects/{}/ai/issue-draft", fixture.project.id);
    let png = "data:image/png;base64,iVBORw0KGgo=";

    app.post(&url)
        .acting_as(&fixture.member)
        .json(json!({ "text": "Checkout returns 500" }))
        .await
        .assert_status(503);

    create!(AiProviderConfig {
        scope: AiConfigScope::Organization,
        organization_id: Some(fixture.org.id),
        provider: AiProviderKind::Ollama,
        chat_model: Some("vision-model".to_owned()),
        allow_local_endpoint: true,
        enabled: true,
    })
    .await?;
    page_ai::set_mock_transport(Some(Arc::new(|_, body| {
        let prompt = body["messages"][1]["content"].as_str().unwrap_or("");
        assert!(prompt.contains("Checkout returns 500") && prompt.contains("Bug"));
        assert_eq!(body["messages"][1]["images"][0], "iVBORw0KGgo=");
        let issue = json!({
            "summary": "Checkout fails\nwith HTTP 500",
            "type": "bug",
            "priority": "Not a priority",
            "labels": ["checkout", "a,b"],
            "description": "### What happens\n\nThe page shows an error."
        });
        Ok(json!({ "message": { "content": format!("```json\n{issue}\n```") } }))
    })));

    let draft = app
        .post(&url)
        .acting_as(&fixture.member)
        .json(json!({ "text": "Checkout returns 500", "image": png }))
        .await
        .assert_ok()
        .json();
    let bug = IssueType::first_where(IssueType::organization_id.eq(fixture.org.id) & IssueType::slug.eq("bug"))
        .await?
        .unwrap();
    assert_eq!(draft["summary"], "Checkout fails with HTTP 500");
    assert_eq!(draft["issue_type_id"], bug.id);
    assert_eq!(draft["priority_id"], Value::Null);
    assert_eq!(draft["labels"], json!(["checkout", "a b"]));
    assert_eq!(Issue::query().count().await?, 0);

    for body in [
        json!({ "text": "  " }),
        json!({ "text": "x".repeat(12_001) }),
        json!({ "image": "data:image/svg+xml;base64,PHN2Zz4=" }),
        json!({ "image": "data:image/png;base64,PHN2Zz4=" }),
    ] {
        app.post(&url)
            .acting_as(&fixture.member)
            .header("Accept", "application/json")
            .json(body)
            .await
            .assert_unprocessable();
    }
    let stranger = User::factory().create().await?;
    app.post(&url)
        .acting_as(&stranger)
        .header("Accept", "application/json")
        .json(json!({ "text": "Checkout returns 500" }))
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn ai_suggests_issues_from_a_page_and_a_page_from_an_issue(app: Application) -> laravel::Result<()> {
    let _guard = MockTransportGuard::acquire().await;
    let fixture = setup_fixture(&app).await?;
    create!(AiProviderConfig {
        scope: AiConfigScope::Organization,
        organization_id: Some(fixture.org.id),
        provider: AiProviderKind::Ollama,
        chat_model: Some("text-model".to_owned()),
        allow_local_endpoint: true,
        enabled: true,
    })
    .await?;
    let page: Value = app
        .post(format!("/projects/{}/docs", fixture.project.id))
        .acting_as(&fixture.member)
        .header("Accept", "application/json")
        .json(json!({ "title": "Sign-in plan", "content_markdown": "Lock the account after five failures." }))
        .await
        .assert_status(201)
        .json();
    let drafts_url = format!("/docs/{}/ai/issue-drafts", page["id"]);

    page_ai::set_mock_transport(Some(Arc::new(|_, body| {
        let prompt = body["messages"][1]["content"].as_str().unwrap_or("");
        assert!(prompt.contains("# Sign-in plan") && prompt.contains("after five failures"));
        let reply = json!({ "issues": [
            { "summary": "Lock accounts after five failures", "type": "bug", "description": "Five in a row." },
            { "summary": " " },
        ]});
        Ok(json!({ "message": { "content": reply.to_string() } }))
    })));
    let drafts: Value = app
        .post(&drafts_url)
        .acting_as(&fixture.member)
        .json(json!({ "project_id": fixture.project.id }))
        .await
        .assert_ok()
        .json();
    assert_eq!(drafts["is_cut"], false);
    assert_eq!(drafts["issues"].as_array().unwrap().len(), 1);
    assert_eq!(drafts["issues"][0]["summary"], "Lock accounts after five failures");
    assert_eq!(Issue::query().count().await?, 0);

    let created: Value = app
        .post(format!("/docs/{}/convert-to-issue", page["id"]))
        .acting_as(&fixture.member)
        .header("Accept", "application/json")
        .json(json!({ "project_id": fixture.project.id, "summary": "Lock accounts after five failures" }))
        .await
        .assert_status(201)
        .json();
    let issue_id = created["issue_id"].as_u64().unwrap();
    for (text, is_internal) in [("Five, not three.", false), ("Customer is angry.", true)] {
        create!(app::models::Comment {
            issue_id,
            author_id: fixture.member.id,
            is_internal,
            body_json: json!({ "type": "doc", "content": [] }),
            body_text: text,
        })
        .await?;
    }
    page_ai::set_mock_transport(Some(Arc::new(|_, body| {
        let prompt = body["messages"][1]["content"].as_str().unwrap_or("");
        assert!(prompt.contains("Five, not three.") && !prompt.contains("Customer is angry."));
        Ok(json!({ "message": { "content": "# Account lockout\n\n## Context\n\nFive failures." } }))
    })));
    let doc_url = format!("/issues/{issue_id}/ai/doc-draft");
    let doc: Value = app.post(&doc_url).acting_as(&fixture.member).await.assert_ok().json();
    assert_eq!(doc["title"], "Account lockout");
    assert_eq!(doc["content_markdown"], "## Context\n\nFive failures.");

    let stranger = User::factory().create().await?;
    app.post(&drafts_url)
        .acting_as(&stranger)
        .header("Accept", "application/json")
        .json(json!({ "project_id": fixture.project.id }))
        .await
        .assert_not_found();
    app.post(&doc_url)
        .acting_as(&stranger)
        .header("Accept", "application/json")
        .await
        .assert_not_found();
    Ok(())
}
