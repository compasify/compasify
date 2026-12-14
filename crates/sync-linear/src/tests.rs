use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use integration_sync::Field;
use serde_json::{Value, json};

use super::*;

fn catalog() -> Value {
    serde_json::from_str(include_str!("../tests/fixtures/catalog.json")).unwrap()
}

fn wire() -> Value {
    serde_json::from_str(include_str!("../tests/fixtures/wire.json")).unwrap()
}

fn settings() -> Settings {
    serde_json::from_value(catalog()["settings"].take()).unwrap()
}

pub(crate) fn client() -> Client {
    Client::new(settings()).unwrap()
}

struct Allowed(AtomicUsize);

#[async_trait::async_trait]
impl Gate for Allowed {
    async fn allowed(&self) -> bool {
        self.0
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
            .is_ok()
    }
}

struct Mock {
    replies: Mutex<VecDeque<Value>>,
    requests: Mutex<Vec<Value>>,
}

impl Mock {
    fn new(responses: Vec<Value>) -> Self {
        Self {
            replies: Mutex::new(responses.into()),
            requests: Mutex::new(vec![]),
        }
    }
}

#[async_trait::async_trait]
impl Transport for Mock {
    async fn send(&self, _: &Client, _: &dyn Gate, payload: Vec<u8>) -> Result<Vec<u8>> {
        let query: Value = serde_json::from_slice(&payload).unwrap();
        assert_eq!(query["query"], include_str!("inventory.graphql"));
        self.requests.lock().unwrap().push(query["variables"].clone());
        let response = self.replies.lock().unwrap().pop_front().expect("unexpected request");
        Ok(response.to_string().into_bytes())
    }
}

async fn read(value: Value) -> Result<Page> {
    let mock = Mock::new(vec![value.clone(), value]);
    client().acquire(&Allowed(AtomicUsize::new(2 + 1)), &mock).await
}

#[tokio::test]
async fn canonical_graph_matches_the_shared_catalog_on_the_wire() {
    let fixture = catalog();
    let expected: Page = serde_json::from_value(fixture["page"].clone()).unwrap();
    let page = read(wire()).await.unwrap();
    assert_eq!(page, expected);
    assert_eq!(fixture["expected"], page.nodes.len());
    let issue = page
        .nodes
        .iter()
        .find(|n| n.key.kind == "issue" && n.key.source_id() == fixture["known_issue"])
        .unwrap();
    assert_eq!(
        issue.fields["status"],
        Field::Text(fixture["status"].as_str().unwrap().into())
    );
    let kinds = page.nodes.iter().map(|n| n.key.kind.as_str()).collect::<BTreeSet<_>>();
    assert_eq!(kinds, KINDS.iter().copied().collect());
    assert!(!serde_json::to_string(&page).unwrap().contains(&settings().token));
}

#[test]
fn credentials_do_not_define_identity_and_configuration_is_closed() {
    let mut cfg = settings();
    let second = "af9507ea-bfab-412c-b50c-000000000099";
    cfg.team_ids.insert(0, second.into());
    let a = Client::new(cfg.clone()).unwrap();
    cfg.team_ids.reverse();
    cfg.token = "another-synthetic-api-key".into();
    let b = Client::new(cfg.clone()).unwrap();
    assert_eq!(a.instance(), cfg.workspace_id);
    assert_eq!(
        a.scope(),
        format!("viewer={};teams={}", cfg.viewer_id, cfg.team_ids.join(","))
    );
    let mut changed = cfg.clone();
    changed.viewer_id = "af9507ea-bfab-412c-b50c-000000000098".into();
    assert_ne!(a.scope(), Client::new(changed).unwrap().scope());
    assert_eq!(a.scope(), b.scope());
    cfg.team_ids.push(second.into());
    assert!(matches!(Client::new(cfg), Err(Failure::Configuration)));
    for token in ["", "Bearer not-an-api-key", "invalid key example"] {
        assert!(matches!(
            Client::new(Settings {
                token: token.into(),
                ..settings()
            }),
            Err(Failure::Configuration)
        ));
    }
    for teams in [vec![], vec!["APP".into()], vec![second.to_ascii_uppercase()]] {
        assert!(matches!(
            Client::new(Settings {
                team_ids: teams,
                ..settings()
            }),
            Err(Failure::Configuration)
        ));
    }
    let mut value = catalog()["settings"].take();
    value["base_url"] = json!("https://example.invalid");
    assert!(serde_json::from_value::<Settings>(value).is_err());
}

fn split() -> (Value, Value) {
    let mut first = wire();
    let mut second = wire();
    first["data"]["team"]["issues"]["nodes"].as_array_mut().unwrap().pop();
    first["data"]["team"]["issues"]["pageInfo"] = json!({"hasNextPage":true,"endCursor":"cursor+/=="});
    second["data"]["team"]["issues"]["nodes"]
        .as_array_mut()
        .unwrap()
        .remove(0);
    (first, second)
}

#[tokio::test]
async fn cursors_are_opaque_scoped_to_the_connection_and_reset_for_the_second_scan() {
    let (first, second) = split();
    let mock = Mock::new(vec![first.clone(), second.clone(), first, second]);
    let graph = client().acquire(&Allowed(AtomicUsize::new(5)), &mock).await.unwrap();
    assert_eq!(graph, read(wire()).await.unwrap());
    let team = settings().team_ids[0].clone();
    let start = json!({"team":team, "after":null});
    let next = json!({"team":team, "after":"cursor+/=="});
    assert_eq!(
        *mock.requests.lock().unwrap(),
        vec![start.clone(), next.clone(), start, next]
    );
}

#[tokio::test]
async fn cursor_count_partial_and_inventory_drift_fail_closed() {
    let (first, mut second) = split();
    second["data"]["team"]["issues"]["pageInfo"]["endCursor"] = json!("cursor+/==");
    let mut changed = wire();
    changed["data"]["team"]["issues"]["nodes"][0]["comments"]["nodes"][0]["body"] = json!("Changed");
    for replies in [vec![first, second], vec![wire(), changed]] {
        let mock = Mock::new(replies);
        assert_eq!(
            client().acquire(&Allowed(AtomicUsize::new(3)), &mock).await,
            Err(Failure::Inconsistent)
        );
    }
    let mut missing = split().0;
    missing["data"]["team"]["issues"]["pageInfo"]["endCursor"] = Value::Null;
    assert_eq!(read(missing).await, Err(Failure::Inconsistent));
    let mut partial = wire();
    partial["data"]["team"]["issueCount"] = json!(3);
    assert_eq!(read(partial).await, Err(Failure::Inconsistent));
    for connection in [
        "members",
        "states",
        "projects",
        "labels",
        "issues/nodes/0/comments",
        "issues/nodes/0/attachments",
        "issues/nodes/0/relations",
        "issues/nodes/1/inverseRelations",
        "issues/nodes/0/labels",
        "issues/nodes/0/children",
        "projects/nodes/0/teams",
    ] {
        let mut row = wire();
        let path = format!("/data/team/{connection}/pageInfo/hasNextPage");
        *row.pointer_mut(&path).unwrap() = Value::Bool(true);
        assert_eq!(read(row).await, Err(Failure::Limit), "{connection}");
    }
}

#[tokio::test]
async fn any_graphql_error_or_missing_selected_field_invalidates_all_data() {
    for (code, expected) in [
        ("RATELIMITED", Failure::RetryLater),
        ("FORBIDDEN", Failure::Denied),
        ("UNAUTHENTICATED", Failure::Denied),
        ("UNKNOWN", Failure::Invalid),
    ] {
        let mut row = wire();
        row["errors"] = json!([{"message":"not for logs","extensions":{"code":code}}]);
        assert_eq!(read(row).await, Err(expected));
    }
    for key in [
        "parent",
        "archivedAt",
        "sharedAccess",
        "creator",
        "description",
        "attachments",
    ] {
        let mut row = wire();
        row["data"]["team"]["issues"]["nodes"][0]
            .as_object_mut()
            .unwrap()
            .remove(key);
        assert_eq!(read(row).await, Err(Failure::Invalid));
    }
    let mut reflected = wire();
    reflected["data"]["team"]["name"] = json!(settings().token);
    assert_eq!(read(reflected).await, Err(Failure::Invalid));
    let mut row = wire();
    row["data"]["team"]["issues"]["nodes"][0]["attachments"]["nodes"][0]["url"] = json!("not projected");
    assert_eq!(read(row).await, Err(Failure::Invalid));
}

#[tokio::test]
async fn local_revocation_stops_before_a_request_and_before_returning_data() {
    for n in 0..=2 {
        let mock = Mock::new(vec![wire(), wire()]);
        assert_eq!(
            client().acquire(&Allowed(AtomicUsize::new(n)), &mock).await,
            Err(Failure::Denied)
        );
        assert_eq!(mock.requests.lock().unwrap().len(), n);
    }
}

#[tokio::test]
async fn inaccessible_or_unknown_audiences_are_not_projected() {
    let other = json!("af9507ea-bfab-412c-b50c-000000000090");
    for (path, value) in [
        ("viewer/active", json!(false)),
        ("viewer/guest", json!(true)),
        ("viewer/id", other.clone()),
        ("viewer/organization/id", other.clone()),
        ("team/organization/id", other.clone()),
        ("team/id", other.clone()),
        ("team/visibility", json!("restricted")),
        ("team/visibility", json!("private")),
        ("team/viewerMembership/user/id", other.clone()),
        ("team/members/nodes/0/active", json!(false)),
        ("team/projects/nodes/0/teams/nodes/0/visibility", json!("private")),
        (
            "team/issues/nodes/0/sharedAccess/viewerHasOnlySharedAccess",
            json!(true),
        ),
        ("team/issues/nodes/0/assignee/id", other.clone()),
        ("team/issues/nodes/0/team/id", other.clone()),
        ("team/issues/nodes/0/state/id", other.clone()),
        ("team/issues/nodes/0/attachments/nodes/0/issue/id", other.clone()),
        ("team/issues/nodes/0/comments/nodes/0/user/id", other),
    ] {
        let mut row = wire();
        *row.pointer_mut(&format!("/data/{path}")).unwrap() = value;
        assert_eq!(read(row).await, Err(Failure::Denied), "{path}");
    }
}

#[tokio::test]
async fn exact_endpoints_no_dangling_labels_duplicate_ids_or_parent_cycles() {
    let mut cycle = wire();
    let rows = &mut cycle["data"]["team"]["issues"]["nodes"];
    rows[0]["parent"] = json!({"id":rows[1]["id"]});
    rows[1]["children"] = json!({"nodes":[{"id":rows[0]["id"]}],"pageInfo":{"hasNextPage":false,"endCursor":"child"}});
    assert_eq!(read(cycle).await, Err(Failure::Inconsistent));
    let mut repeated = wire();
    let rows = &mut repeated["data"]["team"]["issues"]["nodes"];
    rows[1] = rows[0].clone();
    assert_eq!(read(repeated).await, Err(Failure::Inconsistent));
    for (path, value) in [
        ("/0/labelIds", json!([])),
        ("/1/parent", Value::Null),
        ("/1/inverseRelations/nodes/0/category", json!("related")),
        ("/0/comments/nodes/1/parentId", catalog()["known_issue"].clone()),
        ("/0/labels/nodes/0/name", json!("Drift")),
    ] {
        let mut row = wire();
        *row["data"]["team"]["issues"]["nodes"].pointer_mut(path).unwrap() = value;
        assert_eq!(read(row).await, Err(Failure::Inconsistent), "{path}");
    }
}

#[tokio::test]
async fn stable_ids_survive_renames_archive_metadata_and_linked_asset_gaps() {
    let mut row = wire();
    row["data"]["team"]["issues"]["nodes"][0]["identifier"] = json!("NEW-10");
    row["data"]["team"]["issues"]["nodes"][0]["archivedAt"] = json!("2026-12-14T00:00:00Z");
    let graph = read(row.clone()).await.unwrap();
    let issue = graph
        .nodes
        .iter()
        .find(|n| n.key.id == catalog()["known_issue"])
        .unwrap();
    assert_eq!(issue.fields["key"], Field::Text("NEW-10".into()));
    assert!(matches!(issue.fields["archived_at"], Field::Time(_)));
    row["data"]["team"]["issues"]["nodes"][0]["description"] = json!("![file](https://uploads.linear.app/sample)");
    assert_eq!(read(row).await, Err(Failure::Unsupported));
}

#[tokio::test]
async fn only_exact_microsecond_clocks_reach_issue_and_team_nodes() {
    for path in ["/data/team/issues/nodes/0/updatedAt", "/data/team/updatedAt"] {
        let mut response = wire();
        *response.pointer_mut(path).unwrap() = json!("2026-12-13T09:00:00.123456001Z");
        assert_eq!(read(response.clone()).await, Err(Failure::Invalid), "{path}");
        let exact = "2026-12-13T09:00:00.123456Z";
        *response.pointer_mut(path).unwrap() = json!(exact);
        let page = read(response).await.unwrap();
        let stamp = Some(exact.parse().unwrap());
        assert_eq!(page.nodes.iter().filter(|n| n.updated_at == stamp).count(), 1);
    }
}
