use std::collections::{BTreeSet, VecDeque};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use integration_sync::{Field, Key, Page, Timestamp};
use serde_json::{Value, json};
use url::Url;

use super::*;
use crate::transport::Transport;

pub const VARIANTS: [Variant; 3] = [Variant::Cloud, Variant::DataCenter, Variant::Server];
const UPDATED: &str = "2026-01-01T10:30:00.123+0000";
const OLDER: &str = "2025-12-25T01:30:00.123Z";

pub fn client(variant: Variant) -> Client {
    let cloud = variant == Variant::Cloud;
    Client::new(Settings {
        variant,
        base_url: if cloud {
            "https://sample.atlassian.net"
        } else {
            "https://jira.example.test/context"
        }
        .into(),
        username: cloud.then(|| "actor@example.test".into()),
        token: "synthetic-secret".into(),
        project_id: 99,
    })
    .unwrap()
}

struct GateFor(AtomicUsize);

#[async_trait::async_trait]
impl Gate for GateFor {
    async fn allowed(&self) -> bool {
        self.0
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |v| v.checked_sub(1))
            .is_ok()
    }
}

struct Fixture {
    calls: Mutex<Vec<Url>>,
    pages: Mutex<VecDeque<(&'static str, Result<Value>)>>,
}

#[async_trait::async_trait]
impl Transport for Fixture {
    async fn get(&self, client: &Client, _: &dyn Gate, url: Url, _: usize) -> Result<Vec<u8>> {
        let (path, result) = self.pages.lock().unwrap().pop_front().expect("unexpected request");
        assert_eq!(
            url.as_str().split('?').next().unwrap(),
            format!(
                "{}{}/{path}",
                client.settings().base_url,
                client.settings().variant.api()
            )
        );
        self.calls.lock().unwrap().push(url);
        Ok(serde_json::to_vec(&result?).unwrap())
    }
}

impl Fixture {
    fn new(client: &Client, renamed: bool, delta: bool) -> Self {
        let variant = client.settings().variant;
        let cloud = variant == Variant::Cloud;
        let (deployment, version) = match variant {
            Variant::Cloud => ("Cloud", "1001.0.0-SNAPSHOT"),
            Variant::DataCenter => ("Data Center", "10.0.6"),
            Variant::Server => ("Server", "9.12.4"),
        };
        let project = if renamed { "NEW" } else { "OLD" };
        let epic_key = format!("{project}-7");
        let issue_key = format!("{project}-8");
        let auth = [
            (
                "serverInfo",
                Ok(json!({"baseUrl":client.settings().base_url, "deploymentType":deployment, "version":version})),
            ),
            (
                "myself",
                Ok(json!({"active":true, "accountId":"cloud-principal", "key":"server-principal"})),
            ),
            (
                "mypermissions",
                Ok(json!({"permissions":{"BROWSE_PROJECTS":{"havePermission":true}}})),
            ),
            (
                "project/99",
                Ok(json!({"id":"99","name":"Fixture","key":project,"projectTypeKey":"software"})),
            ),
        ];
        let mut pages: VecDeque<_> = auth.clone().into();
        let summary = |id: i64, key: &str, name: &str, updated: &str| {
            json!({
                "id":id.to_string(), "key":key, "fields":{
                    "security":null,"project":{"id":"99","key":project},"issuetype":{"name":name,"id":id+20},"updated":updated
                }
            })
        };
        let mut epic = summary(11, &epic_key, "Epic", OLDER);
        let mut issue = summary(12, &issue_key, "Task", UPDATED);
        let search = if cloud { "search/jql" } else { "search" };
        let response = |data: Value, start: usize, total: usize| {
            let mut page = if cloud {
                if start + 1 == total {
                    json!({"isLast":true})
                } else {
                    json!({"isLast":false,"nextPageToken":"a+b /?=&opaque"})
                }
            } else {
                json!({"startAt":start,"total":total,"maxResults":1})
            };
            page["issues"] = json!([data]);
            Ok(page)
        };
        let thin = [
            (search, response(epic.clone(), 0, 2)),
            (search, response(issue.clone(), 1, 2)),
        ];
        pages.extend(thin.clone());

        for item in [&mut epic, &mut issue] {
            let fields = &mut item["fields"];
            fields["summary"] = json!("Example");
            fields["status"] = json!({"id":"101"});
            fields["labels"] = json!(["z", "a"]);
            fields["description"] = Value::Null;
            fields["attachment"] = json!([]);
            fields["comment"] = json!({"startAt":0,"maxResults":0,"total":0,"comments":[]});
            fields["worklog"] = json!({"startAt":0,"maxResults":0,"total":0,"worklogs":[]});
        }
        epic["fields"]["issuelinks"] =
            json!([{"id":"401","type":{"id":"1","name":"Blocks"},"outwardIssue":{"id":12,"key":issue_key}}]);
        if !delta {
            pages.push_back((search, response(epic, 0, 2)));
        }
        let fields = &mut issue["fields"];
        fields["issuelinks"] =
            json!([{"id":"401","type":{"id":"1","name":"Blocks"},"inwardIssue":{"id":11,"key":epic_key}}]);
        fields["customfield_5"] = json!([{"id":71,"state":"active","name":"Sprint 1","startDate":OLDER}]);
        fields["customfield_6"] = json!(epic_key);
        fields["customfield_7"] = json!({"self":"sensitive-url","id":"100","value":"Verified"});
        fields["description"] = if cloud {
            json!({"type":"doc","version":1,"content":[
                {"type":"paragraph","content":[{"type":"text","text":"First"}]},
                {"type":"paragraph","content":[{"type":"text","text":"Second"}]}
            ]})
        } else {
            json!("First\nSecond")
        };
        fields["attachment"] = json!([{"id":"655", "size":42, "filename":"file", "mimeType":"text/plain",
            "created":OLDER, "content":"sensitive-url","author":{"emailAddress":"private-address"}}]);
        let comment = |n: i64| json!({"id":n.to_string(), "created":OLDER, "updated":UPDATED, "body":"body"});
        fields["comment"] = json!({"startAt":0,"maxResults":1,"total":2,"comments":[comment(81)]});
        fields["worklog"] = json!({"startAt":0,"maxResults":20,"total":1,"worklogs":[
            {"issueId":"12","id":"51","started":OLDER,"created":OLDER,"updated":UPDATED,"timeSpentSeconds":600}
        ]});
        let mut page = response(issue, usize::from(!delta), if delta { 1 } else { 2 }).unwrap();
        page["schema"] = json!({
            "customfield_5":{"customId":5,"custom":"com.pyxis.greenhopper.jira:gh-sprint","type":"array"},
            "customfield_6":{"customId":6,"custom":"com.pyxis.greenhopper.jira:gh-epic-link","type":"string"},
            "customfield_7":{"customId":7,"custom":"com.atlassian.jira.plugin.system.customfieldtypes:select","type":"option"}
        });
        page["names"] = json!({"customfield_5":"Iteration","customfield_6":"Parent epic","customfield_7":"State"});
        pages.push_back((search, Ok(page)));
        for start in 0..2 {
            pages.push_back((
                "issue/12/comment",
                Ok(json!({"startAt":start,"maxResults":1,"total":2,"comments":[comment(81+start)]})),
            ));
        }
        pages.extend(thin);
        pages.extend(auth);
        Self {
            calls: Mutex::default(),
            pages: Mutex::new(pages),
        }
    }

    fn row(&mut self, n: usize) -> &mut Value {
        &mut self.pages.get_mut().unwrap()[n].1.as_mut().unwrap()["issues"][0]
    }

    async fn read(&self, client: &Client, since: Option<Timestamp>) -> Result<Page> {
        scan::acquire(client, &GateFor(AtomicUsize::new(1024)), self, since).await
    }
}

#[tokio::test]
async fn all_profiles_map_replay_reconcile_and_keep_ids_on_key_changes() {
    for variant in VARIANTS {
        let client = client(variant);
        let fixture = Fixture::new(&client, false, false);
        let page = fixture.read(&client, None).await.unwrap();
        assert!(fixture.pages.lock().unwrap().is_empty());
        assert!(page.complete && page.next_cursor.is_none() && page.unresolved.is_empty());
        let node = |kind, id: i64| page.nodes.iter().find(|n| n.key == Key::global(kind, id)).unwrap();
        assert_eq!(node("issue", 11).fields["epic"], Field::Bool(true));
        assert_eq!(node("issue", 12).fields["parent"], Field::Integer(11));
        assert_eq!(
            node("issue", 12).fields["description"],
            Field::Text("First\nSecond".into())
        );
        assert_eq!(node("issue", 12).fields["customfield_6"], Field::Integer(11));
        assert_eq!(node("sprint", 71).fields["name"], Field::Text("Sprint 1".into()));
        assert_eq!(node("link", 401).fields["to"], Field::Integer(12));
        assert_eq!(node("worklog", 51).fields["seconds"], Field::Integer(600));
        assert_eq!(node("attachment", 655).fields["metadata_only"], Field::Bool(true));
        assert_eq!(node("comment", 82).fields["issue"], Field::Integer(12));
        assert_eq!(node("custom_field", 7).fields["name"], Field::Text("State".into()));
        assert_eq!(page.nodes.len(), 12);
        let serialized = serde_json::to_string(&page).unwrap();
        for data in [
            "opaque",
            "sensitive-url",
            "private-address",
            "synthetic-secret",
            "server-principal",
            "cloud-principal",
            "example.test",
            "atlassian.net",
        ] {
            assert!(!serialized.contains(data));
        }
        let cursor = fixture.calls.lock().unwrap()[5]
            .query_pairs()
            .into_owned()
            .collect::<BTreeSet<_>>();
        if variant == Variant::Cloud {
            assert!(cursor.contains(&("nextPageToken".into(), "a+b /?=&opaque".into())));
        } else {
            assert!(cursor.contains(&("startAt".into(), "1".into())));
        }
        let replay = Fixture::new(&client, false, false).read(&client, None).await.unwrap();
        assert_eq!(page, replay);
        let mut switched = Fixture::new(&client, false, false);
        for i in [1, 13] {
            let me = switched.pages.get_mut().unwrap()[i].1.as_mut().unwrap();
            me["accountId"] = json!("different-reader");
            me["key"] = json!("different-reader");
        }
        let other = switched.read(&client, None).await.unwrap();
        assert_ne!(page, other);
        assert!(!serde_json::to_string(&other).unwrap().contains("different-reader"));
        let renamed = Fixture::new(&client, true, false).read(&client, None).await.unwrap();
        assert!(
            page.nodes
                .iter()
                .map(|n| &n.key)
                .eq(renamed.nodes.iter().map(|n| &n.key))
        );
        assert_eq!(page.edges, renamed.edges);
        assert_ne!(page, renamed);
        assert!(!variant.capabilities().write);
    }
}

#[tokio::test]
async fn deltas_validate_the_full_identity_manifest_and_overlap_the_bound() {
    for variant in VARIANTS {
        let client = client(variant);
        let fixture = Fixture::new(&client, true, true);
        let since: Timestamp = UPDATED.parse().unwrap();
        let delta = fixture.read(&client, Some(since)).await.unwrap();
        assert!(!delta.nodes.iter().any(|n| n.key == Key::global("issue", 11)));
        assert!(delta.edges.iter().any(|e| e.to == Key::global("issue", 11)));
        let project = delta.nodes.iter().find(|n| n.key.kind == "project").unwrap();
        let Field::Object(map) = &project.fields["manifest"] else {
            panic!()
        };
        assert_eq!(map["11"], Field::Text("NEW-7".into()));
        let jql = format!(
            "project = 99 AND updated >= {} ORDER BY key ASC",
            since.as_millisecond() - 120_000
        );
        assert!(
            fixture.calls.lock().unwrap()[6]
                .query_pairs()
                .any(|(k, v)| k == "jql" && v == jql)
        );
        let mut fixture = Fixture::new(&client, true, true);
        fixture.row(9)["fields"]["updated"] = json!(UPDATED);
        assert_eq!(fixture.read(&client, Some(since)).await, Err(Failure::Inconsistent));
    }
}

#[tokio::test]
async fn permission_loss_interruption_or_denied_child_never_returns_a_partial_checkpoint() {
    for variant in VARIANTS {
        let client = client(variant);
        let fixture = Fixture::new(&client, false, false);
        let denied = scan::acquire(&client, &GateFor(AtomicUsize::new(5)), &fixture, None).await;
        assert_eq!(denied, Err(Failure::Denied));
        assert_eq!(fixture.calls.lock().unwrap().len(), 5);
        for (index, failure) in [(5, Failure::Transport), (9, Failure::Denied), (14, Failure::RetryLater)] {
            let mut fixture = Fixture::new(&client, false, false);
            fixture.pages.get_mut().unwrap()[index].1 = Err(failure);
            assert_eq!(fixture.read(&client, None).await, Err(failure));
        }
        for index in [2, 14] {
            let mut fixture = Fixture::new(&client, false, false);
            fixture.pages.get_mut().unwrap()[index].1.as_mut().unwrap()["permissions"]["BROWSE_PROJECTS"]["havePermission"] =
                json!(false);
            assert_eq!(fixture.read(&client, None).await, Err(Failure::Denied));
        }
        let mut fixture = Fixture::new(&client, false, false);
        fixture.pages.get_mut().unwrap()[9].1.as_mut().unwrap()["comments"][0]["visibility"] = json!({"type":"role"});
        assert_eq!(fixture.read(&client, None).await, Err(Failure::Denied));
        let mut fixture = Fixture::new(&client, false, false);
        fixture.row(7)["fields"]["worklog"]["worklogs"][0]["visibility"] = json!({"type":"group"});
        assert_eq!(fixture.read(&client, None).await, Err(Failure::Denied));
        let mut fixture = Fixture::new(&client, false, false);
        fixture.row(4)["fields"].as_object_mut().unwrap().remove("security");
        assert_eq!(fixture.read(&client, None).await, Err(Failure::Denied));
        let mut fixture = Fixture::new(&client, false, false);
        fixture.row(6)["fields"]["issuelinks"][0]["outwardIssue"]["id"] = json!("999");
        assert_eq!(fixture.read(&client, None).await, Err(Failure::Denied));
    }
}

#[tokio::test]
async fn reject_duplicate_ids_pagination_gaps_partial_children_scope_changes_and_drift() {
    for variant in VARIANTS {
        let client = client(variant);
        for case in 0..9 {
            let mut f = Fixture::new(&client, false, false);
            match case {
                0 => f.row(5)["id"] = json!(11),
                1 => f.row(11)["fields"]["updated"] = json!(OLDER),
                2 => f.pages.get_mut().unwrap()[9].1.as_mut().unwrap()["startAt"] = json!(2),
                3 => f.row(7)["fields"]["comment"]["total"] = json!(3),
                4 => f.pages.get_mut().unwrap()[0].1.as_mut().unwrap()["deploymentType"] = json!("Unverified"),
                5 => f.pages.get_mut().unwrap()[6].1.as_mut().unwrap()["warningMessages"] = json!(["incomplete"]),
                6 => {
                    f.pages.get_mut().unwrap()[5].1.as_mut().unwrap()[if variant == Variant::Cloud {
                        "nextPageToken"
                    } else {
                        "total"
                    }] = if variant == Variant::Cloud {
                        json!("repeated")
                    } else {
                        json!(3)
                    }
                }
                7 => {
                    f.pages.get_mut().unwrap()[4].1.as_mut().unwrap()[if variant == Variant::Cloud {
                        "nextPageToken"
                    } else {
                        "startAt"
                    }] = if variant == Variant::Cloud {
                        Value::Null
                    } else {
                        json!(1)
                    }
                }
                _ => f.row(6)["fields"]["parent"] = json!({"id":"12"}),
            }
            assert!(
                f.read(&client, None).await.is_err(),
                "accepted case {case} on {variant:?}"
            );
        }
    }
}

#[test]
fn site_auth_profiles_and_strict_wire_limits() {
    for location in [
        "http://jira.example.test",
        "https://127.0.0.1",
        "https://localhost",
        "https://jira.example.test/?x",
        "https://user@jira.example.test",
        "https://jira.example.test/project/../jira",
        "https://jira.example.test/#f",
    ] {
        assert!(normalize_site(location).is_err());
    }
    assert_eq!(
        normalize_site("https://JIRA.example.test:443/jira").unwrap(),
        "https://jira.example.test/jira/"
    );
    let mut cloud = client(Variant::Cloud).settings().clone();
    cloud.base_url = "https://example.test/".into();
    assert!(Client::new(cloud).is_err());
    for variant in VARIANTS {
        let mut settings = client(variant).settings().clone();
        settings.username = (variant != Variant::Cloud).then(|| "alias@example.test".into());
        assert!(Client::new(settings).is_err());
    }
    assert_eq!(
        wire::decode(br#"{"data":{"id":"1","id":"2"}}"#, &mut 12),
        Err(Failure::Invalid)
    );
    assert_eq!(wire::decode(br#"{"rows":[1,2]}"#, &mut 3), Err(Failure::Limit));
    assert_eq!(wire::id(&json!("001")), Err(Failure::Invalid));
    assert_eq!(
        wire::clock(&json!("2025-01-01T00:00:00.1234567Z")),
        Err(Failure::Invalid)
    );
}
