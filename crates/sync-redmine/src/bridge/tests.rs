use super::*;
use crate::{Operator, Settings};

const OP: &str = "compasify:7:1:501";

fn client(url: &str, key: &str) -> Client {
    let origin = url.trim_end_matches("/redmine");
    Client::new(
        Settings {
            base_url: url.into(),
            auth_type: Auth::ApiKey,
            username: None,
            password: key.into(),
            custom_ca_pem: None,
            acknowledge_http: true,
        },
        &Operator {
            http_origins: vec![origin.into()],
            private_origins: vec![origin.into()],
        },
    )
    .unwrap()
}

fn issue(id: i64) -> Remote {
    Remote::fixture(id, 7, "Original", 3, BTreeSet::from([9]), 9)
}

fn fixture(port: u16) -> (Registration, Sandbox) {
    let url = format!("http://127.0.0.1:{port}");
    let handle = Sandbox::register(&url, OPT_IN, vec![issue(71), issue(72)]).unwrap();
    let bridge = Sandbox::open(&client(&url, "fixture-key"), OPT_IN).unwrap();
    (handle, bridge)
}

#[test]
fn registration_is_opt_in_ephemeral_and_never_rebinds_an_old_permit() {
    let url = "http://127.0.0.1:20141";
    let local = client(url, "fixture-key");
    assert!(Sandbox::open(&local, OPT_IN).is_err());
    assert!(Sandbox::register("https://example.invalid", OPT_IN, vec![]).is_err());
    assert!(Sandbox::register(url, "", vec![]).is_err());
    assert!(Sandbox::register(url, OPT_IN, vec![issue(71), issue(71)]).is_err());
    let (owner, old) = fixture(20141);
    assert!(Sandbox::register(url, OPT_IN, vec![]).is_err());
    assert!(Sandbox::open(&local, "v0").is_err());
    assert!(Sandbox::open(&client(url, "other-synthetic-key"), OPT_IN).is_err());
    assert!(Sandbox::open(&client(&format!("{url}/redmine"), "fixture-key"), OPT_IN).is_err());
    assert_eq!(owner.instance(), old.instance());
    let expected = old.read(71, OP).unwrap();
    drop(owner);
    assert!(old.read(71, OP).is_err());
    assert!(old.send(&expected, &Change::Status(4), OP).is_err());
    let (replacement, new) = fixture(20141);
    assert_ne!(replacement.instance(), old.instance());
    assert!(new.send(&expected, &Change::Status(4), OP).is_err());
    new.shared.lock().unwrap().created -= LEASE;
    assert!(Sandbox::open(&local, OPT_IN).is_err());
    assert!(new.read(71, OP).is_err());
    assert_eq!(replacement.sent(), 0);
}

#[test]
fn conditional_fields_and_append_only_notes_have_typed_scoped_receipts() {
    let (owner, bridge) = fixture(20142);
    let expected = bridge.read(71, OP).unwrap();
    let subject = Change::Subject("Updated".into());
    bridge.send(&expected, &subject, OP).unwrap();
    let changed = bridge.read(71, OP).unwrap();
    let receipt = changed.receipt.as_ref().unwrap();
    assert_eq!(receipt.op, OP);
    assert!(receipt.matches(&subject));
    assert_eq!(receipt.checksum(), subject.checksum());
    assert!(!receipt.matches(&Change::Note("Updated".into())));
    assert_eq!(
        (receipt.prior_revision, receipt.revision, receipt.acl_revision),
        (1, 2, 1)
    );
    assert_eq!(changed.subject, "Updated");
    assert_eq!(changed.subject_at, changed.updated_at);
    assert_eq!(changed.status_at, expected.status_at);
    assert!(changed.epoch() > expected.epoch());
    assert!(bridge.read(72, OP).is_err());
    assert!(bridge.read(71, "another-operation").unwrap().receipt.is_none());

    let expected = bridge.read(71, "status").unwrap();
    bridge.send(&expected, &Change::Status(4), "status").unwrap();
    let expected = bridge.read(71, "append").unwrap();
    assert_eq!(expected.status_id, 4);
    assert_eq!(expected.status_at, expected.updated_at);
    assert_eq!(expected.subject_at, changed.subject_at);
    bridge
        .send(&expected, &Change::Note("A note".into()), "append")
        .unwrap();
    let changed = bridge.read(71, "append").unwrap();
    let note = &changed.notes[0];
    assert_eq!(note.origin.as_deref(), Some("append"));
    assert!(!note.private);
    assert_eq!(note.author_id, 9);
    assert_eq!(changed.receipt.unwrap().note_id, Some(note.id));
    assert_eq!(changed.status_at, expected.status_at);
    assert_eq!(changed.subject_at, expected.subject_at);
    assert_eq!(owner.sent(), 3);
}

#[test]
fn status_and_subject_clocks_never_inherit_unrelated_edits() {
    let (owner, bridge) = fixture(20143);
    let initial = bridge.read(71, "").unwrap();
    let timestamp = "2026-01-01T00:00:00Z".parse::<Timestamp>().unwrap();
    owner
        .edit(71, |r| {
            r.subject = "New".into();
            r.updated_at = Some(timestamp);
            r.revision += 1;
        })
        .unwrap();
    let new = bridge.read(71, "").unwrap();
    assert_eq!(new.subject_at, Some(timestamp));
    assert_eq!(new.status_at, initial.status_at);
    owner.edit(71, |r| r.status_id += 1).unwrap();
    let uncertain = bridge.read(71, "").unwrap();
    assert_eq!(uncertain.subject_at, new.subject_at);
    assert_eq!(uncertain.status_at, None);
}

#[test]
fn permissions_version_and_unsupported_or_unknown_audiences_fail_closed() {
    let (owner, bridge) = fixture(20144);
    assert!(matches!(bridge.read(73, OP), Err(Failure::Missing)));
    for field in ["version", "conditional", "read", "pause", "revision", "acl"] {
        owner
            .edit(71, |r| {
                *r = issue(71);
                match field {
                    "version" => r.version = 2,
                    "conditional" => r.conditional = false,
                    "read" => r.can_read = false,
                    "pause" => r.active = false,
                    "revision" => r.revision = 0,
                    _ => r.acl_revision = 0,
                }
            })
            .unwrap();
        assert!(matches!(bridge.read(71, OP), Err(Failure::Denied)));
    }
    for viewers in [None, Some(BTreeSet::new()), Some(BTreeSet::from([0]))] {
        owner
            .edit(71, |r| {
                *r = issue(71);
                r.viewers = viewers;
            })
            .unwrap();
        let expected = bridge.read(71, OP).unwrap();
        assert_eq!(bridge.send(&expected, &Change::Status(4), OP), Err(Failure::Denied));
    }
    owner
        .edit(71, |r| {
            *r = issue(71);
            r.can_subject = false;
            r.can_status = false;
            r.can_note = false;
        })
        .unwrap();
    let expected = bridge.read(71, OP).unwrap();
    for change in [
        Change::Subject("title".into()),
        Change::Note("body".into()),
        Change::Status(4),
    ] {
        assert_eq!(bridge.send(&expected, &change, OP), Err(Failure::Denied));
    }
    assert_eq!(owner.sent(), 0);
}

#[test]
fn send_requires_fresh_unmodified_operation_and_issue_scoped_read() {
    let (owner, bridge) = fixture(20145);
    let note = Change::Note("Restricted".into());
    let inspected = bridge.read(71, "").unwrap();
    assert!(inspected.epoch() > 0);
    assert!(bridge.send(&inspected, &note, "").is_err());
    let raw = owner.snapshot(71).unwrap();
    assert_eq!(raw.epoch(), 0);
    assert!(bridge.send(&raw, &note, OP).is_err());
    let expected = bridge.read(71, OP).unwrap();
    assert!(bridge.send(&expected, &note, "different-op").is_err());
    let mut forged = expected.clone();
    forged.viewers = Some(BTreeSet::from([41]));
    assert!(bridge.send(&forged, &note, OP).is_err());
    let mut stale = expected.clone();
    stale.evidence.as_mut().unwrap().issued -= FRESHNESS;
    assert!(bridge.send(&stale, &note, OP).is_err());
    owner.edit(71, |r| r.can_note = false).unwrap();
    owner.edit(71, |r| r.can_note = true).unwrap();
    assert!(bridge.send(&expected, &note, OP).is_err());
    assert_eq!(owner.sent(), 0);
}

#[test]
fn concurrent_permission_or_version_change_never_receives_payload() {
    let (owner, bridge) = fixture(20146);
    for field in [
        "broader",
        "unknown",
        "acl",
        "read",
        "permission",
        "revision",
        "mode",
        "version",
    ] {
        owner.edit(71, |r| *r = issue(71)).unwrap();
        let expected = bridge.read(71, OP).unwrap();
        owner
            .before_send(71, move |r| match field {
                "broader" => r.viewers = Some(BTreeSet::from([9, 10])),
                "unknown" => r.viewers = None,
                "acl" => r.acl_revision += 1,
                "read" => r.can_read = false,
                "permission" => r.can_note = false,
                "revision" => r.revision += 1,
                "mode" => r.active = false,
                _ => r.version += 1,
            })
            .unwrap();
        let result = bridge.send(&expected, &Change::Note("Restricted".into()), OP);
        assert!(matches!(result, Err(Failure::Denied | Failure::Inconsistent)));
        assert!(owner.snapshot(71).unwrap().notes.is_empty());
    }
    assert_eq!(owner.sent(), 0);
}

#[test]
fn timeout_requires_readback_not_replay_or_content_based_confirmation() {
    let (owner, bridge) = fixture(20147);
    let note = Change::Note("Already seen".into());
    let expected = bridge.read(71, OP).unwrap();
    owner.fault(Fault::BeforeSend).unwrap();
    assert_eq!(bridge.send(&expected, &note, OP), Err(Failure::Timeout));
    assert_eq!((owner.attempts(), owner.sent()), (1, 0));
    assert!(bridge.send(&expected, &note, OP).is_err());
    let fresh = bridge.read(71, OP).unwrap();
    assert!(fresh.receipt.is_none());
    assert_eq!(fresh.epoch(), expected.epoch());
    owner.fault(Fault::AfterSend).unwrap();
    assert_eq!(bridge.send(&fresh, &note, OP), Err(Failure::Timeout));
    assert_eq!((owner.attempts(), owner.sent()), (3, 1));
    owner.fault(Fault::Read).unwrap();
    assert!(matches!(bridge.read(71, OP), Err(Failure::Timeout)));
    let confirmed = bridge.read(71, OP).unwrap();
    let receipt = confirmed.receipt.as_ref().unwrap();
    assert!(receipt.matches(&note));
    assert!(!receipt.matches(&Change::Note("Different".into())));
    assert!(bridge.read(71, "other").unwrap().receipt.is_none());
    assert!(bridge.send(&confirmed, &note, OP).is_err());
    assert!(bridge.send(&fresh, &note, OP).is_err());
    owner.edit(71, |r| r.can_read = false).unwrap();
    assert!(matches!(bridge.read(71, OP), Err(Failure::Denied)));
    assert_eq!(owner.snapshot(71).unwrap().notes.len(), 1);
    assert_eq!(owner.sent(), 1);
}

#[test]
fn independent_sends_on_one_revision_cannot_both_commit() {
    let (owner, bridge) = fixture(20148);
    let first = bridge.read(71, "first").unwrap();
    let second = bridge.read(71, "second").unwrap();
    std::thread::scope(|scope| {
        let a = scope.spawn(|| bridge.send(&first, &Change::Status(4), "first"));
        let b = scope.spawn(|| bridge.send(&second, &Change::Status(5), "second"));
        assert_ne!(a.join().unwrap().is_ok(), b.join().unwrap().is_ok());
    });
    assert_eq!(owner.sent(), 1);
}
