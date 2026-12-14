//! Synthetic wire fixtures. These are not a real Redmine source or a cutover.
mod support;

use std::collections::BTreeMap;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sync_redmine::{
    graph::{Manifest, formats},
    snapshot::{Error, IssueTimes, Trust, read},
};

const CREATED: &str = "2025-09-01T10:30:00.123456Z";
const UPDATED: &str = "2025-09-01T11:30:00Z";
const FROZEN: &str = "2025-09-02T00:00:00Z";

fn graph() -> Manifest {
    serde_json::from_value(json!({
        "version":"6.1.7", "formats":formats("6.1.7").unwrap(), "definitions":[],
        "projects":[{"id":1,"name":"Project","is_public":true}],
        "users":[{"id":9,"name":"User A"},{"id":10,"name":"User B"},{"id":11,"name":"User C"}],
        "groups":[], "roles":[], "memberships":[], "trackers":[{"id":1,"name":"Task"}],
        "statuses":[{"id":1,"name":"Open"}], "priorities":[{"id":1,"name":"Default"}],
        "activities":[], "versions":[], "categories":[], "relations":[],
        "issues":[{"id":7,"project_id":1,"author_id":9,"tracker_id":1,"status_id":1,"priority_id":1,
            "subject":"Example","is_private":false,"done_ratio":10,"watchers":[],"custom_fields":[]}],
        "content":[
            {"kind":"journal","issue_id":7,"position":0,"id":1,"author_id":10,"created_on":UPDATED,
             "private_notes":false,"notes":"Historical note","details":[
                {"property":"attr","name":"subject","old_value":"Original","new_value":"Example"}]},
            {"kind":"attachment","owner_kind":"issue","owner_id":7,"id":2,"author_id":11,
             "created_on":CREATED,"filename":"name.txt","size":3,
             "sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
             "data_base64":"YWJj"}
        ]
    }))
    .unwrap()
}

fn times() -> BTreeMap<i64, IssueTimes> {
    BTreeMap::from([(
        7,
        IssueTimes {
            created_on: CREATED.parse().unwrap(),
            updated_on: UPDATED.parse().unwrap(),
        },
    )])
}

fn sample(source: &str) -> (Vec<u8>, Trust) {
    support::sample(graph(), times(), "f".repeat(64), FROZEN.parse().unwrap(), source)
}

#[test]
fn all_wires_preserve_every_row_clock_edit_author_and_byte() {
    for source in ["postgresql-18", "mysql-8.4", "archive"] {
        let (bytes, trust) = sample(source);
        let verified = read(bytes.as_slice(), &trust).unwrap();
        assert_eq!(verified.hash, trust.manifest_sha256);
        assert_eq!(verified.authors_sha256, trust.authors_sha256);
        assert_eq!(verified.instance_fingerprint, trust.instance_fingerprint);
        assert_eq!(verified.frozen_at, trust.frozen_at);
        assert_eq!(verified.issue_times, times());
        assert_eq!(json!(verified.graph), json!(graph()));
        let inventory = verified.inventory;
        assert_eq!((inventory.active, inventory.deleted, inventory.anonymized), (1, 1, 1));
        assert_eq!(verified.inactive_users, [10, 11].into_iter().collect());
        let replay = read(bytes.as_slice(), &trust).unwrap().into_parts();
        assert_eq!(verified.hash, replay.hash);
        assert_eq!(json!(verified.graph), json!(replay.graph));
    }
}

#[test]
fn pins_and_freeze_are_external_not_claims_of_the_export() {
    let (wire, trust) = sample("archive");
    for (pin, expected) in [
        (
            Trust {
                instance_fingerprint: "1".repeat(64),
                ..trust.clone()
            },
            Error::Instance,
        ),
        (
            Trust {
                frozen_at: UPDATED.parse().unwrap(),
                ..trust.clone()
            },
            Error::Time,
        ),
        (
            Trust {
                authors_sha256: "2".repeat(64),
                ..trust.clone()
            },
            Error::Identity,
        ),
        (
            Trust {
                manifest_sha256: "3".repeat(64),
                ..trust
            },
            Error::Integrity,
        ),
    ] {
        assert_eq!(read(wire.as_slice(), &pin).err(), Some(expected));
    }
}

// Re-pin a deliberately inconsistent synthetic export so the structural checks
// are exercised independently of transport integrity.
fn inconsistent(index: usize, edit: impl FnOnce(&mut Value)) -> Error {
    let (bytes, mut trust) = sample("postgresql-18");
    let wire = String::from_utf8(bytes).unwrap();
    let mut members: Vec<_> = wire
        .lines()
        .map(|line| {
            let (prefix, payload) = line.rsplit_once('\t').unwrap();
            (prefix, hex::decode(payload).unwrap())
        })
        .collect();
    let mut payload: Value = serde_json::from_slice(&members[index].1).unwrap();
    edit(&mut payload);
    members[index].1 = serde_json::to_vec(&payload).unwrap();
    let hash = |bytes: &[u8]| hex::encode(Sha256::digest(bytes));
    if index != 0 {
        let mut header: Value = serde_json::from_slice(&members[0].1).unwrap();
        let key = ["", "authors_sha256", "graph_sha256", "issue_times_sha256"][index];
        header[key] = json!(hash(&members[index].1));
        members[0].1 = serde_json::to_vec(&header).unwrap();
    }
    trust.manifest_sha256 = hash(&members[0].1);
    trust.authors_sha256 = hash(&members[1].1);
    let wire = members
        .into_iter()
        .map(|(prefix, payload)| format!("{prefix}\t{}\n", hex::encode(payload)))
        .collect::<String>();
    read(wire.as_bytes(), &trust)
        .err()
        .expect("must not issue a verified token")
}

#[test]
fn unknown_schema_unbound_inactive_authors_and_wrong_attributions_fail_closed() {
    assert_eq!(inconsistent(0, |m| m["version"] = json!(2)), Error::Version);
    assert_eq!(inconsistent(0, |m| m["source"] = json!("mysql-8.4")), Error::Version);
    assert_eq!(inconsistent(2, |g| g["version"] = json!("7.0.4")), Error::Version);
    assert_eq!(
        inconsistent(1, |a| a["users"][1]["authority"] = json!("directory")),
        Error::Identity
    );
    assert_eq!(
        inconsistent(1, |a| a["users"][2]["evidence_id"] = json!("")),
        Error::Identity
    );
    assert_eq!(
        inconsistent(1, |a| a["attributions"][1]["author_id"] = json!(11)),
        Error::Identity
    );
    assert_eq!(inconsistent(1, |a| a["attributions"] = json!([])), Error::Identity);
}

#[test]
fn no_missing_or_lossy_history_or_inline_files() {
    assert_eq!(inconsistent(3, |t| *t = json!([])), Error::Time);
    assert_eq!(
        inconsistent(3, |t| t[0]["created_on"] = json!("2025-09-01T10:30:00.1234567Z")),
        Error::Time
    );
    assert_eq!(
        inconsistent(3, |t| t[0]["updated_on"] = json!("2025-09-03T00:00:00Z")),
        Error::Time
    );
    assert_eq!(
        inconsistent(2, |g| g["content"][0]["position"] = json!(1)),
        Error::Graph
    );
    assert_eq!(
        inconsistent(2, |g| g["content"][1]["data_base64"] = json!("YWJj")),
        Error::Graph
    );
    assert_eq!(
        inconsistent(2, |g| g["content"][1]["size"] = json!(16 * 1024 * 1024 + 1)),
        Error::Limit
    );
    assert_eq!(
        inconsistent(2, |g| g["content"][1]["sha256"] = json!("a".repeat(64))),
        Error::Integrity
    );
}

#[test]
fn archive_requires_exact_regular_members_integrity_and_clean_eof() {
    let (wire, trust) = sample("archive");
    let last = wire.len() - 2048;
    for (index, value) in [
        (last, b'x'),
        (last + 156, b'2'),
        (last + 345, b'p'),
        (last + 157, b'l'),
        (last + 520, 1),
    ] {
        let mut bad = wire.clone();
        bad[index] = value;
        assert_eq!(read(bad.as_slice(), &trust).err(), Some(Error::Format));
    }
    let mut corrupt = wire.clone();
    corrupt[last + 512] = b'?';
    assert_eq!(read(corrupt.as_slice(), &trust).err(), Some(Error::Integrity));
    for end in [512, last, last + 512, wire.len() - 1] {
        assert!(read(&wire[..end], &trust).is_err());
    }
    let mut extra = wire;
    extra.extend([1; 512]);
    assert_eq!(read(extra.as_slice(), &trust).err(), Some(Error::Format));
}

#[test]
fn sql_spool_cannot_end_mid_table_or_ignore_unexpected_members() {
    let (wire, trust) = sample("mysql-8.4");
    for (pos, _) in wire.iter().enumerate().filter(|(_, b)| **b == b'\n') {
        assert!(read(&wire[..pos], &trust).is_err());
        if pos + 1 < wire.len() {
            assert!(read(&wire[..=pos], &trust).is_err());
        }
    }
    let mut extra = wire;
    extra.push(b'\n');
    assert_eq!(read(extra.as_slice(), &trust).err(), Some(Error::Format));
    let line = format!("mysql-8.4\tmanifest.json\t{}\n", "00".repeat(4097));
    assert_eq!(read(line.as_bytes(), &trust).err(), Some(Error::Limit));
}
