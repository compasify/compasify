use super::*;
use crate::fixture::scan;

fn fixture() -> (Client, Vec<Value>, Page) {
    let fixture: Value = serde_json::from_str(include_str!("../../tests/fixtures/openproject/catalog.json")).unwrap();
    (
        Client::new(serde_json::from_value(fixture["settings"].clone()).unwrap()).unwrap(),
        serde_json::from_str(include_str!("../../tests/fixtures/openproject/wire.json")).unwrap(),
        serde_json::from_value(fixture["page"].clone()).unwrap(),
    )
}

fn twice(rows: &[Value]) -> Vec<Value> {
    [rows, rows].concat()
}

#[tokio::test]
async fn reciprocal_hierarchy_and_relation_are_canonical() {
    let (client, rows, page) = fixture();
    assert_eq!(scan(&client, twice(&rows)).await, Ok(page.clone()));
    let mut renamed = rows.clone();
    let child = &mut renamed[3]["body"]["_embedded"]["elements"][1];
    child["subject"] = json!("After edit");
    child["updatedAt"] = json!("2026-12-12T10:20:00Z");
    assert_eq!(
        scan(&client, [rows, renamed.clone()].concat()).await,
        Err(Failure::Inconsistent)
    );
    let after = scan(&client, twice(&renamed)).await.unwrap();
    assert_eq!(after.nodes[1].key, page.nodes[1].key);
    assert_ne!(after.nodes[1].checksum(), page.nodes[1].checksum());
    assert_eq!(after.edges, page.edges);
}

#[tokio::test]
async fn reject_hidden_invalid_or_nonreciprocal_records() {
    let (client, rows, _) = fixture();
    for (pos, path, value) in [
        (0, "/id", json!(1)),
        (0, "/status", json!("locked")),
        (1, "/public", json!(false)),
        (1, "/active", json!(false)),
        (2, "/_embedded/elements/0/blocked", json!(true)),
        (
            2,
            "/_embedded/elements/0/_links/project/href",
            json!("/api/v3/projects/2"),
        ),
        (
            2,
            "/_embedded/elements/0/_links/principal/href",
            json!("/api/v3/users/10"),
        ),
        (3, "/total", json!(3)),
        (3, "/offset", json!(2)),
        (3, "/_embedded/elements/0/_links/children", json!([])),
        (
            3,
            "/_embedded/elements/0/_links/parent/href",
            json!("/api/v3/work_packages/43"),
        ),
        (3, "/_embedded/elements/1/_links/ancestors", json!([])),
        (
            3,
            "/_embedded/elements/1/_links/project/href",
            json!("/api/v3/projects/1"),
        ),
        (
            3,
            "/_embedded/elements/1/_links/parent/href",
            json!("urn:openproject-org:api:v3:undisclosed"),
        ),
        (4, "/_embedded/elements/0/reverseType", json!("precedes")),
        (
            4,
            "/_embedded/elements/0/_links/from/href",
            json!("/api/v3/work_packages/99"),
        ),
        (5, "/_embedded/elements/0/lag", json!(1)),
    ] {
        let mut copy = rows.clone();
        *copy[pos]["body"].pointer_mut(path).unwrap() = value;
        assert!(scan(&client, twice(&copy)).await.is_err(), "accepted {pos} {path}");
    }
    let mut one_sided = rows;
    let last = &mut one_sided[5]["body"];
    last["total"] = json!(0);
    last["count"] = json!(0);
    last["_embedded"]["elements"] = json!([]);
    assert_eq!(scan(&client, twice(&one_sided)).await, Err(Failure::Inconsistent));
}

#[tokio::test]
async fn interruption_in_second_hal_page_restarts_without_partial_graph() {
    let (client, mut rows, _) = fixture();
    // 21 packages, one HAL continuation. Keep relation filters bound to each package.
    let mut next = rows[3].clone();
    let mut extra = Vec::new();
    for id in 44..=62 {
        let mut wp = rows[3]["body"]["_embedded"]["elements"][0].clone();
        wp["id"] = json!(id);
        wp["_links"]["self"]["href"] = json!(format!("/api/v3/work_packages/{id}"));
        wp["_links"]["children"] = json!([]);
        extra.push(wp);
        let mut blank = rows[4].clone();
        blank["query"]["filters"] = json!(json!([{"involved":{"operator":"=","values":[id.to_string()]}}]).to_string());
        blank["body"]["total"] = json!(0);
        blank["body"]["count"] = json!(0);
        blank["body"]["_embedded"]["elements"] = json!([]);
        rows.push(blank);
    }
    next["query"]["offset"] = json!("2");
    next["body"]["total"] = json!(21);
    next["body"]["count"] = json!(1);
    next["body"]["offset"] = json!(2);
    next["body"]["_embedded"]["elements"] = json!([extra.pop().unwrap()]);
    let first = &mut rows[3]["body"];
    first["total"] = json!(21);
    first["count"] = json!(20);
    first["_embedded"]["elements"].as_array_mut().unwrap().extend(extra);
    first["_links"]["nextByOffset"] =
        json!({"href":"/api/v3/workspaces/7/work_packages?filters=%5B%5D&offset=2&pageSize=20"});
    rows.insert(4, next);
    let mut cut = rows.clone();
    cut[4]["status"] = json!(429);
    assert_eq!(scan(&client, cut).await, Err(Failure::RetryLater));
    assert_eq!(scan(&client, twice(&rows)).await.unwrap().nodes.len(), 22);
    rows[3]["body"]["_links"]["nextByOffset"]["href"] =
        json!("/api/v3/workspaces/7/work_packages?offset=1&pageSize=20");
    assert_eq!(scan(&client, twice(&rows)).await, Err(Failure::Inconsistent));
}

#[test]
fn origin_and_principal_are_pinned_not_token() {
    let (client, _, _) = fixture();
    assert_eq!(client.instance(), "https://compasify-fixture.openproject.com");
    let mut settings = client.0.clone();
    settings.token = "rotated".into();
    assert_eq!(Client::new(settings.clone()).unwrap().scope(), client.scope());
    settings.viewer_id += 1;
    assert_ne!(Client::new(settings.clone()).unwrap().scope(), client.scope());
    settings.tenant = "invalid.test".into();
    assert!(Client::new(settings).is_err());
}

#[tokio::test]
async fn echoed_credential_does_not_enter_an_issue() {
    let (client, mut rows, _) = fixture();
    rows[3]["body"]["_embedded"]["elements"][1]["subject"] = Value::String(format!("Summary {}", client.0.token));
    assert!(scan(&client, twice(&rows)).await.is_err());
}
