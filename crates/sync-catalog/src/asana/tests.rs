use super::*;
use crate::container::tests::{replay, twice};
use crate::fixture::scan;
use integration_sync::Field;
use serde_json::{Value, json};

fn sample() -> (Client, Vec<Value>, Page) {
    let catalog: Value = serde_json::from_str(include_str!("../../tests/fixtures/asana/catalog.json")).unwrap();
    let wire = serde_json::from_str(include_str!("../../tests/fixtures/asana/wire.json")).unwrap();
    let client = Client::new(serde_json::from_value(catalog["settings"].clone()).unwrap()).unwrap();
    (client, wire, serde_json::from_value(catalog["page"].clone()).unwrap())
}

#[tokio::test]
async fn project_overlap_and_inherited_memberships_survive_replay() {
    let (client, mut wire, golden) = sample();
    let mut interrupted = wire.clone();
    interrupted[6]["status"] = json!(503);
    assert_eq!(scan(&client, interrupted).await, Err(Failure::RetryLater));
    wire[7]["body"]["data"][0]["projects"].as_array_mut().unwrap().reverse();
    wire[7]["body"]["data"][0]["effective_memberships"]
        .as_array_mut()
        .unwrap()
        .reverse();
    // A response URL cannot change the fixed project route.
    wire[5]["body"]["next_page"]["uri"] = json!("https://example.invalid/ignored");
    replay(&client, &wire, golden).await;
}

#[tokio::test]
async fn changed_shared_task_must_agree_in_every_project() {
    let (client, wire, golden) = sample();
    let mut edit = wire.clone();
    for idx in [5usize, 7] {
        let item = &mut edit[idx]["body"]["data"][0];
        item["name"] = json!("Published page");
        item["completed"] = json!(true);
        item["modified_at"] = json!("2026-12-13T09:20:00Z");
        if idx == 5 {
            assert_eq!(scan(&client, twice(&edit)).await, Err(Failure::Inconsistent));
        }
    }
    assert_eq!(
        scan(&client, [wire, edit.clone()].concat()).await,
        Err(Failure::Inconsistent)
    );
    let result = scan(&client, twice(&edit)).await.unwrap();
    assert_eq!(result.nodes.len(), golden.nodes.len());
    assert_eq!(result.nodes[0].key, golden.nodes[0].key);
    assert_eq!(result.nodes[0].fields["status"], Field::Text("completed".into()));
    assert_eq!(result.edges, golden.edges);
}

#[tokio::test]
async fn deny_unreviewed_scopes_and_incomplete_closure() {
    let (client, wire, _) = sample();
    for (path, value, err) in [
        ("/0/body/data/gid", json!("999"), Failure::Permission),
        ("/1/body/data/privacy_setting", json!("private"), Failure::Permission),
        ("/3/body/data/members", json!([]), Failure::Permission),
        ("/2/body/data/num_tasks", json!(1), Failure::Inconsistent),
        ("/5/body/next_page", Value::Null, Failure::Inconsistent),
        (
            "/5/body/data/0/effective_memberships/0/project/gid",
            json!("999"),
            Failure::Permission,
        ),
        ("/7/body/data/0/num_subtasks", json!(0), Failure::Inconsistent),
        ("/8/body/data/0/parent", Value::Null, Failure::Inconsistent),
        (
            "/8/body/data/0/effective_memberships",
            json!([wire[8]["body"]["data"][0]["effective_memberships"][0]]),
            Failure::Inconsistent,
        ),
        ("/8/body/data", json!([]), Failure::Inconsistent),
    ] {
        let mut bad = Value::Array(wire.clone());
        *bad.pointer_mut(path).unwrap() = value;
        assert_eq!(scan(&client, twice(bad.as_array().unwrap())).await, Err(err), "{path}");
    }
    let mut bad = wire.clone();
    bad[6]["body"].as_object_mut().unwrap().remove("next_page");
    assert_eq!(scan(&client, twice(&bad)).await, Err(Failure::Invalid));
    let mut bad = wire.clone();
    bad[6]["body"] = json!({"data":[wire[5]["body"]["data"][0]],"next_page":null});
    assert_eq!(scan(&client, twice(&bad)).await, Err(Failure::Inconsistent));
    let mut bad = wire.clone();
    bad[2]["body"]["data"]["num_tasks"] = json!(3);
    bad[6]["body"]["next_page"] = wire[5]["body"]["next_page"].clone();
    assert_eq!(scan(&client, twice(&bad)).await, Err(Failure::Inconsistent));
}

#[test]
fn scope_is_an_exact_set_not_a_credential() {
    let (client, _, _) = sample();
    let mut settings = client.0.clone();
    settings.project_gids.reverse();
    settings.token = "not-a-real-rotated-token".to_owned();
    assert_eq!(client.scope(), Client::new(settings.clone()).unwrap().scope());
    settings.project_gids.push(settings.project_gids[0].clone());
    assert!(matches!(Client::new(settings), Err(Failure::Configuration)));
}
