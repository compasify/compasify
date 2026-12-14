use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};

use super::transport::{GROUP, ITEM, PROJECT, Source};
use super::*;

const GROUP_PATH: &str = "compasify-fixture";
const A: &str = "compasify-fixture/a";
const B: &str = "compasify-fixture/b";
const EPIC: &str = "gid://gitlab/WorkItem/100";
const FIRST: &str = "gid://gitlab/WorkItem/101";
const SECOND: &str = "gid://gitlab/WorkItem/102";

#[derive(Deserialize)]
struct Catalog {
    settings: Settings,
    page: Page,
    known_issue: String,
    status: String,
    expected: usize,
}

fn catalog() -> Catalog {
    serde_json::from_str(include_str!("../tests/fixtures/catalog.json")).unwrap()
}

struct GateFor(AtomicUsize);

#[async_trait::async_trait]
impl Gate for GateFor {
    async fn allowed(&self) -> bool {
        self.0
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_ok()
    }
}

struct Mock {
    rows: Value,
    calls: AtomicUsize,
    change: fn(usize, &str, &mut Value) -> Result<()>,
}

impl Mock {
    fn new() -> Self {
        Self {
            rows: serde_json::from_str(include_str!("../tests/fixtures/wire.json")).unwrap(),
            calls: AtomicUsize::new(0),
            change: |_, _, _| Ok(()),
        }
    }

    async fn read(&self) -> Result<Page> {
        Client::new(catalog().settings)?
            .acquire(&GateFor(AtomicUsize::new(19)), self)
            .await
    }
}

#[async_trait::async_trait]
impl Source for Mock {
    async fn query(&self, token: Option<&str>, document: &'static str, variable: &str) -> Result<Vec<u8>> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst);
        let expected = match variable {
            GROUP_PATH => GROUP,
            A | B => PROJECT,
            EPIC | FIRST | SECOND => ITEM,
            _ => panic!("unexpected request outside configured scope"),
        };
        assert_eq!(expected, document);
        assert_eq!(token, ((call / 6) % 3 != 1).then_some("synthetic-read-only"));
        let user = token.map(|_| json!({"id": "gid://gitlab/User/111"}));
        let mut response = json!({"data":{"currentUser":user, "row":self.rows[variable]}});
        (self.change)(call, variable, &mut response)?;
        Ok(serde_json::to_vec(&response).unwrap())
    }
}

#[test]
fn validated_immutable_scope_and_actor_are_order_independent() {
    let mut settings = catalog().settings;
    let first = Client::new(settings.clone()).unwrap();
    assert_eq!(first.instance(), "https://gitlab.com");
    assert_eq!(first.scope(), "user:111/group:7/projects:7,8");
    settings.projects.reverse();
    assert_eq!(first.scope(), Client::new(settings.clone()).unwrap().scope());
    settings.user_id += 1;
    assert_ne!(first.scope(), Client::new(settings.clone()).unwrap().scope());
    settings.projects[0].id = 8;
    assert!(Client::new(settings).is_err());
    let mut settings = catalog().settings;
    settings.projects[0].full_path = "other/project".into();
    assert!(Client::new(settings).is_err());
    let mut data: Value = serde_json::from_str(include_str!("../tests/fixtures/catalog.json")).unwrap();
    data["settings"]["site"] = json!("unapproved");
    assert!(serde_json::from_value::<Settings>(data["settings"].clone()).is_err());
}

#[tokio::test]
async fn scoped_iids_and_links_match_independent_catalog_on_replay() {
    let fixture = catalog();
    let source = Mock::new();
    let page = source.read().await.unwrap();
    assert_eq!(page.nodes.len(), fixture.expected);
    assert_eq!(page, fixture.page);
    assert_eq!(source.read().await.unwrap(), page);
    assert_eq!(source.calls.load(Ordering::SeqCst), 36);
    let known = page
        .nodes
        .iter()
        .find(|n| n.key.source_id() == fixture.known_issue)
        .unwrap();
    assert_eq!(known.fields["status"], integration_sync::Field::Text(fixture.status));
    assert_eq!(
        page.edges
            .iter()
            .filter(|e| e.relation == "parent" && e.to.id == EPIC)
            .count(),
        2
    );
}

#[tokio::test]
async fn restricted_or_unknown_material_never_reaches_a_page() {
    for (key, path, bad) in [
        (A, "/visibility", json!("private")),
        (B, "/issuesAccessLevel/stringValue", json!("PRIVATE")),
        (B, "/group/id", json!("gid://gitlab/Group/8")),
        (B, "/userPermissions/read", json!(false)),
        (SECOND, "/project/id", json!("gid://gitlab/Project/7")),
        (EPIC, "/namespace/fullPath", json!("other")),
        (EPIC, "/confidential", json!(true)),
        (EPIC, "/hidden", json!(true)),
        (FIRST, "/userPermissions/read", json!(false)),
        (FIRST, "/features/notes/notes/nodes/0/internal", json!(true)),
        (FIRST, "/features/notes/notes/nodes/0/system", json!(true)),
        (FIRST, "/features/notes/notes/nodes/0/noteableId", json!(102)),
        (SECOND, "/features/hierarchy/parent", Value::Null),
    ] {
        let mut source = Mock::new();
        *source.rows[key].pointer_mut(path).unwrap() = bad;
        assert_eq!(source.read().await, Err(Failure::Permission), "{key} {path}");
    }
}

#[tokio::test]
async fn incomplete_duplicate_unstable_and_cross_scope_data_are_not_checkpoints() {
    for (key, path, bad) in [
        (GROUP_PATH, "/workItems/pageInfo/hasNextPage", json!(true)),
        (GROUP_PATH, "/workItems/count", json!(0)),
        (A, "/workItems/nodes/0/id", json!(EPIC)),
        (B, "/workItems/nodes/0/id", json!("gid://gitlab/Epic/100")),
        (
            EPIC,
            "/features/hierarchy/children/pageInfo/hasPreviousPage",
            json!(true),
        ),
        (
            EPIC,
            "/features/hierarchy/children/nodes/1/id",
            json!("gid://gitlab/WorkItem/999"),
        ),
        (FIRST, "/features/notes/notes/count", json!(2)),
        (
            FIRST,
            "/features/labels/labels/nodes/0/title",
            json!("Inconsistent label"),
        ),
        (SECOND, "/features/labels/labels/pageInfo/hasNextPage", json!(true)),
        (
            SECOND,
            "/features/linkedItems/linkedItems/nodes/0/workItem/id",
            json!("gid://gitlab/WorkItem/999"),
        ),
        (
            SECOND,
            "/features/linkedItems/linkedItems/nodes/0/linkType",
            json!("blocks"),
        ),
        (SECOND, "/features/hierarchy/parent/id", json!(FIRST)),
        (SECOND, "/updatedAt", json!("2026-12-11T00:00:00Z")),
        (SECOND, "/iid", json!("2")),
        (EPIC, "/movedToId", json!(FIRST)),
    ] {
        let mut source = Mock::new();
        *source.rows[key].pointer_mut(path).unwrap() = bad;
        assert!(source.read().await.is_err(), "{key} {path}");
    }
    let mut source = Mock::new();
    source.rows[EPIC]["features"]["hierarchy"]
        .as_object_mut()
        .unwrap()
        .remove("parent");
    assert_eq!(source.read().await, Err(Failure::Invalid));
}

#[tokio::test]
async fn no_credential_drift_or_partial_graphql_success_even_on_last_request() {
    let mut source = Mock::new();
    source.change = |call, _, response| {
        if call == 17 {
            response["data"]["currentUser"]["id"] = json!("gid://gitlab/User/2");
        }
        Ok(())
    };
    assert_eq!(source.read().await, Err(Failure::Permission));
    let mut source = Mock::new();
    source.change = |_, _, response| {
        response["errors"] = json!([{"message":"provider details"}]);
        Ok(())
    };
    assert_eq!(source.read().await, Err(Failure::Invalid));
    let source = Mock::new();
    let client = Client::new(catalog().settings).unwrap();
    assert_eq!(
        client.acquire(&GateFor(AtomicUsize::new(2)), &source).await,
        Err(Failure::Permission)
    );
    assert_eq!(source.calls.load(Ordering::SeqCst), 2);
    let source = Mock::new();
    assert_eq!(
        client.acquire(&GateFor(AtomicUsize::new(18)), &source).await,
        Err(Failure::Permission)
    );
    assert_eq!(source.calls.load(Ordering::SeqCst), 18);
}

#[tokio::test]
async fn public_view_and_final_authenticated_view_must_match_including_nested_content() {
    let mut source = Mock::new();
    source.change = |call, _, response| {
        if call == 10 {
            response["data"]["row"]["features"]["notes"]["notes"]["nodes"][0]["body"] = json!("different");
        }
        Ok(())
    };
    assert_eq!(source.read().await, Err(Failure::Permission));
    let mut source = Mock::new();
    source.change = |call, _, response| {
        if call == 17 {
            response["data"]["row"]["title"] = json!("Concurrent edit");
        }
        Ok(())
    };
    assert_eq!(source.read().await, Err(Failure::Unstable));
    let mut source = Mock::new();
    source.change = |call, _, _| if call == 17 { Err(Failure::Timeout) } else { Ok(()) };
    assert_eq!(source.read().await, Err(Failure::Timeout));
    assert_eq!(source.calls.load(Ordering::SeqCst), 18);
    assert_eq!(source.read().await.unwrap(), catalog().page);
}

#[tokio::test]
async fn only_exact_microsecond_clocks_reach_issue_and_comment_nodes() {
    for kind in ["issue", "comment"] {
        let sample = |time: &str| {
            let mut source = Mock::new();
            if kind == "issue" {
                source.rows[A]["workItems"]["nodes"][0]["updatedAt"] = json!(time);
                source.rows[FIRST]["updatedAt"] = json!(time);
            } else {
                source.rows[FIRST]["features"]["notes"]["notes"]["nodes"][0]["updatedAt"] = json!(time);
            }
            source
        };
        assert_eq!(
            sample("2026-12-12T10:15:00.123456001Z").read().await,
            Err(Failure::Invalid),
            "{kind}"
        );
        let exact = "2026-12-12T10:15:00.123456Z";
        let page = sample(exact).read().await.unwrap();
        let stamp = Some(exact.parse().unwrap());
        assert!(page.nodes.iter().any(|n| n.key.kind == kind && n.updated_at == stamp));
    }
}
