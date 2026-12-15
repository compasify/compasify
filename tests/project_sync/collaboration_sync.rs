//! Real PostgreSQL projection of three checked-in, provider-specific manifests.
//! Conditional return tests use isolated copies, not external transports.
use app::{
    actions::{
        organizations::bootstrap::create_organization_with_defaults,
        sync::{
            catalog::Mapping,
            collaboration::{
                Connection, Fence, Profile, Provider, Reader,
                rehearsal::{Fault, Group, Local, Outcome, Remote},
            },
            wizard::{self, Actor},
        },
    },
    models::User,
};
use async_trait::async_trait;
use integration_sync::{
    Field, Key, Page, Visibility,
    acceptance::{Inventory, Record},
};
use laravel::{db, testing::prelude::*};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn test_app() -> Application {
    app::testing::configure()
        .with_env("APP_KEY", "0123456789abcdef0123456789abcdef")
        .with_env("APP_ENV", "testing")
        .with_env("SYNC_COLLABORATION_REHEARSAL", "sync-fixture-conditional-v1")
        .create()
}

#[derive(Deserialize)]
pub(super) struct Fixture {
    pub(super) page: Page,
    settings: Value,
    pub(super) known_issue: String,
    status: String,
    pub(super) expected: usize,
}

#[derive(Clone)]
pub(super) struct Snapshot(pub(super) Page);
#[async_trait]
impl Reader for Snapshot {
    async fn read(&self, gate: &Fence<'_>) -> laravel::Result<Page> {
        assert!(gate.current().await);
        Ok(self.0.clone())
    }
}

// Build evidence from the independent fixture, not the execution stream,
// replay ledger or stored rows. Direction and attributes of every edge matter.
pub(super) fn manifest(page: &Page, provider: Provider) -> String {
    let mut nodes = page.nodes.clone();
    nodes.sort_by_key(|n| n.key.clone());
    let records = nodes
        .into_iter()
        .map(|mut node| {
            let edges: BTreeSet<_> = page
                .edges
                .iter()
                .filter(|e| e.from == node.key)
                .map(|edge| Field::Text(serde_json::to_string(edge).unwrap()))
                .collect();
            if !edges.is_empty() {
                node.fields.insert("__edges".into(), Field::Set(edges));
            }
            Record {
                kind: node.key.kind.clone(),
                id: node.key.source_id(),
                digest: node.checksum(),
            }
        })
        .collect();
    let expected = Inventory {
        records,
        kinds: provider.kinds().iter().map(|k| k.to_string()).collect(),
    };
    hex::encode(Sha256::digest(serde_json::to_vec(&expected).unwrap()))
}

pub(super) struct Pilot {
    profile: Profile,
    actor: Actor,
    pub(super) connection: Connection,
    binding: String,
    pub(super) other_status: i64,
}

impl Pilot {
    pub(super) async fn new(provider: Provider, fixture: &Fixture) -> laravel::Result<Self> {
        let owner = User::factory().create().await?;
        let org = create_organization_with_defaults(&owner, "Collaboration fixtures", None)
            .await?
            .id as i64;
        let actor = Actor {
            user: owner.id as i64,
            org,
        };
        let options = wizard::connection(actor, "sample").await?;
        let project =
            wizard::provision(actor, options["connection_id"].as_i64().unwrap(), "TGT", "Target").await?["id"]
                .as_i64()
                .unwrap();
        let epic = db::query!("SELECT id FROM issue_types WHERE organization_id={org} AND slug='epic'")
            .scalar::<i64>()
            .await?
            .unwrap();
        let pick = |key: &str| options[key][0]["id"].as_i64().unwrap();
        let other_status = options["statuses"][1]["id"].as_i64().unwrap();
        // The Trello fixture binds both list IDs before signing its preview.
        let second_key = if provider == Provider::Trello {
            fixture
                .page
                .nodes
                .iter()
                .find(|n| n.key.kind == "list" && n.key.id != fixture.status)
                .unwrap()
                .key
                .id
                .clone()
        } else {
            "fixture-done".into()
        };
        let profile = Profile {
            alias: "report".into(),
            actor_id: actor.user,
            organization_id: org,
            mapping: Mapping {
                project_id: project,
                tracker_id: pick("trackers"),
                epic_tracker_id: epic,
                priority_id: pick("priorities"),
                statuses: [(fixture.status.clone(), pick("statuses")), (second_key, other_status)].into(),
                readers: [actor.user].into(),
            },
            settings: fixture.settings.clone(),
        };
        super::sync_apps::grant(actor, provider.name(), Some(project)).await?;
        let connection = profile.clone().connect(actor, provider)?;
        let metadata = connection.describe().await?;
        assert_eq!(metadata["provider"], provider.name());
        assert_eq!(metadata["write"], false);
        assert_eq!(metadata["full_fidelity"], false);
        assert_eq!(metadata["mirror"], false);
        assert!(metadata.get("settings").is_none());
        Ok(Self {
            profile,
            actor,
            connection,
            binding: metadata["binding"].as_str().unwrap().into(),
            other_status,
        })
    }
    pub(super) async fn run(&self, data: &Snapshot, preview: Option<&Value>) -> laravel::Result<Value> {
        Box::pin(
            self.connection
                .run(data, &self.binding, preview.map(|p| p["seal"].as_str().unwrap())),
        )
        .await
    }
}

type Labels = BTreeMap<String, i64>;

async fn exchange(
    c: &Connection,
    key: &Key,
    labels: &Labels,
    group: Group,
    local: Local,
    remote: Remote,
) -> laravel::Result<()> {
    let session = || c.rehearse(key.clone(), labels.clone());
    let mut x = session().await?;
    x.edit_local(local.clone());
    assert_eq!(x.cycle(group, Fault::None).await?, Outcome::Off);
    assert_eq!(x.sends(group), 0);
    x.enable(group, true);
    for other in [Group::Status, Group::Labels, Group::Comments]
        .into_iter()
        .filter(|g| *g != group)
    {
        assert_eq!(x.cycle(other, Fault::None).await?, Outcome::Off);
        assert_eq!(x.sends(other), 0);
    }
    assert_eq!(x.cycle(group, Fault::TimeoutAfter).await?, Outcome::Pending);
    assert_eq!(x.cycle(group, Fault::None).await?, Outcome::Recovered);
    assert_eq!(x.cycle(group, Fault::None).await?, Outcome::Equal);
    assert_eq!(x.sends(group), 1);
    assert!(x.remote(group) == &remote);

    let mut x = session().await?;
    x.enable(group, true);
    x.edit_remote(remote.clone());
    assert_eq!(x.cycle(group, Fault::None).await?, Outcome::Pulled);
    assert!(x.local(group) == &local);
    assert_eq!(x.cycle(group, Fault::None).await?, Outcome::Equal);
    assert_eq!(x.sends(group), 0);

    let mut x = session().await?;
    x.enable(group, true);
    x.edit_local(local.clone());
    assert_eq!(x.cycle(group, Fault::TimeoutBefore).await?, Outcome::Pending);
    assert_eq!(x.cycle(group, Fault::None).await?, Outcome::Sent);
    assert_eq!(x.cycle(group, Fault::None).await?, Outcome::Equal);
    assert_eq!(x.sends(group), 2);

    let mut x = session().await?;
    x.enable(group, true);
    x.edit_local(local.clone());
    assert_eq!(x.cycle(group, Fault::TimeoutBefore).await?, Outcome::Pending);
    x.enable(group, false);
    x.enable(group, true);
    assert_eq!(x.cycle(group, Fault::None).await?, Outcome::Review);
    assert_eq!(x.sends(group), 1);

    let mut x = session().await?;
    x.enable(group, true);
    x.edit_local(local.clone());
    let original = x.remote(group).clone();
    for fault in [
        Fault::Concurrent(original),
        Fault::DisableBeforeSend,
        Fault::RevokeBeforeSend,
    ] {
        let mut race = session().await?;
        race.enable(group, true);
        race.edit_local(local.clone());
        assert_eq!(race.cycle(group, fault).await?, Outcome::Review);
        assert_eq!(race.sends(group), 0);
    }
    assert_eq!(x.cycle(group, Fault::TimeoutBefore).await?, Outcome::Pending);
    x.access(Some([1, i64::MAX].into()));
    assert!(x.cycle(group, Fault::None).await.is_err());
    x.access(None);
    assert!(x.cycle(group, Fault::None).await.is_err());
    assert_eq!(x.sends(group), 1);
    Ok(())
}

async fn check_groups(pilot: &Pilot, key: &Key, labels: &Labels) -> laravel::Result<()> {
    let c = &pilot.connection;
    let mut ambiguous = labels.clone();
    ambiguous.insert("other".into(), 9999);
    assert!(c.rehearse(key.clone(), ambiguous).await.is_err());
    let mut invalid = c.rehearse(key.clone(), labels.clone()).await?;
    invalid.enable(Group::Status, true);
    invalid.edit_local(Local::Status(-1));
    assert!(invalid.cycle(Group::Status, Fault::None).await.is_err());
    assert_eq!(invalid.sends(Group::Status), 0);
    for (g, l, r) in [
        (
            Group::Status,
            Local::Status(pilot.other_status),
            Remote::Status("fixture-done".into()),
        ),
        (
            Group::Labels,
            Local::Labels([9999].into()),
            Remote::Labels(["new-label".into()].into()),
        ),
        (
            Group::Comments,
            Local::Comments(vec!["new".into()]),
            Remote::Comments(vec!["new".into()]),
        ),
    ] {
        Box::pin(exchange(c, key, labels, g, l, r)).await?;
    }
    let mut x = c.rehearse(key.clone(), labels.clone()).await?;
    x.enable(Group::Comments, true);
    x.edit_remote(Remote::Comments(vec!["remote".into()]));
    x.edit_local(Local::Comments(vec!["local".into()]));
    assert_eq!(x.cycle(Group::Comments, Fault::None).await?, Outcome::Review);
    x.edit_local(Local::Comments(vec!["remote".into()]));
    assert_eq!(x.cycle(Group::Comments, Fault::None).await?, Outcome::Review);
    assert_eq!(x.sends(Group::Comments), 0);
    Ok(())
}

async fn exercise(app: &Application, provider: Provider, raw: &str) -> laravel::Result<()> {
    let f: Fixture = serde_json::from_str(raw).unwrap();
    let pilot = Pilot::new(provider, &f).await?;
    let digest = manifest(&f.page, provider);
    // A separate, fixed report pins the independently serialized fixture,
    // including links. Never generate this expectation from a successful run.
    let expected: Value = serde_json::from_str(match provider {
        Provider::Linear => include_str!("../../crates/sync-linear/tests/fixtures/expected-report.json"),
        Provider::GitHub => include_str!("../../crates/sync-github/tests/fixtures/expected-report.json"),
        Provider::GitLab => include_str!("../../crates/sync-gitlab/tests/fixtures/expected-report.json"),
        _ => unreachable!("separate catalog_sync suite for read-only adapters"),
    })
    .unwrap();
    assert_eq!(expected["scope"], "synthetic_fixture_only");
    assert_eq!(expected["manifest"], digest);
    assert_eq!(expected["edges"], f.page.edges.len());
    let known = f
        .page
        .nodes
        .iter()
        .find(|n| n.key.kind == "issue" && n.key.source_id() == f.known_issue)
        .unwrap();
    let key = known.key.clone();
    let Field::Set(values) = &known.fields["labels"] else {
        panic!("labels")
    };
    let mut labels: Labels = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let Field::Text(s) = v else { panic!("label id") };
            (s.clone(), i as i64 + 1)
        })
        .collect();
    labels.insert("new-label".into(), 9999);
    let original = Snapshot(f.page);
    assert_eq!(original.0.nodes.len(), f.expected);
    assert!(pilot.connection.run(&original, "wrong-profile", None).await.is_err());
    let preview = pilot.run(&original, None).await?;
    assert_eq!(preview["provider"], provider.name());
    assert_eq!(preview["create"], f.expected);
    assert_eq!(preview["write"], false);
    assert_eq!(preview["full_fidelity"], false);
    app.assert_database_empty("issues").await;
    let mut gap = original.clone();
    gap.0.complete = false;
    assert!(pilot.run(&gap, Some(&preview)).await.is_err());
    let mut gap = original.clone();
    gap.0
        .nodes
        .iter_mut()
        .find(|n| n.key == key)
        .unwrap()
        .fields
        .remove("labels");
    assert!(pilot.run(&gap, None).await.is_err());
    if provider == Provider::Linear {
        let mut archived = original.clone();
        archived
            .0
            .nodes
            .iter_mut()
            .find(|n| n.key == key)
            .unwrap()
            .fields
            .insert(
                "archived_at".into(),
                Field::Time("2026-12-14T00:00:00Z".parse().unwrap()),
            );
        assert!(pilot.run(&archived, None).await.is_err());
        assert!(pilot.run(&archived, Some(&preview)).await.is_err());
    }
    let mut dangling = original.clone();
    dangling.0.edges[0].to = Key::global("issue", "missing");
    assert!(pilot.run(&dangling, None).await.is_err());
    let mut duplicate = original.clone();
    duplicate.0.nodes.push(original.0.nodes[0].clone());
    assert!(pilot.run(&duplicate, None).await.is_err());
    app.assert_database_empty("sync_catalog_reports").await;
    let report = pilot.run(&original, Some(&preview)).await?;
    assert_eq!(report["provider"], provider.name());
    assert_eq!(report["manifest"], digest);
    assert_eq!(report["write"], false);
    assert_eq!(report["full_fidelity"], false);
    assert_eq!(report["matched"], f.expected);
    for field in [
        "manifest",
        "provider",
        "write",
        "full_fidelity",
        "expected",
        "matched",
        "missing",
        "extra",
        "duplicates",
    ] {
        assert_eq!(report[field], expected[field], "{field}");
    }
    assert_eq!(preview["kinds"], expected["by_kind"]);
    for kind in provider.kinds() {
        let n = original.0.nodes.iter().filter(|n| n.key.kind == *kind).count();
        assert_eq!(report["by_kind"][*kind]["matched"], n);
        assert_eq!(preview["kinds"][*kind], n);
    }
    assert_eq!(
        db::query!("SELECT report->>'manifest' FROM sync_catalog_reports")
            .scalar::<String>()
            .await?,
        Some(digest)
    );
    assert_eq!(pilot.connection.describe().await?["mirror"], true);
    assert!(pilot.run(&original, Some(&preview)).await.is_err());
    let replay = pilot.run(&original, None).await?;
    assert_eq!(replay["unchanged"], f.expected);
    assert_eq!(replay["unchanged"], expected["replay_unchanged"]);
    let second = pilot.run(&original, Some(&replay)).await?;
    assert_eq!(second["manifest"], report["manifest"]);
    app.assert_database_count("external_entity_mappings", f.expected as u64)
        .await;
    let count = original.0.nodes.iter().filter(|n| n.key.kind == "issue").count();
    app.assert_database_count("issues", count as u64).await;

    let mut missing = original.clone();
    let gone = missing.0.nodes.pop().unwrap().key;
    missing.0.edges.retain(|e| e.from != gone && e.to != gone);
    assert!(pilot.run(&missing, None).await.is_err());
    let mut denied = original.clone();
    denied.0.nodes[0].visibility = Visibility::Unknown;
    assert!(pilot.run(&denied, None).await.is_err());
    app.assert_database_count("sync_catalog_reports", 2).await;
    let mut updated = original.clone();
    let issue = updated.0.nodes.iter_mut().find(|n| n.key == key).unwrap();
    issue.fields.insert("summary".into(), Field::Text("Mirror edit".into()));
    issue.updated_at = Some("2027-01-01T00:00:00Z".parse().unwrap());
    let delta = pilot.run(&updated, None).await?;
    assert_eq!(delta["update"], 1);
    assert!(pilot.run(&original, Some(&delta)).await.is_err());
    let result = pilot.run(&updated, Some(&delta)).await?;
    assert_eq!(result["manifest"], manifest(&updated.0, provider));
    assert_ne!(result["manifest"], report["manifest"]);
    app.assert_database_count("issues", count as u64).await;
    Box::pin(check_groups(&pilot, &key, &labels)).await?;
    // The public project catalog is not a delivery to the existing SCM
    // webhook integration and must not mint or replay development events.
    app.assert_database_empty("issue_dev_links").await;
    app.assert_database_empty("dev_commit_associations").await;

    db::query!("UPDATE issues SET summary='Local edit' WHERE summary='Mirror edit'")
        .update()
        .await?;
    let conflict = pilot.run(&updated, None).await?;
    assert_eq!(conflict["conflict"], 1);
    assert!(pilot.run(&updated, Some(&conflict)).await.is_err());
    assert!(pilot.connection.rehearse(key, labels).await.is_err());
    let name = provider.name();
    db::query!("UPDATE sync_connections SET can_read=false WHERE provider={name}")
        .update()
        .await?;
    assert!(pilot.run(&updated, None).await.is_err());
    app.assert_database_count("sync_catalog_reports", 3).await;
    Ok(())
}

#[laravel::test(app = test_app)]
async fn linear_manifest_mirror_and_groups(app: Application) -> laravel::Result<()> {
    Box::pin(exercise(
        &app,
        Provider::Linear,
        include_str!("../../crates/sync-linear/tests/fixtures/catalog.json"),
    ))
    .await
}
#[laravel::test(app = test_app)]
async fn github_manifest_mirror_and_groups(app: Application) -> laravel::Result<()> {
    Box::pin(exercise(
        &app,
        Provider::GitHub,
        include_str!("../../crates/sync-github/tests/fixtures/catalog.json"),
    ))
    .await
}
#[laravel::test(app = test_app)]
async fn gitlab_manifest_mirror_and_groups(app: Application) -> laravel::Result<()> {
    Box::pin(exercise(
        &app,
        Provider::GitLab,
        include_str!("../../crates/sync-gitlab/tests/fixtures/catalog.json"),
    ))
    .await
}

#[laravel::test(app = test_app)]
async fn only_operator_profiles_are_routable(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    create_organization_with_defaults(&owner, "Scoped profiles", None).await?;
    for p in ["linear", "github", "gitlab"] {
        let url = format!("/admin/sync/catalog/{p}");
        let list: Value = app.get(&url).acting_as(&owner).await.assert_ok().json();
        assert_eq!(list, json!({"sources":[]}));
        app.post(&format!("{url}/pilot/preview"))
            .acting_as(&owner)
            .json(json!({"binding":"0".repeat(64)}))
            .await
            .assert_status(404);
    }
    app.get("/admin/sync/catalog/unknown")
        .acting_as(&owner)
        .await
        .assert_status(404);
    Ok(())
}

#[laravel::test(app = test_app)]
async fn changed_readers_require_reapproval_before_rehearsal(app: Application) -> laravel::Result<()> {
    use app::models::{OrgRole, OrganizationMember};
    use laravel::model::create;

    let fixture: Fixture =
        serde_json::from_str(include_str!("../../crates/sync-github/tests/fixtures/catalog.json")).unwrap();
    let mut pilot = Pilot::new(Provider::GitHub, &fixture).await?;
    let data = Snapshot(fixture.page);
    let key = Key::global("issue", &fixture.known_issue);
    let labels: Labels = data
        .0
        .nodes
        .iter()
        .filter(|n| n.key.kind == "label")
        .enumerate()
        .map(|(i, n)| (n.key.source_id(), i as i64 + 1))
        .collect();
    let preview = pilot.run(&data, None).await?;
    pilot.run(&data, Some(&preview)).await?;
    let mut old = pilot.connection.rehearse(key.clone(), labels.clone()).await?;
    old.enable(Group::Comments, true);
    let added = User::factory().create().await?;
    create!(OrganizationMember {
        organization_id: pilot.actor.org as u64,
        user_id: added.id,
        role: OrgRole::Member,
        joined_at: laravel::now()
    })
    .await?;
    assert!(old.cycle(Group::Comments, Fault::None).await.is_err());
    drop(old);
    pilot.profile.mapping.readers.insert(added.id as i64);
    pilot.connection = pilot.profile.clone().connect(pilot.actor, Provider::GitHub)?;
    assert!(pilot.connection.rehearse(key.clone(), labels.clone()).await.is_err());
    assert!(pilot.run(&data, None).await.is_err());
    pilot.binding = pilot.connection.describe().await?["binding"].as_str().unwrap().into();
    let preview = pilot.run(&data, None).await?;
    pilot.run(&data, Some(&preview)).await?;
    pilot.connection.rehearse(key, labels).await?;
    app.assert_database_count("sync_catalog_reports", 2).await;
    Ok(())
}

#[laravel::test(app = test_app)]
async fn catalog_clocks_must_round_trip_and_never_regress(app: Application) -> laravel::Result<()> {
    let fixture: Fixture =
        serde_json::from_str(include_str!("../../crates/sync-gitlab/tests/fixtures/catalog.json")).unwrap();
    let pilot = Pilot::new(Provider::GitLab, &fixture).await?;
    let mut current = Snapshot(fixture.page);
    let stamp: integration_sync::Timestamp = "2026-12-13T09:00:00.123456Z".parse().unwrap();
    let kinds = ["issue", "comment"];
    for kind in kinds {
        let node = current.0.nodes.iter_mut().find(|n| n.key.kind == kind).unwrap();
        node.updated_at = Some(stamp);
        node.version = stamp.to_string();
    }
    let preview = pilot.run(&current, None).await?;
    assert_eq!(preview["create"], fixture.expected);
    // An adapter-independent guard checks the re-read before the signed
    // preview is compared. No target, mapping or checkpoint is written.
    for kind in kinds {
        let mut bad = current.clone();
        let node = bad.0.nodes.iter_mut().find(|n| n.key.kind == kind).unwrap();
        node.updated_at = Some("2026-12-13T09:00:00.123456001Z".parse().unwrap());
        for approval in [None, Some(&preview)] {
            let error = pilot.run(&bad, approval).await.unwrap_err();
            assert_eq!(error.status().as_u16(), 422, "{kind}");
        }
    }
    app.assert_database_empty("issues").await;
    app.assert_database_empty("external_entity_mappings").await;
    app.assert_database_empty("sync_catalog_reports").await;
    app.assert_database_empty("sync_checkpoints").await;
    pilot.run(&current, Some(&preview)).await?;
    let mut older = current.clone();
    for kind in kinds {
        let node = older.0.nodes.iter_mut().find(|n| n.key.kind == kind).unwrap();
        let stale: integration_sync::Timestamp = "2026-12-13T09:00:00.123455Z".parse().unwrap();
        node.updated_at = Some(stale);
        node.version = stale.to_string();
    }
    let conflict = pilot.run(&older, None).await?;
    assert_eq!(conflict["conflict"], 2);
    assert_eq!(conflict["unchanged"], fixture.expected - 2);
    let error = pilot.run(&older, Some(&conflict)).await.unwrap_err();
    assert_eq!(error.status().as_u16(), 409);
    app.assert_database_count("sync_catalog_reports", 1).await;
    let saved = db::query!("SELECT count(*) FROM external_entity_mappings WHERE source_updated_at={stamp}")
        .scalar::<i64>()
        .await?;
    assert_eq!(saved, Some(2));
    let replay = pilot.run(&current, None).await?;
    assert_eq!(replay["unchanged"], fixture.expected);
    pilot.run(&current, Some(&replay)).await?;
    app.assert_database_count("sync_catalog_reports", 2).await;
    Ok(())
}
