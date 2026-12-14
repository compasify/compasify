use super::*;
use crate::columns::tests::{edit, run, verify};
use serde_json::Value;

fn catalog() -> Value {
    serde_json::from_str(include_str!("../../tests/fixtures/monday/catalog.json")).unwrap()
}
fn wire() -> Vec<Value> {
    serde_json::from_str(include_str!("../../tests/fixtures/monday/wire.json")).unwrap()
}
fn settings() -> Settings {
    serde_json::from_value(catalog()["settings"].take()).unwrap()
}
fn client() -> Client {
    Client::new(settings()).unwrap()
}

#[test]
fn identity_is_scoped_and_requests_only_read() {
    let mut cfg = settings();
    let a = client();
    cfg.token = "different-synthetic-token".into();
    let b = Client::new(cfg.clone()).unwrap();
    assert_eq!(a.instance(), b.instance());
    assert_eq!(a.scope(), b.scope());
    cfg.status_column_id = "other".into();
    assert_ne!(a.scope(), Client::new(cfg.clone()).unwrap().scope());
    cfg.board_id = "001".into();
    assert!(matches!(Client::new(cfg), Err(Failure::Configuration)));
    assert!(BOARD.contains("columns(ids: [$column])") && BOARD.contains("column_values(ids: [$column])"));
    assert!(BOARD.contains("items_page(limit: 100, cursor: $cursor)") && !BOARD.contains("mutation"));
}

#[tokio::test]
async fn approved_board_restart_replay_and_status_change() {
    verify(&client(), &wire(), &catalog(), KINDS).await;
    let mut script = wire();
    let item = &mut script[0]["body"]["data"]["boards"][0]["items_page"]["items"][0];
    item["updated_at"] = json!("2026-12-13T07:05:00Z");
    item["column_values"][0] =
        json!({"__typename":"StatusValue","id":"status_test","index":0,"label":"Resolved","is_done":true});
    item["group"]["id"] = json!("qa");
    let key = Key::global("issue", "1010");
    let page = edit(&client(), &wire(), &script, &key).await;
    let issue = page.nodes.iter().find(|n| n.key == key).unwrap();
    assert_eq!(issue.fields["status"], Field::Text("91011:status_test:0".into()));
    assert!(
        page.edges
            .iter()
            .any(|e| e.from == key && e.relation == "group" && e.to.id == "qa")
    );
}

#[tokio::test]
async fn label_reordering_does_not_rekey_or_change_status() {
    let mut script = wire();
    for reply in &mut script {
        let labels = &mut reply["body"]["data"]["boards"][0]["columns"][0]["settings"]["labels"];
        labels[0]["index"] = json!(1);
        labels[1]["index"] = json!(0);
        labels.as_array_mut().unwrap().reverse();
    }
    assert_eq!(
        run(&client(), &script).await.unwrap(),
        run(&client(), &wire()).await.unwrap()
    );
}

#[tokio::test]
async fn partial_boards_and_ambiguous_values_fail_closed() {
    for (path, value) in [
        ("/version/value", json!("2025-01")),
        ("/me/account/id", json!("322")),
        ("/me/enabled", json!(false)),
        ("/me/is_guest", json!(true)),
        ("/boards/0/subscribers", json!([])),
        ("/boards/0/hierarchy_type", json!("multi_level")),
        ("/boards/0/board_kind", json!("private")),
        ("/boards/0/items_count", json!(3)),
        ("/boards/0/groups/0/archived", json!(true)),
        ("/boards/0/columns/0/type", json!("text")),
        ("/boards/0/columns/0/settings/labels/1/id", json!(7)),
        ("/boards/0/items_page/cursor", Value::Null),
        ("/boards/0/items_page/items/0/board/id", json!("222")),
        ("/boards/0/items_page/items/0/group/id", json!("elsewhere")),
        ("/boards/0/items_page/items/0/state", json!("archived")),
        ("/boards/0/items_page/items/0/column_values", json!([])),
        ("/boards/0/items_page/items/0/column_values/0/id", json!("other")),
        (
            "/boards/0/items_page/items/0/column_values/0/__typename",
            json!("BatteryValue"),
        ),
        ("/boards/0/items_page/items/0/column_values/0/index", Value::Null),
        ("/boards/0/items_page/items/0/column_values/0/index", json!(0)),
        ("/boards/0/items_page/items/0/column_values/0/label", json!("Resolved")),
        ("/boards/0/items_page/items/0/column_values/0/is_done", json!(true)),
    ] {
        let mut script = wire();
        for reply in &mut script {
            if path.starts_with("/boards/0/items_page/") && reply["variables"]["cursor"] != Value::Null {
                continue;
            }
            *reply["body"]["data"].pointer_mut(path).unwrap() = value.clone();
        }
        assert!(run(&client(), &script).await.is_err(), "{path}");
    }
    let mut partial = wire();
    partial[1]["body"]["errors"] = json!([{"message":"partial"}]);
    assert_eq!(run(&client(), &partial).await, Err(Failure::Invalid));
    let mut missing = wire();
    missing[1]["body"]["data"]["boards"][0]["items_page"]
        .as_object_mut()
        .unwrap()
        .remove("cursor");
    assert_eq!(run(&client(), &missing).await, Err(Failure::Invalid));
    let mut duplicate = wire();
    duplicate[1]["body"]["data"]["boards"][0]["items_page"]["items"][0]["id"] = json!("1010");
    assert!(run(&client(), &duplicate).await.is_err());
}

#[tokio::test]
async fn source_clock_must_round_trip_without_losing_precision() {
    for stamp in ["1969-12-31T23:59:59Z", "2026-12-13T07:00:00.000000123Z"] {
        let mut script = wire();
        script[0]["body"]["data"]["boards"][0]["items_page"]["items"][0]["updated_at"] = json!(stamp);
        assert_eq!(run(&client(), &script).await, Err(Failure::Invalid));
    }
    let mut script = wire();
    script[0]["body"]["data"]["boards"][0]["items_page"]["items"][0]["updated_at"] =
        json!("2026-12-13T07:00:00.000123Z");
    assert!(run(&client(), &script).await.is_ok());
}
