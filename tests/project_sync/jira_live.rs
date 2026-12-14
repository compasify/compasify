//! Deterministic server-side acquisition + real scoped PostgreSQL projection.
//! No provider credentials, DNS, upstream writes or release authority.
use app::{
    actions::{
        organizations::bootstrap::create_organization_with_defaults,
        sync::{
            catalog::{Approval, Mapping},
            jira::{Fence, Profile, Reader},
            wizard::{self, Actor},
        },
    },
    models::User,
};
use async_trait::async_trait;
use integration_sync::{Edge, Field, Key, Mode, Node, Page, Timestamp, Visibility};
use laravel::{db, testing::prelude::*};
use serde_json::Value;
use sync_jira::{Gate, Settings, Variant};

const FIRST: &str = "2026-01-01T12:00:00Z";
const NEXT: &str = "2026-01-02T12:00:00Z";

fn test_app() -> Application {
    app::testing::configure()
        .with_env("APP_KEY", "0123456789abcdef0123456789abcdef")
        .create()
}

struct Local {
    page: Page,
    since: Option<Timestamp>,
}

#[async_trait]
impl Reader for Local {
    async fn read(&self, gate: &Fence<'_>, since: Option<Timestamp>) -> laravel::Result<Page> {
        assert_eq!(since, self.since);
        assert!(gate.allowed().await);
        Ok(self.page.clone())
    }
}

fn node(kind: &str, id: i64, fields: Vec<(&str, Field)>) -> Node {
    Node {
        key: Key::global(kind, id),
        version: "v1".into(),
        updated_at: (kind == "issue").then(|| FIRST.parse().unwrap()),
        fields: fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
        visibility: Visibility::Public,
    }
}
fn text(value: &str) -> Field {
    Field::Text(value.to_owned())
}

fn sample(key: &str) -> Local {
    let mut nodes = vec![node(
        "project",
        7,
        vec![(
            "manifest",
            Field::Object(
                [
                    ("91".into(), text(&format!("{key}-1"))),
                    ("92".into(), text(&format!("{key}-2"))),
                ]
                .into(),
            ),
        )],
    )];
    nodes[0].fields.insert("read_principal".into(), text("reader-one"));
    nodes[0].fields.insert(
        "clocks".into(),
        Field::Object(
            [
                ("91".into(), Field::Time(FIRST.parse().unwrap())),
                ("92".into(), Field::Time(FIRST.parse().unwrap())),
            ]
            .into(),
        ),
    );
    for (id, summary, epic) in [(91, "Epic", true), (92, "Private fixture", false)] {
        nodes.push(node(
            "issue",
            id,
            vec![
                ("key", text(&format!("{key}-{}", id - 90))),
                ("project", Field::Integer(7)),
                ("summary", text(summary)),
                ("status", Field::Integer(3)),
                ("epic", Field::Bool(epic)),
            ],
        ));
    }
    nodes.extend([
        node("custom_field", 11, vec![("name", text("Severity"))]),
        node("sprint", 12, vec![("name", text("Sprint"))]),
        node(
            "worklog",
            13,
            vec![("issue", Field::Integer(92)), ("seconds", Field::Integer(720))],
        ),
        node(
            "comment",
            14,
            vec![
                ("issue", Field::Integer(92)),
                ("body", text("Only in encrypted evidence")),
            ],
        ),
        node(
            "attachment",
            15,
            vec![("issue", Field::Integer(92)), ("metadata_only", Field::Bool(true))],
        ),
        node(
            "link",
            16,
            vec![("from", Field::Integer(91)), ("to", Field::Integer(92))],
        ),
    ]);
    let edges = [
        ("issue", 92, "parent", "issue", 91),
        ("issue", 92, "project", "project", 7),
        ("issue", 92, "sprint", "sprint", 12),
        ("issue", 92, "custom_field", "custom_field", 11),
        ("comment", 14, "issue", "issue", 92),
        ("worklog", 13, "issue", "issue", 92),
        ("attachment", 15, "issue", "issue", 92),
        ("link", 16, "from", "issue", 91),
        ("link", 16, "to", "issue", 92),
    ]
    .into_iter()
    .map(|(from, id, relation, to, target)| Edge {
        from: Key::global(from, id),
        relation: relation.into(),
        to: Key::global(to, target),
        attributes: Default::default(),
    })
    .collect();
    Local {
        page: Page {
            nodes,
            edges,
            unresolved: vec![],
            next_cursor: None,
            complete: true,
        },
        since: None,
    }
}

struct Fixture {
    owner: User,
    actor: Actor,
    profile: Profile,
    binding: String,
}

impl Fixture {
    async fn setup(variant: Variant) -> laravel::Result<Self> {
        let owner = User::factory().create().await?;
        let org = create_organization_with_defaults(&owner, "Jira fixtures", None)
            .await?
            .id as i64;
        let actor = Actor {
            user: owner.id as i64,
            org,
        };
        let options = wizard::connection(actor, "sample").await?;
        let pid = wizard::provision(actor, options["connection_id"].as_i64().unwrap(), "TGT", "Target").await?["id"]
            .as_i64()
            .unwrap();
        let epic = db::query!("SELECT id FROM issue_types WHERE organization_id={org} AND slug='epic'")
            .scalar::<i64>()
            .await?
            .unwrap();
        let pick = |key: &str| options[key][0]["id"].as_i64().unwrap();
        let profile = Profile {
            alias: "pilot".into(),
            actor_id: actor.user,
            organization_id: org,
            mapping: Mapping {
                project_id: pid,
                tracker_id: pick("trackers"),
                epic_tracker_id: epic,
                priority_id: pick("priorities"),
                statuses: [("3".into(), pick("statuses"))].into(),
                readers: [actor.user].into(),
            },
            settings: Settings {
                variant,
                project_id: 7,
                base_url: match variant {
                    Variant::Cloud => "https://example.atlassian.net",
                    Variant::Server => "https://jira.example.org",
                    Variant::DataCenter => "https://dc.example.org/jira",
                }
                .into(),
                username: (variant == Variant::Cloud).then(|| "operator@example.org".into()),
                token: "synthetic".into(),
            },
        };
        super::sync_apps::grant(actor, "jira", Some(pid)).await?;
        let metadata = profile.describe(actor).await?;
        assert_eq!(metadata["incremental"], false);
        assert!(!metadata.to_string().contains("synthetic"));
        let binding = metadata["binding"].as_str().unwrap().to_owned();
        Ok(Self {
            owner,
            actor,
            profile,
            binding,
        })
    }

    async fn run(&self, fixture: &Local, preview: Option<&Value>, allow: bool) -> laravel::Result<Value> {
        let approval = preview.map(|p| Approval {
            seal: p["seal"].as_str().unwrap(),
            confirm_relinks: allow,
        });
        Box::pin(
            self.profile
                .run(self.actor, fixture, &self.binding, fixture.since.is_some(), approval),
        )
        .await
    }

    async fn issue_id(&self) -> laravel::Result<i64> {
        let project = self.profile.mapping.project_id;
        Ok(db::query!(
            "SELECT issue_id FROM sync_catalog_entries WHERE source_id='92'
            AND source_kind='issue' AND project_id={project}"
        )
        .scalar::<i64>()
        .await?
        .unwrap())
    }
}

async fn exercise(app: &Application, variant: Variant) -> laravel::Result<()> {
    let f = Fixture::setup(variant).await?;
    assert!(!Mode::Bidirectional.allowed(variant.capabilities()));
    let old = sample("OLD");
    let p = f.run(&old, None, false).await?;
    assert_eq!(p["create"], 11);
    assert_eq!(p["total"], 11);
    assert!(!p.to_string().contains("Private fixture"));
    app.assert_database_empty("issues").await;
    app.assert_database_empty("sync_checkpoints").await;
    let mut interrupted = sample("OLD");
    interrupted.page.complete = false;
    interrupted.page.next_cursor = Some("not-finished".into());
    assert!(f.run(&interrupted, Some(&p), false).await.is_err());
    app.assert_database_empty("sync_catalog_entries").await;
    let report = f.run(&old, Some(&p), false).await?;
    assert_eq!(report["matched"], 11);
    assert_eq!(report["by_kind"]["issue"]["matched"], 2);
    assert_eq!(report["write"], false);
    assert_eq!(report["missing"], 0);
    assert_eq!(report["extra"], 0);
    assert_eq!(report["duplicates"], 0);
    assert!(f.run(&old, Some(&p), false).await.is_err());
    assert_eq!(f.profile.describe(f.actor).await?["incremental"], true);
    let id = f.issue_id().await?;
    assert_eq!(
        db::query!(
            "SELECT count(*) FROM sync_catalog_entries
         WHERE payload_cipher LIKE '%Only in encrypted evidence%' OR payload_cipher NOT LIKE 'v1:%'"
        )
        .scalar::<i64>()
        .await?,
        Some(0)
    );
    let renamed = sample("NEW");
    let p = f.run(&renamed, None, false).await?;
    assert_eq!(p["update"], 2);
    assert_eq!(p["unchanged"], 9);
    f.run(&renamed, Some(&p), false).await?;
    assert_eq!(f.issue_id().await?, id);
    let mut delta = sample("NEW");
    delta.since = Some(FIRST.parse().unwrap());
    delta.page.nodes[2].fields.insert("summary".into(), text("Changed"));
    delta.page.nodes[2].updated_at = Some(NEXT.parse().unwrap());
    let Field::Object(clocks) = delta.page.nodes[0].fields.get_mut("clocks").unwrap() else {
        unreachable!()
    };
    clocks.insert("92".into(), Field::Time(NEXT.parse().unwrap()));
    delta.page.nodes.remove(1);
    let p = f.run(&delta, None, false).await?;
    assert_eq!(p["update"], 1);
    let mut lost = sample("NEW");
    lost.since = delta.since;
    let Field::Object(manifest) = lost.page.nodes[0].fields.get_mut("manifest").unwrap() else {
        unreachable!()
    };
    manifest.remove("91");
    lost.page.nodes.remove(1);
    assert!(f.run(&lost, None, false).await.is_err());
    let mut omitted = Local {
        since: delta.since,
        page: delta.page.clone(),
    };
    omitted.page.nodes.retain(|n| n.key.kind != "comment");
    omitted.page.edges.retain(|edge| edge.from.kind != "comment");
    assert!(f.run(&omitted, None, false).await.is_err());
    let mut lagged = Local {
        since: delta.since,
        page: delta.page.clone(),
    };
    let Field::Object(clocks) = lagged.page.nodes[0].fields.get_mut("clocks").unwrap() else {
        unreachable!()
    };
    clocks.insert("91".into(), Field::Time("2026-01-01T12:01:00Z".parse().unwrap()));
    assert!(f.run(&lagged, None, false).await.is_err());
    let mut changed_reader = Local {
        since: delta.since,
        page: delta.page.clone(),
    };
    changed_reader.page.nodes[0]
        .fields
        .insert("read_principal".into(), text("reader-two"));
    assert!(f.run(&changed_reader, None, false).await.is_err());
    app.assert_database_count("sync_catalog_reports", 2).await;
    delta.page.nodes[1].visibility = Visibility::Unknown;
    assert!(f.run(&delta, Some(&p), false).await.is_err());
    delta.page.nodes[1].visibility = Visibility::Public;
    let resume = f.run(&delta, Some(&p), false).await?;
    assert_eq!(resume["matched"], 10);
    assert_eq!(
        db::query!("SELECT summary FROM issues WHERE id={id}")
            .scalar::<String>()
            .await?
            .as_deref(),
        Some("Changed")
    );
    delta.since = Some(NEXT.parse().unwrap());
    let mut stale = Local {
        since: delta.since,
        page: delta.page.clone(),
    };
    stale.page.nodes[1].updated_at = Some(FIRST.parse().unwrap());
    let Field::Object(clocks) = stale.page.nodes[0].fields.get_mut("clocks").unwrap() else {
        unreachable!()
    };
    clocks.insert("92".into(), Field::Time(FIRST.parse().unwrap()));
    let conflict = f.run(&stale, None, false).await?;
    assert_eq!(conflict["conflict"], 1);
    assert!(f.run(&stale, Some(&conflict), false).await.is_err());
    let replay = f.run(&delta, None, false).await?;
    assert_eq!(replay["unchanged"], 10);
    f.run(&delta, Some(&replay), false).await?;
    app.assert_database_count("issues", 2).await;
    app.assert_database_count("sync_catalog_reports", 4).await;
    app.assert_database_count("external_entity_mappings", 11).await;
    db::query!("UPDATE issues SET summary='Local edit' WHERE id={id}")
        .update()
        .await?;
    let p = f.run(&delta, None, false).await?;
    assert_eq!(p["conflict"], 1);
    assert!(f.run(&delta, Some(&p), false).await.is_err());
    db::query!("UPDATE sync_connections SET can_read=false WHERE provider='jira'")
        .update()
        .await?;
    assert!(f.run(&delta, None, false).await.is_err());
    app.assert_database_count("sync_catalog_reports", 4).await;
    Ok(())
}

#[laravel::test(app = test_app)]
async fn cloud_acquisition_mirror_and_reconciliation(app: Application) -> laravel::Result<()> {
    Box::pin(exercise(&app, Variant::Cloud)).await
}
#[laravel::test(app = test_app)]
async fn data_center_acquisition_mirror_and_reconciliation(app: Application) -> laravel::Result<()> {
    Box::pin(exercise(&app, Variant::DataCenter)).await
}
#[laravel::test(app = test_app)]
async fn legacy_server_acquisition_mirror_and_reconciliation(app: Application) -> laravel::Result<()> {
    Box::pin(exercise(&app, Variant::Server)).await
}

#[laravel::test(app = test_app)]
async fn relink_needs_current_admin_exact_origin_and_explicit_confirmation(app: Application) -> laravel::Result<()> {
    let f = Fixture::setup(Variant::Cloud).await?;
    let raw = json!({"issues":[{"id":"92","self":"https://example.atlassian.net/rest/api/3/issue/92",
        "key":"LEGACY-2","fields":{"project":{"id":"7","key":"TGT"},"summary":"Private fixture",
        "issuetype":{"name":"Task"}}}]});
    app.post("/admin/importer")
        .acting_as(&f.owner)
        .json(json!({"source_type":"jira_json","payload":raw.to_string()}))
        .await
        .assert_created();
    let existing = db::query!("SELECT id FROM issues WHERE summary='Private fixture'")
        .scalar::<i64>()
        .await?
        .unwrap();
    let data = sample("NEW");
    let p = f.run(&data, None, false).await?;
    assert_eq!(p["relinks"].as_array().unwrap().len(), 1);
    assert_eq!(p["relinks"][0]["issue_id"], existing);
    assert!(f.run(&data, Some(&p), false).await.is_err());
    app.assert_database_empty("sync_catalog_entries").await;
    f.run(&data, Some(&p), true).await?;
    assert_eq!(f.issue_id().await?, existing);
    app.assert_database_count("issues", 2).await;
    let replay = f.run(&data, None, false).await?;
    assert_eq!(replay["unchanged"], 11);
    let user = f.actor.user;
    db::query!("UPDATE organization_members SET role='member' WHERE user_id={user}")
        .update()
        .await?;
    assert!(f.run(&data, Some(&replay), true).await.is_err());
    Ok(())
}

#[laravel::test(app = test_app)]
async fn no_profile_no_api_and_ambiguous_file_import_is_not_duplicated(app: Application) -> laravel::Result<()> {
    let f = Fixture::setup(Variant::Server).await?;
    let list: Value = app.get("/admin/sync/jira").acting_as(&f.owner).await.assert_ok().json();
    assert_eq!(list, json!({"sources":[]}));
    app.post("/admin/sync/jira/pilot/preview")
        .acting_as(&f.owner)
        .json(json!({"binding":f.binding,"incremental":false}))
        .await
        .assert_status(404);
    app.post("/admin/importer")
        .acting_as(&f.owner)
        .json(json!({"source_type":"jira_csv",
        "payload":"Issue key,Project key,Summary\nOLD-2,TGT,Private fixture\n"}))
        .await
        .assert_created();
    assert!(f.run(&sample("NEW"), None, false).await.is_err());
    app.assert_database_count("issues", 1).await;
    app.assert_database_empty("external_entity_mappings").await;
    Ok(())
}

#[laravel::test(app = test_app)]
async fn changed_audience_requires_operator_review_and_new_full_approval(app: Application) -> laravel::Result<()> {
    use app::models::{OrgRole, OrganizationMember};
    use laravel::model::create;

    let mut f = Fixture::setup(Variant::Cloud).await?;
    let data = sample("NOW");
    let first = f.run(&data, None, false).await?;
    f.run(&data, Some(&first), false).await?;
    let stale = f.run(&data, None, false).await?;
    let added = User::factory().create().await?;
    create!(OrganizationMember {
        organization_id: f.actor.org as u64,
        user_id: added.id,
        role: OrgRole::Member,
        joined_at: laravel::now()
    })
    .await?;
    assert!(f.run(&data, Some(&stale), false).await.is_err());
    f.profile.mapping.readers.insert(added.id as i64);
    let changed = f.profile.describe(f.actor).await?;
    assert_eq!(changed["incremental"], false);
    assert_ne!(changed["binding"], f.binding);
    assert!(f.run(&data, None, false).await.is_err());
    f.binding = changed["binding"].as_str().unwrap().to_string();
    assert!(f.run(&data, Some(&stale), false).await.is_err());
    let fresh = f.run(&data, None, false).await?;
    f.run(&data, Some(&fresh), false).await?;
    assert_eq!(f.profile.describe(f.actor).await?["incremental"], true);

    // A delta referring to a skipped epic may not mask local drift there.
    db::query!("UPDATE issues SET summary='Edited epic' WHERE summary='Epic'")
        .update()
        .await?;
    let mut delta = sample("NOW");
    delta.since = Some(FIRST.parse().unwrap());
    delta.page.nodes.remove(1);
    assert!(f.run(&delta, None, false).await.is_err());
    app.assert_database_count("sync_catalog_reports", 2).await;
    Ok(())
}

struct RevokingReader {
    actor: Actor,
    target: i64,
}
#[async_trait]
impl Reader for RevokingReader {
    async fn read(&self, gate: &Fence<'_>, _: Option<Timestamp>) -> laravel::Result<Page> {
        assert!(gate.allowed().await);
        for action in ["disable", "enable"] {
            super::sync_apps::change(self.actor, "jira", Some(self.target), json!({"action":action})).await?;
        }
        // A late response cannot become a complete authenticated inventory.
        assert!(!gate.allowed().await);
        Ok(sample("OLD").page)
    }
}
#[laravel::test(app=test_app)]
async fn sync_apps_late_response_stale_seal_and_verified_profile_relink(app: Application) -> laravel::Result<()> {
    let mut f = Fixture::setup(Variant::Cloud).await?;
    let data = sample("OLD");
    let preview = f.run(&data, None, false).await?;
    let changed = RevokingReader {
        actor: f.actor,
        target: f.profile.mapping.project_id,
    };
    assert!(
        Box::pin(f.profile.run(f.actor, &changed, &f.binding, false, None))
            .await
            .is_err()
    );
    assert!(f.run(&data, Some(&preview), false).await.is_err());
    let state = f.profile.describe(f.actor).await?;
    assert_eq!(state["relink"], true);
    assert_ne!(state["binding"], f.binding);
    f.binding = state["binding"].as_str().unwrap().into();
    assert!(f.run(&data, None, false).await.is_err());
    let mut broken = sample("OLD");
    broken.page.complete = false;
    assert!(
        Box::pin(f.profile.run_selection(f.actor, &broken, &f.binding, false, None, true))
            .await
            .is_err()
    );
    assert_eq!(f.profile.describe(f.actor).await?["relink"], true);
    app.assert_database_empty("sync_runs").await;
    let renewed = Box::pin(f.profile.run_selection(f.actor, &data, &f.binding, false, None, true)).await?;
    assert_ne!(renewed["seal"], preview["seal"]);
    assert_eq!(f.profile.describe(f.actor).await?["relink"], false);
    assert!(f.run(&data, Some(&preview), false).await.is_err());
    assert_eq!(f.run(&data, Some(&renewed), false).await?["duplicates"], 0);
    let replay = f.run(&data, None, false).await?;
    assert_eq!(f.run(&data, Some(&replay), false).await?["duplicates"], 0);
    assert_eq!(
        db::query!("SELECT count(*) FROM issues").scalar::<i64>().await?,
        Some(2)
    );
    Ok(())
}
