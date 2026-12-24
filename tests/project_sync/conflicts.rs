//! Synthetic conditional bridge only; the REST server asserts every request is GET.
use super::redmine::Server;
use app::{
    actions::sync::{
        exchange::{self, execute},
        graph::{self, Input},
        wizard::Actor,
    },
    models::{IssueSecurityLevel, IssueSecurityScheme, OrgRole, OrganizationMember, User},
    services::tiptap,
};
use integration_sync::Timestamp;
use laravel::{db, model::create, testing::prelude::*};
use serde_json::{Value, json};
use sync_redmine::bridge::{Fault, Note, Registration, Remote, Sandbox};

struct Fixture {
    owner: Actor,
    user: User,
    other: Option<Actor>,
    id: i64,
    issue: i64,
    in_progress: i64,
    remote: Registration,
}
impl Fixture {
    fn url(&self, action: &str) -> String {
        format!("/admin/sync/redmine/{}/{action}", self.id)
    }
    async fn status(&self) -> laravel::Result<Value> {
        Box::pin(exchange::status(self.owner, self.id)).await
    }
    async fn enable(&self, generation: i64, strategy: &str) -> laravel::Result<()> {
        Box::pin(exchange::configure(
            self.owner,
            self.id,
            generation,
            "bidirectional",
            strategy,
        ))
        .await
    }
    async fn run(&self, generation: i64) -> laravel::Result<()> {
        Box::pin(execute(self.id, generation)).await
    }
    async fn local(&self, text: &str) -> laravel::Result<()> {
        let issue = self.issue;
        db::query!("UPDATE issues SET summary={text},updated_at=clock_timestamp() WHERE id={issue}")
            .update()
            .await?;
        Ok(())
    }
    async fn summary(&self) -> laravel::Result<String> {
        let issue = self.issue;
        db::query!("SELECT summary FROM issues WHERE id={issue}")
            .scalar::<String>()
            .await?
            .or_abort(500)
    }
    async fn note(&self, text: &str) -> laravel::Result<i64> {
        let issue = self.issue;
        let author = self.owner.user;
        let body = tiptap::plain_text_to_doc(text);
        db::query!(
            "INSERT INTO comments(issue_id,author_id,body_text,body_json,created_at,updated_at)
          VALUES({issue},{author},{text},{body}::jsonb,clock_timestamp(),clock_timestamp()) RETURNING id"
        )
        .scalar::<i64>()
        .await?
        .or_abort(500)
    }
    fn source(&self, text: &str) {
        self.remote
            .edit(71, |r| {
                r.subject = text.into();
                r.revision += 1;
                r.updated_at = Some(Timestamp::now());
            })
            .unwrap();
    }
    async fn edit_both(&self) -> laravel::Result<()> {
        self.source("Source choice");
        self.local("Local choice").await
    }
    async fn diff(&self) -> laravel::Result<(i64, String)> {
        let status = self.status().await?;
        let row = &status["conflicts"][0];
        assert_eq!(row["field"], "subject", "{status}");
        assert_eq!(row["local"], "Local choice");
        Ok((
            row["id"].as_str().unwrap().parse().unwrap(),
            row["seal"].as_str().unwrap().to_owned(),
        ))
    }
}

async fn setup(s: &Server, second: bool) -> laravel::Result<Fixture> {
    let (user, id) = s.approved_graph().await?;
    let (owner, mut map) = super::graph::setup(user.id as i64).await?;
    let org = owner.org;
    let mut catalog = super::graph::catalog();
    let in_progress = db::query!("SELECT id FROM statuses WHERE organization_id={org} AND slug='in-progress'")
        .scalar::<i64>()
        .await?
        .or_abort(500)?;
    map.statuses.insert(4, in_progress);
    catalog.statuses.push(sync_redmine::graph::Named {
        id: 4,
        name: "In progress".into(),
    });
    let mut other = None;
    if second {
        let admin = User::factory().create().await?;
        create!(OrganizationMember {
            organization_id: org as u64,
            user_id: admin.id,
            role: OrgRole::Admin,
            joined_at: laravel::now()
        })
        .await?;
        map.users.insert(10, admin.id as i64);
        other = Some(Actor {
            org,
            user: admin.id as i64,
        });
    }
    let audience = map.users.keys().copied().collect::<std::collections::BTreeSet<_>>();
    let source = Input::Rest(catalog);
    let preview = Box::pin(graph::preview(owner, id, source.clone(), map.clone())).await?;
    let revision = Box::pin(graph::approve(owner, id, source.clone(), map.clone(), &preview)).await?;
    let result = Box::pin(graph::apply(owner, id, revision, source, map)).await?;
    let issue = result.context.issues[&71];
    let remote = Sandbox::register(
        &s.url,
        "compasify-m12-bridge-sandbox-v1",
        (71..=72)
            .map(|key| Remote::fixture(key, 7, format!("Restored {key}"), 3, audience.clone(), 9))
            .collect(),
    )
    .unwrap();
    Ok(Fixture {
        owner,
        user,
        other,
        id,
        issue,
        in_progress,
        remote,
    })
}

#[laravel::test]
async fn conflicts_all_strategies_live_http_approval_and_echo() -> laravel::Result<()> {
    let s = Server::isolated(None, true).await;
    s.app
        .scope(async || {
            let f = Box::pin(setup(&s, false)).await?;
            let before: Value = s
                .app
                .get(f.url("conflicts"))
                .acting_as(&f.user)
                .await
                .assert_ok()
                .json();
            assert_eq!(before["available"], true);
            assert_eq!(before["mode"], "mirror");
            let opts = |generation: &str| json!({"generation":generation,"mode":"bidirectional","strategy":"queue"});
            s.app
                .post(f.url("mode"))
                .acting_as(&f.user)
                .json(opts("0"))
                .await
                .assert_ok();
            s.app
                .post(f.url("mode"))
                .acting_as(&f.user)
                .json(opts("0"))
                .await
                .assert_status(409);
            f.edit_both().await?;
            s.app
                .post(f.url("cycle"))
                .acting_as(&f.user)
                .json(json!({"generation":"1"}))
                .await
                .assert_ok();
            let (op, seal) = f.diff().await?;
            assert_eq!(f.remote.attempts(), 0);
            let approve =
                |id: i64, stamp: &str| json!({"id":id.to_string(),"generation":"1","choice":"source","seal":stamp});
            f.source("Changed after review");
            assert!(f.status().await?["conflicts"].as_array().unwrap().is_empty());
            s.app
                .post(f.url("resolve"))
                .acting_as(&f.user)
                .json(approve(op, &seal))
                .await
                .assert_status(409);
            f.run(1).await?;
            let (op, renewed) = f.diff().await?;
            assert_ne!(renewed, seal);
            s.app
                .post(f.url("resolve"))
                .acting_as(&f.user)
                .json(approve(op, &renewed))
                .await
                .assert_ok();
            assert_eq!(f.summary().await?, "Changed after review");
            s.app
                .post(f.url("resolve"))
                .acting_as(&f.user)
                .json(approve(op, &renewed))
                .await
                .assert_status(409);
            for (generation, strategy, winner) in [
                (2, "source_wins", "Source choice"),
                (3, "compasify_wins", "Local choice"),
                (4, "last_write_wins", "Local choice"),
            ] {
                f.enable(generation - 1, strategy).await?;
                // Distinct values every time, including when a previous choice won.
                f.source(&format!("Source {generation}"));
                f.local(&format!("Local {generation}")).await?;
                if generation == 4 {
                    f.remote
                        .edit(71, |r| r.subject_at = Some("2024-01-01T00:00:00Z".parse().unwrap()))
                        .unwrap();
                }
                f.run(generation).await?;
                let wanted = winner.replace("choice", &generation.to_string());
                assert_eq!(f.summary().await?, wanted);
                assert_eq!(f.remote.snapshot(71).unwrap().subject, wanted);
                let sent = f.remote.sent();
                f.run(generation).await?;
                f.run(generation).await?;
                assert_eq!(f.remote.sent(), sent);
                assert_eq!(f.status().await?["blocked"], 0);
            }
            f.edit_both().await?;
            f.remote.edit(71, |r| r.clock_trusted = false).unwrap();
            f.run(4).await?;
            f.diff().await?;
            assert_eq!(f.remote.sent(), 2);
            Ok(())
        })
        .await
}

#[laravel::test]
async fn conflicts_status_and_additive_notes_recover_lost_ack_without_echo() -> laravel::Result<()> {
    let s = Server::isolated(None, true).await;
    s.app
        .scope(async || {
            let f = Box::pin(setup(&s, false)).await?;
            f.enable(0, "queue").await?;
            f.remote
                .edit(71, |r| {
                    r.status_id = 4;
                    r.revision += 1;
                    r.notes.push(Note {
                        id: 101,
                        author_id: 9,
                        private: false,
                        created_at: Timestamp::now(),
                        body: "Inbound".into(),
                        origin: None,
                    });
                })
                .unwrap();
            f.run(1).await?;
            let issue = f.issue;
            assert_eq!(
                db::query!("SELECT status_id FROM issues WHERE id={issue}")
                    .scalar::<i64>()
                    .await?,
                Some(f.in_progress)
            );
            assert_eq!(
                db::query!("SELECT count(*) FROM comments WHERE issue_id={issue} AND body_text='Inbound'")
                    .scalar::<i64>()
                    .await?,
                Some(1)
            );
            assert_eq!(f.remote.attempts(), 0);
            let org = f.owner.org;
            db::query!(
                "UPDATE issues SET status_id=(SELECT id FROM statuses WHERE organization_id={org} AND slug='to-do')
            WHERE id={issue}"
            )
            .update()
            .await?;
            f.run(1).await?;
            assert_eq!(f.remote.snapshot(71).unwrap().status_id, 3);
            let failed: laravel::Result<()> = db::transaction(async |_| {
                f.note("Rolled back").await?;
                assert_eq!(f.status().await?["pending"], 1);
                Err(laravel::abort(409))
            })
            .await;
            assert!(failed.is_err());
            assert_eq!(f.status().await?["pending"], 0);
            f.note("One append").await?;
            f.remote.fault(Fault::AfterSend).unwrap();
            f.run(1).await?;
            assert_eq!(f.status().await?["uncertain"], 1);
            assert!(exchange::configure(f.owner, f.id, 1, "mirror", "queue").await.is_err());
            for _ in 0..2 {
                f.run(1).await?;
            }
            assert_eq!(f.status().await?["uncertain"], 0);
            assert_eq!(f.remote.attempts(), 2);
            assert_eq!(f.remote.sent(), 2);
            assert_eq!(f.remote.snapshot(71).unwrap().notes.len(), 2);
            assert_eq!(
                db::query!(
                    "SELECT count(*) FROM comments WHERE issue_id={issue}
          AND body_text IN ('Inbound','One append')"
                )
                .scalar::<i64>()
                .await?,
                Some(2)
            );
            assert_eq!(f.status().await?["blocked"], 0);
            Ok(())
        })
        .await
}

#[laravel::test]
async fn conflicts_live_acl_denial_and_missing_origin_never_export_or_delete() -> laravel::Result<()> {
    let s = Server::isolated(None, true).await;
    s.app
        .scope(async || {
            let f = Box::pin(setup(&s, false)).await?;
            f.enable(0, "queue").await?;
            let org = f.owner.org;
            let issue = f.issue;
            let scheme = create!(IssueSecurityScheme {
                organization_id: org as u64,
                name: "Confidential"
            })
            .await?;
            let level = create!(IssueSecurityLevel {
                issue_security_scheme_id: scheme.id,
                name: "Hidden",
                is_default: false
            })
            .await?;
            let private = level.id as i64;
            db::query!("UPDATE issues SET security_level_id={private} WHERE id={issue}")
                .update()
                .await?;
            f.note("Never export this").await?;
            db::query!("UPDATE issues SET security_level_id=NULL WHERE id={issue}")
                .update()
                .await?;
            f.run(1).await?;
            assert_eq!(f.status().await?["blocked"], 1);
            f.note("Visible only here").await?;
            for i in 0..6 {
                f.remote
                    .edit(71, |r| {
                        r.viewers = Some([9].into());
                        r.active = true;
                        r.can_note = true;
                        r.conditional = true;
                        match i {
                            0 => r.viewers = None,
                            1 => r.viewers = Some([9, 11].into()),
                            2 => r.can_note = false,
                            3 => r.conditional = false,
                            4 => r.active = false,
                            _ => r.can_read = false,
                        }
                        r.acl_revision += 1;
                    })
                    .unwrap();
                f.run(1).await?;
                let result = f.status().await?;
                assert!(result["blocked"].as_i64().unwrap() >= 2);
                assert!(!result.to_string().contains("Visible only"));
                assert_eq!(f.remote.attempts(), 0);
                assert_eq!(f.summary().await?, "Restored 71");
            }
            let user = f.owner.user;
            db::query!("UPDATE organization_members SET role='member' WHERE user_id={user} AND organization_id={org}")
                .update()
                .await?;
            assert!(f.run(1).await.is_err());
            assert_eq!(f.remote.attempts(), 0);
            Ok(())
        })
        .await
}

#[laravel::test]
async fn conflicts_recheck_permissions_before_retry_and_serialize_late_ack() -> laravel::Result<()> {
    let s = Server::isolated(None, true).await;
    s.app
        .scope(async || {
            let f = Box::pin(setup(&s, false)).await?;
            f.enable(0, "queue").await?;
            f.local("May already have landed").await?;
            f.remote.fault(Fault::AfterSend).unwrap();
            f.run(1).await?;
            assert_eq!(f.remote.sent(), 1);
            f.local("Restored 71").await?;
            f.remote.fault(Fault::Read).unwrap();
            f.run(1).await?;
            assert_eq!(f.status().await?["uncertain"], 1);
            assert_eq!(f.summary().await?, "Restored 71");
            assert_eq!(f.remote.sent(), 1);
            f.run(1).await?;
            assert_eq!(f.remote.sent(), 2);
            assert_eq!(f.remote.snapshot(71).unwrap().subject, "Restored 71");
            f.note("Possible retry").await?;
            f.remote.fault(Fault::BeforeSend).unwrap();
            f.run(1).await?;
            assert_eq!(f.remote.attempts(), 3);
            assert_eq!(f.remote.sent(), 2);
            f.remote
                .edit(71, |r| {
                    r.acl_revision += 1;
                    r.viewers = None;
                })
                .unwrap();
            f.run(1).await?;
            assert_eq!(f.remote.attempts(), 3);
            assert_eq!(f.status().await?["uncertain"], 1);
            assert!(f.remote.snapshot(71).unwrap().notes.is_empty());
            Ok(())
        })
        .await
}

#[laravel::test]
async fn conflicts_mode_revision_and_journal_identity_are_fenced() -> laravel::Result<()> {
    let s = Server::isolated(None, true).await;
    s.app
        .scope(async || {
            let f = Box::pin(setup(&s, false)).await?;
            f.enable(0, "queue").await?;
            f.note("Verified new source ID").await?;
            f.run(1).await?;
            let notes = f.remote.snapshot(71).unwrap().notes;
            assert_eq!(notes.len(), 1);
            assert!(notes[0].id > 98);
            f.remote
                .edit(71, |r| {
                    r.notes.push(Note {
                        id: 98,
                        author_id: 9,
                        private: false,
                        created_at: Timestamp::now(),
                        body: "Collision with private original".into(),
                        origin: None,
                    })
                })
                .unwrap();
            f.run(1).await?;
            assert_eq!(f.status().await?["blocked"], 1);
            let issue = f.issue;
            assert_eq!(
                db::query!(
                    "SELECT count(*) FROM comments WHERE issue_id={issue}
            AND body_text='Collision with private original'"
                )
                .scalar::<i64>()
                .await?,
                Some(0)
            );
            f.note("Discard on mode switch").await?;
            exchange::configure(f.owner, f.id, 1, "paused", "queue").await?;
            assert!(f.run(1).await.is_err());
            assert_eq!(f.remote.sent(), 1);
            let Fixture { owner, id, remote, .. } = f;
            drop(remote);
            assert_eq!(exchange::status(owner, id).await?["mode"], "paused");
            exchange::configure(owner, id, 2, "mirror", "queue").await?;
            assert_eq!(exchange::status(owner, id).await?["mode"], "mirror");
            assert!(
                exchange::configure(owner, id, 3, "bidirectional", "queue")
                    .await
                    .is_err()
            );
            Ok(())
        })
        .await
}

#[laravel::test]
async fn conflicts_without_opt_in_and_stale_manual_choice_never_write() -> laravel::Result<()> {
    let s = Server::start().await;
    s.app
        .scope(async || {
            let f = Box::pin(setup(&s, false)).await?;
            assert_eq!(f.status().await?["available"], false);
            assert!(f.enable(0, "queue").await.is_err());
            f.local("Mirror is not authority").await?;
            assert_eq!(f.remote.attempts(), 0);
            Ok::<(), laravel::Error>(())
        })
        .await?;
    drop(s);
    let s = Server::isolated(None, true).await;
    s.app
        .scope(async || {
            let f = Box::pin(setup(&s, false)).await?;
            f.enable(0, "queue").await?;
            f.edit_both().await?;
            f.run(1).await?;
            let (op, seal) = f.diff().await?;
            exchange::resolve(f.owner, f.id, 1, op, &seal, "source").await?;
            f.source("Restored 71");
            f.run(1).await?;
            let (_, new) = f.diff().await?;
            assert_ne!(new, seal);
            assert_eq!(f.remote.attempts(), 0);
            let org = f.owner.org;
            let actor = f.owner.user;
            let id = f.id;
            app::actions::sync::revise(actor, org, id, &json!({"different":true})).await?;
            assert!(f.run(1).await.is_err());
            assert_eq!(f.remote.attempts(), 0);
            Ok(())
        })
        .await
}

async fn decision(
    actor: Actor,
    id: i64,
    op: i64,
    seal: &str,
    choice: &str,
    ready: &tokio::sync::Barrier,
) -> laravel::Result<(i32, bool)> {
    db::transaction(async |_| {
        let pid = db::query!("SELECT pg_backend_pid()")
            .scalar::<i32>()
            .await?
            .or_abort(500)?;
        ready.wait().await;
        let accepted = match Box::pin(exchange::resolve(actor, id, 1, op, seal, choice)).await {
            Ok(()) => true,
            Err(e) => {
                assert_eq!(e.status().as_u16(), 409);
                false
            }
        };
        Ok((pid, accepted))
    })
    .await
}

/// Two committed, independently visible transactions against Laravel's
/// exclusive temporary slot, never a configured non-test database.
#[laravel::test(app = app::testing::create)]
async fn conflicts_two_independent_approvers_one_audit_one_decision(_app: Application) -> laravel::Result<()> {
    let slot = db::query!("SELECT current_database()::text")
        .scalar::<String>()
        .await?
        .unwrap();
    let connection = db::default_connection()?;
    let laravel::config::database::Source::Url(base) = &connection.configuration().source else {
        panic!("the dedicated test slot requires a PostgreSQL URL")
    };
    let mut url = url::Url::parse(base).unwrap();
    let prefix = format!("{}_", url.path().trim_start_matches('/'));
    assert!(
        slot.strip_prefix(&prefix)
            .is_some_and(|tail| tail.parse::<u32>().is_ok())
    );
    url.set_path(&format!("/{slot}"));
    // The workers commit rows. Committing the slot's claim too makes the next test rebuild it.
    db::query!("COMMIT").statement().await?;
    let s = Server::isolated(Some(url.as_str()), true).await;
    s.app.boot().await?;
    s.app
        .scope(async || {
            assert_eq!(
                db::query!("SELECT current_database()::text").scalar::<String>().await?,
                Some(slot)
            );
            let f = Box::pin(setup(&s, true)).await?;
            f.enable(0, "queue").await?;
            f.edit_both().await?;
            f.run(1).await?;
            let (op, seal) = f.diff().await?;
            let id = f.id;
            let other = f.other.unwrap();
            let gate = tokio::sync::Barrier::new(2);
            let (left, right) = tokio::time::timeout(std::time::Duration::from_secs(15), async {
                tokio::join!(
                    decision(f.owner, id, op, &seal, "source", &gate),
                    decision(other, id, op, &seal, "compasify", &gate)
                )
            })
            .await
            .expect("approvers deadlocked");
            let (pid1, accepted) = left?;
            let (pid2, second) = right?;
            assert_ne!(pid1, pid2);
            assert_ne!(accepted, second);
            f.run(1).await?;
            f.run(1).await?;
            let expected = if accepted { "Source choice" } else { "Local choice" };
            assert_eq!(f.summary().await?, expected);
            assert_eq!(f.remote.snapshot(71).unwrap().subject, expected);
            assert_eq!(f.remote.sent(), usize::from(second));
            let org = f.owner.org;
            assert_eq!(
                db::query!(
                    "SELECT count(*) FROM audit_logs WHERE organization_id={org}
            AND action='exchange.resolved' AND target_id={id}"
                )
                .scalar::<i64>()
                .await?,
                Some(1)
            );
            // This is an isolated database slot; immutable tenant history stays in the slot until teardown.
            super::sync_apps::uninstall(f.owner).await?;
            // Release this fixture's mode and dependent intents before their
            // immutable mapping revision is removed with the test connection.
            db::query!("DELETE FROM sync_exchange_modes WHERE connection_id={id}")
                .delete()
                .await?;
            db::query!("DELETE FROM sync_app_links WHERE connection_id={id}")
                .delete()
                .await?;
            db::query!("DELETE FROM sync_connections WHERE organization_id={org} AND (id={id} OR provider='sample')")
                .delete()
                .await?;
            db::query!("DELETE FROM issues WHERE organization_id={org}")
                .delete()
                .await?;
            db::query!("DELETE FROM projects WHERE organization_id={org}")
                .delete()
                .await?;
            Ok(())
        })
        .await
}

#[laravel::test]
async fn conflicts_hidden_journal_ids_never_reenter_the_allocator() -> laravel::Result<()> {
    let s = Server::isolated(None, true).await;
    s.app
        .scope(async || {
            let f = Box::pin(setup(&s, false)).await?;
            f.enable(0, "queue").await?;
            f.note("First original").await?;
            f.run(1).await?;
            let first = f.remote.snapshot(71).unwrap().notes[0].id;
            assert!(first > 98);
            // The greatest consumed identity may have come from the other side.
            f.remote
                .edit(71, |r| {
                    r.notes.push(Note {
                        id: 111,
                        author_id: 9,
                        private: false,
                        created_at: Timestamp::now(),
                        body: "Retained locally".into(),
                        origin: None,
                    });
                    r.revision += 1;
                })
                .unwrap();
            f.run(1).await?;
            f.remote
                .edit(71, |r| {
                    r.notes.clear();
                    r.revision += 1;
                })
                .unwrap();
            f.note("Second original").await?;
            f.remote.fault(Fault::AfterSend).unwrap();
            f.run(1).await?;
            assert_eq!(f.status().await?["uncertain"], 1);
            f.run(1).await?;
            f.run(1).await?;
            let notes = f.remote.snapshot(71).unwrap().notes;
            assert_eq!(notes.len(), 1);
            assert!(notes[0].id > 111);
            assert_eq!(f.remote.sent(), 2);
            assert_eq!(f.remote.attempts(), 2);
            let status = f.status().await?;
            assert_eq!(status["uncertain"], 0);
            assert_eq!(status["blocked"], 1);
            let issue = f.issue;
            assert_eq!(
                db::query!(
                    "SELECT count(*) FROM sync_exchange_notes n JOIN comments c ON c.id=n.comment_id
            WHERE c.issue_id={issue} AND c.body_text IN ('First original','Retained locally','Second original')"
                )
                .scalar::<i64>()
                .await?,
                Some(3)
            );
            for bad in [" ", "Tab\tin title", " trailing "] {
                f.local(bad).await?;
                f.run(1).await?;
                assert_eq!(f.status().await?["uncertain"], 0);
                assert_eq!(f.remote.attempts(), 2);
            }
            Ok(())
        })
        .await
}

#[laravel::test]
async fn conflicts_fresh_pending_precedes_full_page_of_blocked_retries() -> laravel::Result<()> {
    let s = Server::isolated(None, true).await;
    s.app
        .scope(async || {
            let f = Box::pin(setup(&s, false)).await?;
            f.enable(0, "queue").await?;
            let issue = f.issue;
            let owner = f.owner.user;
            let id = f.id;
            // A full page of already quarantined, non-projectable rich comments.
            db::query!(
                "INSERT INTO comments(issue_id,author_id,body_text,body_json,created_at,updated_at)
            SELECT {issue},{owner},'Not a plain note','[]'::jsonb,now(),now() FROM generate_series(1,1000)"
            )
            .statement()
            .await?;
            assert_eq!(
                db::query!(
                    "UPDATE sync_exchange_intents SET state='blocked'
            WHERE connection_id={id} AND field='note'"
                )
                .update()
                .await?,
                1000
            );
            f.local("Fresh title").await?;
            f.remote.fault(Fault::AfterSend).unwrap();
            f.run(1).await?;
            assert_eq!(f.remote.snapshot(71).unwrap().subject, "Fresh title");
            assert_eq!(f.remote.sent(), 1);
            let status = f.status().await?;
            assert_eq!(status["uncertain"], 1);
            assert_eq!(status["blocked"], 1000);
            Ok(())
        })
        .await
}

#[laravel::test]
async fn sync_apps_exchange_after_disabled_batch_and_receipt_only_recovery() -> laravel::Result<()> {
    let server = Server::isolated(None, true).await;
    server
        .app
        .scope(async || {
            super::sync_apps::fill_disabled().await?;
            let f = Box::pin(setup(&server, false)).await?;
            let id = f.id;
            f.enable(0, "queue").await?;
            f.local("Retain the unknown intent").await?;
            f.remote.fault(Fault::AfterSend).unwrap();
            exchange::dispatch_due().await?;
            assert_eq!((f.remote.sent(), f.remote.attempts()), (1, 1));
            let op = db::query!("SELECT id FROM sync_exchange_intents WHERE connection_id={id} AND state='uncertain'")
                .scalar::<i64>()
                .await?
                .unwrap();
            super::sync_apps::uninstall(f.owner).await?;
            assert!(f.run(1).await.is_err());
            assert!(exchange::reconcile(f.owner, id, op).await.is_err());
            let installed = super::sync_apps::grant(f.owner, "redmine", None).await?;
            // Reauthorize the new installation with the bridge's fixed sandbox identity.
            let mut settings = server.settings(installed, Some(id));
            settings["password"] = "fixture-key".into();
            server
                .app
                .post("/admin/sync/redmine/connections")
                .acting_as(&f.user)
                .json(settings)
                .await
                .assert_ok();
            assert!(f.run(1).await.is_err());
            assert!(exchange::configure(f.owner, id, 1, "mirror", "queue").await.is_err());
            f.remote
                .edit(71, |r| {
                    r.can_subject = false;
                    r.can_status = false;
                    r.can_note = false;
                })
                .unwrap();
            f.remote.fault(Fault::Read).unwrap();
            assert!(exchange::reconcile(f.owner, id, op).await.is_err());
            exchange::reconcile(f.owner, id, op).await?;
            assert_eq!((f.remote.sent(), f.remote.attempts()), (1, 1));
            exchange::configure(f.owner, id, 1, "mirror", "queue").await?;
            Ok(())
        })
        .await
}

#[laravel::test]
async fn sync_apps_absence_needs_independent_owner_proof_and_never_resends() -> laravel::Result<()> {
    let server = Server::isolated(None, true).await;
    server
        .app
        .scope(async || {
            let f = Box::pin(setup(&server, true)).await?;
            let id = f.id;
            f.enable(0, "queue").await?;
            f.local("Check before retry").await?;
            f.remote.fault(Fault::BeforeSend).unwrap();
            f.run(1).await?;
            f.run(1).await?;
            let op = db::query!("SELECT id FROM sync_exchange_intents WHERE connection_id={id} AND state='uncertain'")
                .scalar::<i64>()
                .await?
                .unwrap();
            let digest = "3".repeat(64);
            assert!(exchange::review_absence(f.owner, id, op, &digest, false).await.is_err());
            super::sync_apps::change(f.owner, "redmine", None, json!({"action":"disable"})).await?;
            exchange::review_absence(f.owner, id, op, &digest, false).await?;
            assert!(exchange::review_absence(f.owner, id, op, &digest, true).await.is_err());
            let other = f.other.unwrap();
            let org = other.org;
            let user = other.user;
            assert!(exchange::review_absence(other, id, op, &digest, true).await.is_err());
            db::query!("UPDATE organization_members SET role='owner' WHERE user_id={user} AND organization_id={org}")
                .update()
                .await?;
            assert!(
                exchange::review_absence(other, id, op, &"4".repeat(64), true)
                    .await
                    .is_err()
            );
            exchange::review_absence(other, id, op, &digest, true).await?;
            assert_eq!(
                db::query!(
                    "SELECT count(*) FROM audit_logs WHERE organization_id={org} AND target_id={id}
            AND action IN ('exchange.absence_submitted','exchange.absence_confirmed')"
                )
                .scalar::<i64>()
                .await?,
                Some(2)
            );
            assert_eq!((f.remote.sent(), f.remote.attempts()), (0, 1));
            Ok(())
        })
        .await
}
