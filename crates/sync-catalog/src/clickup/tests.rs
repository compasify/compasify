use super::*;
use crate::columns::tests::{edit, run, verify};
use serde_json::{Value, json};

fn catalog() -> Value {
    serde_json::from_str(include_str!("../../tests/fixtures/clickup/catalog.json")).unwrap()
}
fn wire() -> Vec<Value> {
    serde_json::from_str(include_str!("../../tests/fixtures/clickup/wire.json")).unwrap()
}
fn settings() -> Settings {
    serde_json::from_value(catalog()["settings"].take()).unwrap()
}
fn client() -> Client {
    Client::new(settings()).unwrap()
}

#[test]
fn rotated_token_is_not_a_new_instance() {
    let a = client();
    let mut cfg = settings();
    cfg.token = "pk_alternate_synthetic_credential".into();
    let b = Client::new(cfg.clone()).unwrap();
    assert_eq!(a.instance(), b.instance());
    assert_eq!(a.scope(), b.scope());
    cfg.list_id = "704".into();
    assert_ne!(a.scope(), Client::new(cfg.clone()).unwrap().scope());
    cfg.space_id = "../other".into();
    assert!(matches!(Client::new(cfg), Err(Failure::Configuration)));
}

#[tokio::test]
async fn list_restart_replay_and_custom_field_edit() {
    verify(&client(), &wire(), &catalog(), KINDS).await;
    let mut script = wire();
    let task = &mut script[6]["body"]["tasks"][0];
    task["date_updated"] = json!("1797145500000");
    task["custom_fields"][1]["value"] = json!(0);
    let key = Key::global("issue", "t1");
    let page = edit(&client(), &wire(), &script, &key).await;
    let node = page.nodes.iter().find(|n| n.key == key).unwrap();
    let Field::Object(values) = &node.fields["custom_fields"] else {
        panic!()
    };
    assert_eq!(
        values["eacef000-6760-41cd-8ad6-000000000002"],
        Field::Text("eacef000-6760-41cd-8ad6-000000000005".into())
    );
}

#[tokio::test]
async fn direct_space_membership_and_late_parents_are_verified() {
    let mut direct = wire();
    direct[3]["body"]["folder"]["hidden"] = json!(true);
    direct[4] = json!({"path":"/api/v2/space/701/list","query":{"archived":"false"},"body":{"lists":[{"id":"703"}]}});
    for page in &mut direct[6..] {
        page["body"]["tasks"][0]["folder"]["hidden"] = json!(true);
    }
    let late = direct[6]["body"]["tasks"].take();
    direct[6]["body"]["tasks"] = direct[7]["body"]["tasks"].take();
    direct[7]["body"]["tasks"] = late;
    let page = run(&client(), &direct).await.unwrap();
    assert!(!page.nodes.iter().any(|n| n.key.kind == "folder"));
    assert!(
        page.edges
            .iter()
            .any(|e| e.from.kind == "list" && e.to.kind == "source_project")
    );
    direct[4]["body"]["lists"] = json!([]);
    assert_eq!(run(&client(), &direct).await, Err(Failure::Permission));
}

#[tokio::test]
async fn absent_scope_invalid_fields_or_short_inventory_never_complete() {
    for (index, path, value) in [
        (0usize, "/user/id", json!(11)),
        (1, "/teams/0/members", json!([])),
        (2, "/spaces/0/private", json!(true)),
        (3, "/task_count", json!(3)),
        (3, "/space/id", json!("800")),
        (4, "/folders/0/space/access", json!(false)),
        (5, "/fields/0/type", json!("users")),
        (5, "/fields/1/type_config/options/0/orderindex", json!(0)),
        (6, "/last_page", json!(true)),
        (6, "/tasks/0/parent", json!("t2")),
        (6, "/tasks/0/archived", json!(true)),
        (6, "/tasks/0/list/id", json!("888")),
        (6, "/tasks/0/locations", json!([{"id":"888"}])),
        (6, "/tasks/0/space/id", json!("702")),
        (6, "/tasks/0/custom_fields/0/value", json!("1.25")),
        (6, "/tasks/0/custom_fields/1/value", json!(44)),
        (6, "/tasks/0/custom_fields/3/value", json!("false")),
        (7, "/tasks/0/id", json!("t1")),
        (7, "/tasks/0/parent", json!("unknown")),
        (7, "/tasks/0/custom_fields", json!([])),
        (7, "/tasks/0/custom_fields/0/name", json!("Changed type metadata")),
    ] {
        let mut script = wire();
        *script[index]["body"].pointer_mut(path).unwrap() = value;
        assert!(run(&client(), &script).await.is_err(), "{index} {path}");
    }
    let mut private = wire();
    private[7]["body"]["tasks"][0]["private"] = json!(true);
    assert_eq!(run(&client(), &private).await, Err(Failure::Permission));
    let mut partial = wire();
    partial[3]["body"]["warning"] = json!("incomplete");
    assert_eq!(run(&client(), &partial).await, Err(Failure::Invalid));
    let mut missing = wire();
    missing[6]["body"]["tasks"][0].as_object_mut().unwrap().remove("parent");
    assert_eq!(run(&client(), &missing).await, Err(Failure::Invalid));
}

#[tokio::test]
async fn field_level_restrictions_block_both_list_and_task_copies() {
    for name in ["private", "is_private", "hide_from_guests", "permissions"] {
        for on_task in [false, true] {
            let mut script = wire();
            let field = if on_task {
                &mut script[6]["body"]["tasks"][0]["custom_fields"][0]
            } else {
                &mut script[5]["body"]["fields"][0]
            };
            field[name] = if name == "permissions" { json!({}) } else { json!(true) };
            assert_eq!(run(&client(), &script).await, Err(Failure::Permission));
        }
    }
}
