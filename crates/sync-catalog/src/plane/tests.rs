use super::*;
use crate::container::tests::{replay, twice};
use crate::fixture::scan;
use serde_json::{Value, json};

fn sample() -> (Client, Vec<Value>, Page) {
    let catalog: Value = serde_json::from_str(include_str!("../../tests/fixtures/plane/catalog.json")).unwrap();
    let wire = serde_json::from_str(include_str!("../../tests/fixtures/plane/wire.json")).unwrap();
    let client = Client::new(serde_json::from_value(catalog["settings"].clone()).unwrap()).unwrap();
    (client, wire, serde_json::from_value(catalog["page"].clone()).unwrap())
}

#[tokio::test]
async fn cycle_and_multiple_modules_are_canonical() {
    let (client, mut script, golden) = sample();
    script[6]["body"]["data"][0]["module_ids"]
        .as_array_mut()
        .unwrap()
        .reverse();
    replay(&client, &script, golden.clone()).await;
    let mut edit = script.clone();
    edit[6]["body"]["data"][0]["cycle_id"] = Value::Null;
    edit[6]["body"]["data"][0]["updated_at"] = json!("2026-12-13T11:00:00Z");
    edit[6]["body"]["data"][0]["name"] = json!("Update notices");
    edit[4]["body"]["data"][0]["total_issues"] = json!(0);
    assert_eq!(
        scan(&client, [script, edit.clone()].concat()).await,
        Err(Failure::Inconsistent)
    );
    let page = scan(&client, twice(&edit)).await.unwrap();
    assert_eq!(page.nodes.len(), golden.nodes.len());
    assert_eq!(page.nodes[1].key, golden.nodes[1].key);
    assert_eq!(page.edges.len() + 1, golden.edges.len());
    assert_eq!(page.edges.iter().filter(|e| e.relation == "module").count(), 3);
}

#[tokio::test]
async fn offsets_match_total_and_stable_order() {
    let (client, mut wire, _) = sample();
    let mut last = wire[6].clone();
    let mut rows = vec![];
    for i in 1..=51 {
        let mut row = wire[6]["body"]["data"][0].clone();
        row["id"] = json!(format!("20000000-0000-4000-8000-{i:012}"));
        row["cycle_id"] = Value::Null;
        row["module_ids"] = json!([]);
        rows.push(row);
    }
    wire[4]["body"]["data"][0]["total_issues"] = json!(0);
    for group in wire[5]["body"]["data"].as_array_mut().unwrap() {
        group["total_issues"] = json!(0);
    }
    last["query"]["offset"] = json!("50");
    last["body"]["total_count"] = json!(51);
    last["body"]["previous"] = json!(0);
    last["body"]["data"] = json!([rows.pop().unwrap()]);
    wire[6]["body"]["total_count"] = json!(51);
    wire[6]["body"]["data"] = Value::Array(rows);
    wire[6]["body"]["next"] = json!(50);
    wire.push(last);
    let mut interrupted = wire.clone();
    interrupted[7]["status"] = json!(503);
    assert_eq!(scan(&client, interrupted).await, Err(Failure::RetryLater));
    assert_eq!(scan(&client, twice(&wire)).await.unwrap().nodes.len(), 55);
    wire[7]["body"]["previous"] = json!(1);
    assert_eq!(scan(&client, twice(&wire)).await, Err(Failure::Inconsistent));
}

#[tokio::test]
async fn evidence_must_be_scoped_complete_and_reciprocal() {
    let (client, wire, _) = sample();
    let other = json!("00000000-0000-4000-8000-000000000888");
    for (path, value, err) in [
        ("/0/body/application/id", other.clone(), Failure::Permission),
        ("/0/body/scopes/0", json!("write"), Failure::Permission),
        ("/1/body/id", other.clone(), Failure::Permission),
        ("/2/body/network", json!(0), Failure::Permission),
        ("/3/body/relation", Value::Null, Failure::Permission),
        (
            "/3/body/permission_grants/0",
            json!("cycle:view+creator"),
            Failure::Permission,
        ),
        (
            "/4/body/data/0/archived_at",
            json!("2026-12-13T01:00:00Z"),
            Failure::Unsupported,
        ),
        ("/5/body/data/0/total_issues", json!(2), Failure::Inconsistent),
        ("/6/body/next", json!(0), Failure::Inconsistent),
        ("/6/body/data/1/is_draft", json!(true), Failure::Unsupported),
        ("/6/body/data/0/project_id", other.clone(), Failure::Permission),
        ("/6/body/data/0/cycle_id", other.clone(), Failure::Permission),
        ("/6/body/data/0/module_ids/0", other, Failure::Permission),
        (
            "/6/body/data/0/module_ids/0",
            wire[6]["body"]["data"][0]["module_ids"][1].clone(),
            Failure::Inconsistent,
        ),
        (
            "/6/body/data/0/parent_id",
            wire[6]["body"]["data"][1]["id"].clone(),
            Failure::Inconsistent,
        ),
    ] {
        let mut bad = Value::Array(wire.clone());
        *bad.pointer_mut(path).unwrap() = value;
        assert_eq!(scan(&client, twice(bad.as_array().unwrap())).await, Err(err), "{path}");
    }
    let mut bad = wire.clone();
    bad[6]["body"]["data"][0].as_object_mut().unwrap().remove("cycle_id");
    assert_eq!(scan(&client, twice(&bad)).await, Err(Failure::Invalid));
}

#[test]
fn canonical_ids_and_read_only_settings() {
    let (client, _, _) = sample();
    assert!(!client.scope().contains(&client.0.token));
    let mut s = client.0;
    s.project_id = s.project_id.replace('-', "");
    assert!(matches!(Client::new(s), Err(Failure::Configuration)));
}
