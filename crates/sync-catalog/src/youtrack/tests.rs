use super::*;
use crate::fixture::scan;
use serde_json::json;

fn fixture() -> (Client, Vec<Value>, Page) {
    let data: Value = serde_json::from_str(include_str!("../../tests/fixtures/youtrack/catalog.json")).unwrap();
    (
        Client::new(serde_json::from_value(data["settings"].clone()).unwrap()).unwrap(),
        serde_json::from_str(include_str!("../../tests/fixtures/youtrack/wire.json")).unwrap(),
        serde_json::from_value(data["page"].clone()).unwrap(),
    )
}

fn twice(rows: &[Value]) -> Vec<Value> {
    [rows, rows].concat()
}

#[tokio::test]
async fn typed_fields_and_logical_direction_are_preserved() {
    let (client, mut rows, page) = fixture();
    assert_eq!(scan(&client, twice(&rows)).await, Ok(page.clone()));
    // The two observations of one directed relationship are not two edges.
    assert_eq!(page.edges.iter().filter(|e| e.relation == "link").count(), 1);
    rows[8]["body"][1]["value"].as_array_mut().unwrap().reverse();
    assert_eq!(scan(&client, twice(&rows)).await, Ok(page.clone()));
    let mut after = rows.clone();
    after[6]["body"][1]["summary"] = json!("Revised");
    after[6]["body"][1]["updated"] = json!(1797157200000i64);
    after[15]["body"][2]["value"] = json!(8);
    assert_eq!(
        scan(&client, [rows, after.clone()].concat()).await,
        Err(Failure::Inconsistent)
    );
    let result = scan(&client, twice(&after)).await.unwrap();
    assert_eq!(page.nodes[1].key, result.nodes[1].key);
    assert_ne!(page.nodes[1].checksum(), result.nodes[1].checksum());
    assert_eq!(page.edges, result.edges);
}

#[tokio::test]
async fn reject_hidden_rows_unknown_schema_wrong_shapes_and_link_mismatches() {
    let (client, rows, _) = fixture();
    for (pos, path, replacement) in [
        (0, "/guest", json!(true)),
        (1, "/0/banned", json!(true)),
        (3, "/archived", json!(true)),
        (4, "/0/isPublic", json!(false)),
        (4, "/1/condition", json!({"id":"8-4"})),
        (4, "/1/field/fieldType/id", json!("unknown")),
        (4, "/0/project/id", json!("0-3")),
        (6, "/0/isDraft", json!(true)),
        (6, "/0/visibility", Value::Null),
        (6, "/1/visibility/$type", json!("LimitedVisibility")),
        (8, "/0/projectCustomField/isPublic", json!(false)),
        (8, "/1/$type", json!("SingleEnumIssueCustomField")),
        (8, "/1/value/1/id", json!("67-2")),
        (8, "/2/value", json!("5")),
        (10, "/1/direction", json!("BOTH")),
        (12, "/0/project/id", json!("0-3")),
        (12, "/0/id", json!("2-99")),
        (17, "/1/linkType/aggregation", json!(true)),
        (20, "/0/visibility/$type", json!("LimitedVisibility")),
    ] {
        let mut changed = rows.clone();
        *changed[pos]["body"].pointer_mut(path).unwrap() = replacement;
        assert!(scan(&client, twice(&changed)).await.is_err(), "accepted {pos} {path}");
    }
    let mut one_sided = rows;
    one_sided[20]["body"] = json!([]);
    one_sided.pop();
    assert_eq!(scan(&client, twice(&one_sided)).await, Err(Failure::Inconsistent));
}

#[tokio::test]
async fn short_pages_are_not_the_end_and_interruption_does_not_publish() {
    let (client, mut rows, page) = fixture();
    let second = rows[6]["body"].as_array_mut().unwrap().pop().unwrap();
    let mut middle = rows[6].clone();
    middle["query"]["$skip"] = json!("1");
    middle["body"] = json!([second]);
    rows.insert(7, middle);
    let mut interrupted = rows.clone();
    interrupted[7]["status"] = json!(503);
    assert_eq!(scan(&client, interrupted).await, Err(Failure::RetryLater));
    assert_eq!(scan(&client, twice(&rows)).await, Ok(page));
    rows[7]["body"] = rows[6]["body"].clone();
    assert_eq!(scan(&client, twice(&rows)).await, Err(Failure::Inconsistent));
}

#[test]
fn project_state_and_principal_are_bound_not_token() {
    let (client, _, _) = fixture();
    let mut settings = client.0.clone();
    settings.token = "rotated".into();
    assert_eq!(client.scope(), Client::new(settings.clone()).unwrap().scope());
    settings.state_field_id = "92-4".into();
    assert_ne!(client.scope(), Client::new(settings.clone()).unwrap().scope());
    settings.project_id = "DEMO".into();
    assert!(Client::new(settings).is_err());
}

#[tokio::test]
async fn echoed_credential_does_not_enter_an_issue() {
    let (client, mut rows, _) = fixture();
    rows[6]["body"][1]["summary"] = Value::String(format!("Summary {}", client.0.token));
    assert!(scan(&client, twice(&rows)).await.is_err());
}
