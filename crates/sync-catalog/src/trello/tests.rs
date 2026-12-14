use super::*;
use crate::container::tests::{replay, twice};
use crate::fixture::scan;
use integration_sync::Field;
use serde_json::{Value, json};

fn sample() -> (Client, Vec<Value>, Page) {
    let catalog: Value = serde_json::from_str(include_str!("../../tests/fixtures/trello/catalog.json")).unwrap();
    let wire = serde_json::from_str(include_str!("../../tests/fixtures/trello/wire.json")).unwrap();
    let client = Client::new(serde_json::from_value(catalog["settings"].clone()).unwrap()).unwrap();
    (client, wire, serde_json::from_value(catalog["page"].clone()).unwrap())
}

#[tokio::test]
async fn board_census_matches_and_restarts() {
    let (c, script, golden) = sample();
    replay(&c, &script, golden).await;
    let mut bad = script.clone();
    bad[4]["body"] = json!([]);
    assert_eq!(scan(&c, twice(&bad)).await, Err(Failure::Inconsistent));
    let card = script[4]["body"][0].clone();
    bad[4]["body"] = Value::Array(vec![card; MAX_RESULTS]);
    assert_eq!(scan(&c, twice(&bad)).await, Err(Failure::Limit));
}

#[tokio::test]
async fn move_updates_one_card_not_its_identity() {
    let (c, wire, golden) = sample();
    let mut moved = wire.clone();
    let next_list = moved[3]["body"][1]["id"].clone();
    let mut card = moved[4]["body"][0].clone();
    card["idList"] = next_list.clone();
    card["dateLastActivity"] = json!("2026-12-13T09:30:00Z");
    moved[3]["body"][0]["cards"] = json!([]);
    moved[3]["body"][1]["cards"] = json!([card]);
    moved[4]["body"] = json!([card]);
    assert_eq!(
        scan(&c, [wire, moved.clone()].concat()).await,
        Err(Failure::Inconsistent)
    );
    let actual = scan(&c, twice(&moved)).await.unwrap();
    assert_eq!(actual.nodes.len(), golden.nodes.len());
    assert_eq!(actual.nodes[0].key, golden.nodes[0].key);
    assert_ne!(actual.nodes[0].checksum(), golden.nodes[0].checksum());
    assert_eq!(
        actual.nodes[0].fields["status"],
        Field::Text(next_list.as_str().unwrap().to_owned())
    );
    assert_eq!(actual.edges[0].to.id, next_list.as_str().unwrap());
    assert_eq!(actual.edges.len(), golden.edges.len());
}

#[tokio::test]
async fn reject_permission_drift_closed_objects_and_duplicates() {
    let (c, wire, _) = sample();
    for (path, value) in [
        ("/0/body/confirmed", json!(false)),
        ("/1/body/idOrganization", json!("a1b2c3d4e5f60000000000ff")),
        ("/1/body/prefs/permissionLevel", json!("private")),
        ("/2/body/0/deactivated", json!(true)),
        ("/3/body/0/closed", json!(true)),
        ("/3/body/0/cards/0/closed", json!(true)),
        ("/3/body/0/cards/0/idBoard", json!("a1b2c3d4e5f60000000000ff")),
    ] {
        let mut bad = Value::Array(wire.clone());
        *bad.pointer_mut(path).unwrap() = value;
        assert_eq!(scan(&c, twice(bad.as_array().unwrap())).await, Err(Failure::Permission));
    }
    let mut bad = wire.clone();
    bad[4]["body"] = json!([wire[4]["body"][0], wire[4]["body"][0]]);
    assert_eq!(scan(&c, twice(&bad)).await, Err(Failure::Inconsistent));
}

#[test]
fn oauth_and_scope_are_separate() {
    let (c, _, _) = sample();
    assert!(!c.scope().contains(&c.0.token) && !c.instance().contains(&c.0.key));
    let mut s = c.0;
    s.key.push('"');
    assert!(matches!(Client::new(s), Err(Failure::Configuration)));
}
