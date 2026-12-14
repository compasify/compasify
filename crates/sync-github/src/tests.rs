use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};

use super::*;
use crate::scan::{ISSUES, PROJECTS, SCOPE, acquire};
use crate::transport::Transport;

fn catalog() -> Value {
    serde_json::from_str(include_str!("../tests/fixtures/catalog.json")).unwrap()
}

pub(super) fn client() -> Client {
    Client::new(serde_json::from_value(catalog()["settings"].clone()).unwrap()).unwrap()
}

struct Allow(usize);

#[async_trait::async_trait]
impl Gate for Allow {
    async fn allowed(&self) -> bool {
        self.0 != 0
    }
}

#[derive(Clone)]
struct Step {
    query: &'static str,
    vars: Value,
    response: Value,
}

struct Script {
    steps: Vec<Step>,
    count: AtomicUsize,
}

impl Script {
    fn new() -> Self {
        let wire: Value = serde_json::from_str(include_str!("../tests/fixtures/wire.json")).unwrap();
        let response = |name: &str| json!({"data":{"viewer":{"id":"U_reader"},"node": wire[name]}});
        let proof = Step {
            query: SCOPE,
            vars: json!({"ids":["R_alpha","R_beta","P_backlog","P_sprint"]}),
            response: response("proof"),
        };
        let mut steps = vec![proof.clone()];
        for _ in 0..2 {
            for (id, query) in [
                ("R_alpha", ISSUES),
                ("R_beta", ISSUES),
                ("P_backlog", PROJECTS),
                ("P_sprint", PROJECTS),
            ] {
                steps.push(Step {
                    query,
                    vars: json!({"id":id,"after":null}),
                    response: response(id),
                });
            }
            steps.push(proof.clone());
        }
        Self {
            steps,
            count: AtomicUsize::new(0),
        }
    }

    async fn run(&self) -> Result<Page> {
        acquire(&client(), &Allow(1), self).await
    }
}

#[async_trait::async_trait]
impl Transport for Script {
    async fn query(&self, _: &Client, _: &dyn Gate, body: Vec<u8>, _: usize) -> Result<Vec<u8>> {
        let pos = self.count.fetch_add(1, Ordering::SeqCst);
        let step = &self.steps[pos];
        let request: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(request, json!({"query":step.query,"variables":step.vars}));
        assert!(step.query.starts_with("query ") && !step.query.contains("mutation"));
        Ok(serde_json::to_vec(&step.response).unwrap())
    }
}

#[test]
fn scope_is_explicit_pinned_and_canonical() {
    let source = client();
    assert_eq!(source.instance(), "https://github.com");
    assert_eq!(
        source.scope(),
        "viewer=U_reader;repos=R_alpha,R_beta;projects=P_backlog,P_sprint"
    );
    for ids in [
        vec![],
        vec!["R_alpha", "R_alpha"],
        vec!["P_sprint"],
        vec!["A;projects=B"],
        vec!["U_reader"],
    ] {
        let mut bad = source.0.clone();
        bad.repository_ids = ids.into_iter().map(str::to_owned).collect();
        assert_eq!(Client::new(bad).err(), Some(Failure::Configuration));
    }
    let mut bad = catalog()["settings"].clone();
    bad["endpoint"] = json!("https://example.invalid");
    assert!(serde_json::from_value::<Settings>(bad).is_err());
    assert!(PROJECTS.contains("archivedStates: [NOT_ARCHIVED, ARCHIVED]"));
    assert!(ISSUES.contains("states: [OPEN, CLOSED]"));
}

#[tokio::test]
async fn two_repositories_same_number_one_issue_in_two_projects_exact_catalog_on_replay() {
    let expected = catalog();
    let page: Page = serde_json::from_value(expected["page"].clone()).unwrap();
    for _ in 0..2 {
        let script = Script::new();
        let actual = script.run().await.unwrap();
        assert_eq!(actual, page);
        assert_eq!(actual.nodes.len(), expected["expected"].as_u64().unwrap() as usize);
        assert_eq!(script.count.load(Ordering::SeqCst), script.steps.len());
        let memberships: Vec<_> = actual.edges.iter().filter(|e| e.relation == "content").collect();
        assert_eq!(memberships.len(), 2);
        assert_ne!(memberships[0].from, memberships[1].from);
        assert!(memberships.iter().all(|m| m.to.id == "I_alpha"));
        assert!(actual.nodes.iter().all(|n| KINDS.contains(&n.key.kind.as_str())));
    }
}

#[tokio::test]
async fn denied_before_io_or_if_identity_permissions_or_public_visibility_change() {
    let script = Script::new();
    assert_eq!(acquire(&client(), &Allow(0), &script).await, Err(Failure::Denied));
    assert_eq!(script.count.load(Ordering::SeqCst), 0);
    for (step, path, value) in [
        (0, "/node/0/isPrivate", json!(true)),
        (0, "/node/0/visibility", json!("INTERNAL")),
        (0, "/node/1/viewerPermission", Value::Null),
        (0, "/node/2/public", json!(false)),
        (1, "/viewer/id", json!("U_other")),
        (1, "/node/isPrivate", json!(true)),
        (1, "/node/issues/nodes/0/comments/nodes/0/isMinimized", json!(true)),
        (3, "/node/public", json!(false)),
        (3, "/node/items/nodes/0/type", json!("REDACTED")),
        (4, "/node/items/nodes/0/content", Value::Null),
        (5, "/node/1/isDisabled", json!(true)),
        (10, "/node/0/visibility", json!("PRIVATE")),
    ] {
        let mut script = Script::new();
        *script.steps[step].response["data"].pointer_mut(path).unwrap() = value;
        assert_eq!(script.run().await, Err(Failure::Denied), "{path}");
        assert_eq!(script.count.load(Ordering::SeqCst), step + 1);
    }
}

#[tokio::test]
async fn no_partial_data_or_guessed_relationships() {
    for (step, path, value) in [
        (1, "/issues/totalCount", json!(2)),
        (1, "/issues/pageInfo/endCursor", Value::Null),
        (1, "/issues/nodes/0/labels/nodes/0/id", json!("L_unknown")),
        (1, "/issues/nodes/0/comments/totalCount", json!(101)),
        (1, "/issues/nodes/0/comments/nodes/0/issue/id", json!("I_beta")),
        (1, "/issues/nodes/0/state", json!("UNKNOWN")),
        (2, "/issues/nodes/0/id", json!("I_alpha")),
        (3, "/items/nodes/0/project/id", json!("P_sprint")),
        (3, "/items/nodes/0/content/repository/id", json!("R_beta")),
        (3, "/items/nodes/0/content/id", json!("I_outside")),
        (3, "/items/nodes/0/content/__typename", json!("PullRequest")),
        (3, "/items/nodes/0/type", json!("DRAFT_ISSUE")),
        (3, "/items/nodes/0/fieldValues/nodes/0/optionId", json!("unknown")),
        (3, "/items/nodes/0/fieldValues/nodes/0/__typename", json!("Unsupported")),
        (3, "/items/nodes/0/fieldValues/pageInfo/hasNextPage", json!(true)),
        (3, "/fields/nodes/0/options", Value::Null),
        (4, "/items/nodes/0/id", json!("PI_old")),
        (6, "/issues/nodes/0/title", json!("Changed during scan")),
        (9, "/items/nodes/0/isArchived", json!(true)),
    ] {
        let mut script = Script::new();
        *script.steps[step].response["data"]["node"].pointer_mut(path).unwrap() = value;
        assert!(script.run().await.is_err(), "{path}");
    }
    let mut script = Script::new();
    let items = &mut script.steps[3].response["data"]["node"]["items"];
    let mut duplicate = items["nodes"][0].clone();
    duplicate["id"] = json!("PI_other");
    items["nodes"].as_array_mut().unwrap().push(duplicate);
    items["totalCount"] = json!(2);
    assert_eq!(script.run().await, Err(Failure::Inconsistent));
}

#[tokio::test]
async fn graphql_errors_never_return_partial_data_or_remote_text() {
    for (kind, code) in [("RATE_LIMITED", "retry_later"), ("FORBIDDEN", "permission")] {
        let mut script = Script::new();
        script.steps[2].response["errors"] = json!([{"type":kind,"message":"private fixture details"}]);
        assert_eq!(script.run().await.unwrap_err().code(), code);
    }
    let duplicate = r#"{"data":{"viewer":{"id":"U_reader","id":"U_other"},"node":[]}}"#;
    assert!(serde_json::from_str::<wire::Response<Vec<wire::Proof>>>(duplicate).is_err());
}

#[tokio::test]
async fn opaque_cursor_is_a_variable_not_a_destination() {
    let mut script = Script::new();
    for pos in [7, 2] {
        let mut last = script.steps[pos].clone();
        let cursor = "https://example.invalid/opaque?next";
        let issues = &mut script.steps[pos].response["data"]["node"]["issues"];
        let template = issues["nodes"][0].clone();
        issues["nodes"] = Value::Array(
            (1..=25)
                .map(|n| {
                    let mut issue = template.clone();
                    issue["id"] = json!(format!("I_{}", n));
                    issue["number"] = json!(n);
                    issue
                })
                .collect(),
        );
        issues["totalCount"] = json!(26);
        issues["pageInfo"] = json!({"hasNextPage":true,"endCursor":cursor});
        last.vars["after"] = json!(cursor);
        last.response["data"]["node"]["issues"]["totalCount"] = json!(26);
        last.response["data"]["node"]["issues"]["nodes"][0]["number"] = json!(26);
        script.steps.insert(pos + 1, last);
    }
    assert_eq!(script.run().await.unwrap().nodes.len(), 35);
}
