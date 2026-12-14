//! Offline shape and parity checks only. A separately pinned bundle can still
//! contain fabricated observations. No approval token or cutover authority.
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
};

use integration_sync::acceptance::{self as parity, Inventory};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const MAX_BYTES: u64 = 16 * 1024 * 1024;
const REDMINE: &str = "6.1.7";
const REQUIRED: &[&str] = &[
    "tracker",
    "status",
    "priority",
    "activity",
    "role",
    "custom_field",
    "custom_value",
    "project",
    "subproject",
    "user",
    "membership",
    "issue",
    "issue_clock",
    "closed_issue",
    "relation",
    "delayed_relation",
    "wiki",
    "journal",
    "journal_detail",
    "time_entry",
    "attachment",
    "file_sha256",
    "legacy_link",
    "author.issue",
    "author.wiki",
    "author.journal",
    "author.time_entry",
    "author.attachment",
];
const MAY_BE_EMPTY: &[&str] = &["group", "version", "category", "watcher", "parent", "private_note"];
// In addition to the project inventory: independently read back a non-empty
// value + exact definition for each supported shape, including multiple values.
const MATRIX: &[&str] = &[
    "rt1.string",
    "rt1.text",
    "rt1.link",
    "rt1.int",
    "rt1.float",
    "rt1.date",
    "rt1.list",
    "rt1.bool",
    "rt1.enumeration",
    "rt1.user",
    "rt1.version",
    "rt1.attachment",
    "rt1.progressbar",
    "multi.list",
    "multi.enumeration",
    "multi.user",
    "multi.version",
];
const AUTHORED: &[&str] = &["issue", "wiki", "journal", "time_entry", "attachment"];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Format,
    Limit,
    Integrity,
    Evidence,
    Inventory,
}

impl Error {
    pub fn code(self) -> &'static str {
        match self {
            Self::Format => "acceptance_format",
            Self::Limit => "acceptance_limit",
            Self::Integrity => "acceptance_integrity",
            Self::Evidence => "acceptance_evidence",
            Self::Inventory => "acceptance_inventory",
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for Error {}

type Result<T> = std::result::Result<T, Error>;

fn require(value: bool) -> Result<()> {
    if value { Ok(()) } else { Err(Error::Evidence) }
}

#[derive(Debug, Serialize)]
pub struct Report {
    /// Submitted records and profiles agree; NOT a live acceptance verdict.
    pub matched: bool,
    release: bool,
    live_verified: bool,
    synthetic: bool,
    mirror: parity::Report,
    snapshot: parity::Report,
    mirror_snapshot: parity::Report,
}

fn fingerprint(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) && s.bytes().any(|b| b != b'0')
}

#[derive(Deserialize, Eq, PartialEq, Ord, PartialOrd)]
#[serde(try_from = "String")]
struct Pin(String);

impl TryFrom<String> for Pin {
    type Error = &'static str;
    fn try_from(s: String) -> std::result::Result<Self, Self::Error> {
        fingerprint(&s).then_some(Self(s)).ok_or("invalid reference")
    }
}

// No maps of operator-chosen keys, defaults, optional tests or catch-all fields.
macro_rules! evidence {
    ($name:ident { $($field:ident:$kind:ty),* $(,)? }) => {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct $name { $($field:$kind),* }
    }
}

evidence!(Bundle {
    version: u8,
    redmine_version: String,
    origin: String,
    instance: Pin,
    scope: Pin,
    permissions: Pin,
    api_limits: Pin,
    authority: Authority,
    mirror: Route,
    snapshot: Route,
    mirror_snapshot: Route,
    interrupted: Pin,
    resumed: Pin,
    page_size: u32,
    completed_rows: u32,
    writable_clone: CloneDrill,
    freeze: Freeze,
    restore: Restore,
    mirror_restore: Restore,
});
evidence!(Route {
    source: Observation, target: Observation, runs: Vec<Run>,
    errors: u64, open_conflicts: u64, unchecked: u64,
});
evidence!(Observation {
    route: String,
    side: String,
    redmine_version: String,
    instance: Pin,
    scope: Pin,
    org: Pin,
    connection: Pin,
    as_of_us: i64,
    run: Pin,
    collector: Pin,
    artifact: Pin,
    inventory: Inventory,
});
evidence!(Run {
    stage: String,
    run: Pin,
    proof: Pin,
    connection: Pin,
    at_us: i64,
    created: u64
});
evidence!(Freeze {
    database: Pin,
    files: Pin,
    database_us: i64,
    files_us: i64
});
evidence!(Authority {
    instance: Pin, scope: Pin, as_of_us: i64, artifact: Pin, collector: Pin, principals: Vec<Principal>, links: Vec<Link>,
});
evidence!(Principal {
    user: Pin,
    state: String,
    authority: String,
    proof: Pin
});
evidence!(Link {
    kind: String,
    id: Pin,
    user: Pin
});
evidence!(Restore {
    org: Pin, connection: Pin, writer: Pin, locker: Pin, other_org: Pin,
    writer_run: Pin, locker_run: Pin, restore_run: Pin, verify_run: Pin,
    confirmed: Vec<Pin>, restored: Vec<Pin>, backup: Pin, recovered: Pin, other_before: Pin, other_after: Pin,
});
evidence!(CloneDrill {
    instance: Pin, org: Pin, connection: Pin, grant: Pin, runs: Vec<Run>,
    allowed: Vec<Pin>, recipients: Vec<Pin>, denied: Vec<Denial>,
    echoes: u64, open_conflicts: u64, errors: u64,
});
evidence!(Denial {
    scenario: String,
    proof: Pin,
    attempts: u64,
    sent: u64,
    payload_bytes: u64
});

const MIRROR: &[&str] = &[
    "dry_run",
    "mirror",
    "edit",
    "journal",
    "worklog",
    "inventory",
    "interrupt_page",
    "resume",
    "replay_1",
    "replay_2",
    "readback",
];
const SNAPSHOT: &[&str] = &[
    "inventory",
    "dry_run",
    "writer_start",
    "lock_request",
    "writer_commit",
    "drain",
    "backup",
    "file_fault",
    "restore",
    "verify_restore",
    "cutover",
    "replay",
    "readback",
    "legacy_link",
    "stop_schedule",
    "revoke_source",
];
const CLONE: &[&str] = &[
    "acl_check",
    "conditional_write",
    "atomic_receipt",
    "conflict",
    "resolve",
    "cycle_1",
    "cycle_2",
];

/// References are unique across the whole dossier, not just within a profile.
#[derive(Default)]
struct Witnesses<'a>(BTreeSet<&'a Pin>);

impl<'a> Witnesses<'a> {
    fn register(&mut self, pin: &'a Pin) -> Result<()> {
        require(self.0.insert(pin))
    }

    fn timeline(&mut self, runs: &'a [Run], connection: &Pin, stages: &[&str]) -> Result<()> {
        require(runs.len() == stages.len())?;
        let mut prior = 0;
        let now = jiff::Timestamp::now().as_microsecond();
        for (step, name) in runs.iter().zip(stages) {
            require(step.stage == *name && &step.connection == connection && prior < step.at_us && step.at_us <= now)?;
            self.register(&step.run)?;
            self.register(&step.proof)?;
            match *name {
                "dry_run" | "replay" | "replay_1" | "replay_2" | "cycle_1" | "cycle_2" => require(step.created == 0)?,
                "journal" | "worklog" | "conditional_write" => require(step.created == 1)?,
                _ => (),
            }
            prior = step.at_us;
        }
        Ok(())
    }

    fn route(&mut self, bundle: &'a Bundle, route: &'a Route, name: &str, stages: &[&str]) -> Result<()> {
        let source = &route.source;
        self.register(&source.org)?;
        self.register(&source.connection)?;
        self.timeline(&route.runs, &source.connection, stages)?;
        require(route.errors == 0 && route.open_conflicts == 0 && route.unchecked == 0)?;
        for (row, side, stage) in [(source, "source", "inventory"), (&route.target, "target", "readback")] {
            let step = route.runs.iter().find(|r| r.stage == stage).ok_or(Error::Evidence)?;
            require(
                row.side == side
                    && row.route == name
                    && row.redmine_version == REDMINE
                    && row.instance == bundle.instance
                    && row.scope == bundle.scope
                    && row.connection == source.connection
                    && row.org == source.org
                    && row.run == step.run
                    && row.as_of_us == source.as_of_us,
            )?;
            self.register(&row.artifact)?;
            self.register(&row.collector)?;
            if side == "source" {
                require(row.as_of_us == step.at_us)?;
            }
            for record in &row.inventory.records {
                require(fingerprint(&record.id) && fingerprint(&record.digest))?;
            }
        }
        Ok(())
    }

    fn clone_drill(&mut self, drill: &'a CloneDrill) -> Result<()> {
        for pin in [&drill.instance, &drill.org, &drill.connection, &drill.grant] {
            self.register(pin)?;
        }
        self.timeline(&drill.runs, &drill.connection, CLONE)?;
        require(drill.errors == 0 && drill.open_conflicts == 0 && drill.echoes == 0)?;
        require(nonempty_set(&drill.recipients)?.is_subset(&nonempty_set(&drill.allowed)?))?;
        require(drill.denied.len() == 3)?;
        for (test, expected) in drill.denied.iter().zip(["wider", "unknown", "retry_changed"]) {
            self.register(&test.proof)?;
            let minimum = if expected == "retry_changed" { 2 } else { 1 };
            require(
                test.scenario == expected && test.attempts >= minimum && test.sent == 0 && test.payload_bytes == 0,
            )?;
        }
        Ok(())
    }

    fn rollback(&mut self, drill: &'a Restore, route: &Route) -> Result<()> {
        require(drill.org == route.source.org && drill.connection == route.source.connection)?;
        for (stage, run) in [
            ("writer_start", &drill.writer_run),
            ("lock_request", &drill.locker_run),
            ("restore", &drill.restore_run),
            ("verify_restore", &drill.verify_run),
        ] {
            require(route.runs.iter().any(|r| r.stage == stage && &r.run == run))?;
        }
        self.register(&drill.writer)?;
        self.register(&drill.locker)?;
        self.register(&drill.backup)?;
        self.register(&drill.other_before)?;
        self.register(&drill.other_org)?;
        require(drill.backup == drill.recovered && drill.other_before == drill.other_after)?;
        require(nonempty_set(&drill.confirmed)? == nonempty_set(&drill.restored)?)
    }
}

fn nonempty_set(pins: &[Pin]) -> Result<BTreeSet<&Pin>> {
    let set = pins.iter().collect::<BTreeSet<_>>();
    require(!pins.is_empty() && set.len() == pins.len())?;
    Ok(set)
}

// Independent per-record attribution, never the actor who ran the import.
// The same evidence must cover all three source denominators. API limitations
// cannot be used to drop mandatory IDs or substitute an anonymous account.
type Authors<'a> = BTreeMap<(&'a str, &'a str), &'a str>;

fn authors<'a>(authority: &'a Authority, refs: &mut Witnesses<'a>) -> Result<Authors<'a>> {
    let mut users = BTreeSet::new();
    for row in &authority.principals {
        refs.register(&row.proof)?;
        require(
            users.insert(row.user.0.as_str())
                && matches!(
                    (row.state.as_str(), row.authority.as_str()),
                    ("active", "directory") | ("deleted" | "anonymized", "retained_archive")
                ),
        )?;
    }
    let mut authors = BTreeMap::new();
    for row in &authority.links {
        require(AUTHORED.contains(&row.kind.as_str()) && users.contains(row.user.0.as_str()))?;
        require(
            authors
                .insert((row.kind.as_str(), row.id.0.as_str()), row.user.0.as_str())
                .is_none(),
        )?;
    }
    Ok(authors)
}

type Index<'a> = BTreeMap<&'a str, BTreeMap<&'a str, &'a str>>;

fn denominator<'a>(inventory: &'a Inventory, authority: &Authority, links: &Authors<'_>) -> Result<Index<'a>> {
    let mut index = Index::new();
    for row in &inventory.records {
        require(
            index
                .entry(&row.kind)
                .or_default()
                .insert(&row.id, &row.digest)
                .is_none(),
        )?;
    }
    require(REQUIRED.iter().chain(MATRIX).all(|kind| index.contains_key(kind)))?;
    require(index["project"].len() >= 2 && index["issue"].len() >= 2)?;
    for (subset, all) in [
        ("subproject", "project"),
        ("closed_issue", "issue"),
        ("delayed_relation", "relation"),
        ("issue_clock", "issue"),
        ("file_sha256", "attachment"),
        ("legacy_link", "issue"),
    ] {
        require(index[subset].keys().all(|id| index[all].contains_key(id)))?;
    }
    require(
        index["attachment"].len() == index["file_sha256"].len()
            && index["issue"].len() == index["issue_clock"].len()
            && index["issue"].len() == index["legacy_link"].len(),
    )?;
    let mut shapes = BTreeSet::new();
    let mut values = BTreeSet::new();
    for kind in MATRIX {
        let entries = &index[kind];
        let (id, digest) = entries.first_key_value().ok_or(Error::Evidence)?;
        require(entries.len() == 1 && shapes.insert(id) && values.insert(digest))?;
    }
    require(
        index["user"].len() == authority.principals.len()
            && authority
                .principals
                .iter()
                .all(|p| index["user"].contains_key(p.user.0.as_str())),
    )?;
    let mut count = 0;
    for &kind in AUTHORED {
        let assignments = &index[format!("author.{kind}").as_str()];
        require(assignments.len() == index[kind].len())?;
        for &id in index[kind].keys() {
            let user = links.get(&(kind, id)).ok_or(Error::Evidence)?;
            require(assignments.get(id) == Some(user))?;
            count += 1;
        }
    }
    require(count == links.len())?;
    Ok(index)
}

fn check(bundle: &Bundle) -> Result<Report> {
    require(
        bundle.version == 1
            && bundle.redmine_version == REDMINE
            && matches!(bundle.origin.as_str(), "synthetic" | "unverified"),
    )?;
    let formats = crate::graph::formats(REDMINE).map_err(|_| Error::Evidence)?;
    require(formats.len() == 13 && formats.iter().all(|s| MATRIX.contains(&format!("rt1.{s}").as_str())))?;
    let frost = &bundle.freeze;
    require(
        bundle.authority.instance == bundle.instance
            && bundle.authority.scope == bundle.scope
            && bundle.authority.as_of_us == frost.database_us
            && frost.database_us == frost.files_us
            && bundle.completed_rows > 0
            && bundle.completed_rows < bundle.page_size
            && bundle.snapshot.source.as_of_us == frost.database_us
            && bundle.mirror_snapshot.source.as_of_us == frost.database_us
            && bundle.mirror.source.as_of_us <= frost.database_us
            && bundle.interrupted == bundle.resumed,
    )?;
    let mut refs = Witnesses::default();
    for pin in [
        &bundle.instance,
        &bundle.scope,
        &bundle.permissions,
        &bundle.api_limits,
        &bundle.interrupted,
        &bundle.authority.artifact,
        &bundle.authority.collector,
        &frost.database,
        &frost.files,
    ] {
        refs.register(pin)?;
    }
    let links = authors(&bundle.authority, &mut refs)?;
    refs.route(bundle, &bundle.mirror, "mirror", MIRROR)?;
    refs.route(bundle, &bundle.snapshot, "snapshot", SNAPSHOT)?;
    let after_mirror = [&["mirror"][..], SNAPSHOT].concat();
    refs.route(bundle, &bundle.mirror_snapshot, "mirror_snapshot", &after_mirror)?;
    refs.clone_drill(&bundle.writable_clone)?;
    refs.rollback(&bundle.restore, &bundle.snapshot)?;
    refs.rollback(&bundle.mirror_restore, &bundle.mirror_snapshot)?;
    let mirror = denominator(&bundle.mirror.source.inventory, &bundle.authority, &links)?;
    let snapshot = denominator(&bundle.snapshot.source.inventory, &bundle.authority, &links)?;
    let continued = denominator(&bundle.mirror_snapshot.source.inventory, &bundle.authority, &links)?;
    require(
        snapshot == continued
            && mirror.len() == snapshot.len()
            && mirror.iter().all(|(kind, rows)| {
                snapshot
                    .get(kind)
                    .is_some_and(|expected| rows.keys().eq(expected.keys()))
            }),
    )?;
    let required = [REQUIRED, MAY_BE_EMPTY, MATRIX].concat();
    let compare = |route: &Route| {
        parity::compare(&required, &route.source.inventory, &route.target.inventory).map_err(|_| Error::Inventory)
    };
    let mirror = compare(&bundle.mirror)?;
    let snapshot = compare(&bundle.snapshot)?;
    let mirror_snapshot = compare(&bundle.mirror_snapshot)?;
    Ok(Report {
        matched: mirror.matched && snapshot.matched && mirror_snapshot.matched,
        release: false,
        live_verified: false,
        synthetic: bundle.origin == "synthetic",
        mirror,
        snapshot,
        mirror_snapshot,
    })
}

/// Compare the SHA-256 of the exact stdin bytes with an independently supplied
/// pin. Never resolve a URL, file path, database or command from the evidence.
pub fn verify(input: impl Read, expected_sha256: &str) -> Result<Report> {
    if !fingerprint(expected_sha256) {
        return Err(Error::Integrity);
    }
    let mut bytes = Vec::new();
    input
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::Format)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(Error::Limit);
    }
    if hex::encode(Sha256::digest(&bytes)) != expected_sha256 {
        return Err(Error::Integrity);
    }
    shape::validate(&bytes)?;
    let bundle = serde_json::from_slice(&bytes).map_err(|_| Error::Format)?;
    check(&bundle)
}

// serde's derived structs otherwise also accept positional arrays. Require
// named JSON objects, including for inventory records. Count values *before*
// allocating typed vectors (many tiny strings can expand beyond the byte cap).
mod shape {
    use serde::de::{DeserializeSeed, Deserializer, Error as _, MapAccess, SeqAccess, Visitor};

    pub(super) fn validate(bytes: &[u8]) -> super::Result<()> {
        let mut budget = 500_000usize;
        let mut de = serde_json::Deserializer::from_slice(bytes);
        Scan(&mut budget, false)
            .deserialize(&mut de)
            .and_then(|_| de.end())
            .map_err(|_| {
                if budget == 0 {
                    super::Error::Limit
                } else {
                    super::Error::Format
                }
            })
    }

    struct Scan<'a>(&'a mut usize, bool);

    impl<'de> DeserializeSeed<'de> for Scan<'_> {
        type Value = ();

        fn deserialize<D: Deserializer<'de>>(self, de: D) -> std::result::Result<(), D::Error> {
            *self.0 = self.0.checked_sub(1).ok_or_else(|| D::Error::custom("limit"))?;
            if self.1 {
                de.deserialize_seq(self)
            } else {
                de.deserialize_any(self)
            }
        }
    }

    impl<'de> Visitor<'de> for Scan<'_> {
        type Value = ();

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("Redmine evidence")
        }
        fn visit_str<E>(self, _: &str) -> std::result::Result<(), E> {
            Ok(())
        }
        fn visit_u64<E>(self, _: u64) -> std::result::Result<(), E> {
            Ok(())
        }

        fn visit_seq<S: SeqAccess<'de>>(self, mut values: S) -> std::result::Result<(), S::Error> {
            if !self.1 {
                return Err(S::Error::custom("unexpected sequence"));
            }
            while values.next_element_seed(Scan(self.0, false))?.is_some() {}
            Ok(())
        }

        fn visit_map<M: MapAccess<'de>>(self, mut fields: M) -> std::result::Result<(), M::Error> {
            while let Some(key) = fields.next_key::<String>()? {
                let list = matches!(
                    key.as_str(),
                    "kinds"
                        | "records"
                        | "principals"
                        | "links"
                        | "runs"
                        | "confirmed"
                        | "restored"
                        | "allowed"
                        | "recipients"
                        | "denied"
                );
                fields.next_value_seed(Scan(self.0, list))?;
            }
            Ok(())
        }
    }
}

#[cfg(test)]
#[path = "../tests/support/acceptance.rs"]
mod fixture;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn document() -> Value {
        serde_json::from_slice(&fixture::sample().0).unwrap()
    }

    fn inspect(input: Value) -> Result<Report> {
        let bytes = serde_json::to_vec(&input).unwrap();
        verify(bytes.as_slice(), &hex::encode(Sha256::digest(&bytes)))
    }

    #[test]
    fn exact_bytes_and_shape_are_required() {
        let (mut bytes, pin) = fixture::sample();
        bytes.push(b' ');
        assert_eq!(verify(bytes.as_slice(), &pin).unwrap_err(), Error::Integrity);
        assert_eq!(verify(std::io::repeat(0), &pin).unwrap_err(), Error::Limit);
        let duplicate = [br#"{"version":1,"#.as_slice(), &bytes[1..]].concat();
        assert_eq!(
            verify(duplicate.as_slice(), &hex::encode(Sha256::digest(&duplicate))).unwrap_err(),
            Error::Format
        );
        let mut dossier = document();
        let record = &mut dossier["mirror"]["source"]["inventory"]["records"][0];
        *record = json!([record["kind"], record["id"], record["digest"]]);
        assert_eq!(inspect(dossier).unwrap_err(), Error::Format);
    }

    #[test]
    fn parity_is_never_authority_and_reports_do_not_identify_people_or_runs() {
        for origin in ["synthetic", "unverified"] {
            let mut data = document();
            data["origin"] = json!(origin);
            let secret = data["authority"]["principals"][0]["user"].as_str().unwrap().to_owned();
            let report = inspect(data).unwrap();
            assert!(report.matched && !report.live_verified && !report.release);
            assert!(!serde_json::to_string(&report).unwrap().contains(&secret));
            assert!(!format!("{report:?}").contains(&secret));
        }
        let mut data = document();
        data["release"] = json!(true);
        assert!(inspect(data).is_err());
    }

    #[test]
    fn every_route_reads_back_files_delay_history_attribution_and_all_field_shapes() {
        let baseline = document();
        for (route, kind) in [
            ("mirror", "file_sha256"),
            ("snapshot", "delayed_relation"),
            ("mirror_snapshot", "journal_detail"),
            ("snapshot", "author.journal"),
            ("mirror", "multi.version"),
        ] {
            let mut data = baseline.clone();
            let target = data[route]["target"]["inventory"]["records"].as_array_mut().unwrap();
            let record = target.iter_mut().find(|r| r["kind"] == kind).unwrap();
            record["digest"] = json!("a".repeat(64));
            assert!(!inspect(data).unwrap().matched);
        }
        let mut missing = baseline;
        for route in ["mirror", "snapshot", "mirror_snapshot"] {
            for side in ["source", "target"] {
                missing[route][side]["inventory"]["records"]
                    .as_array_mut()
                    .unwrap()
                    .retain(|r| r["kind"] != "rt1.int");
            }
        }
        assert_eq!(inspect(missing).unwrap_err(), Error::Evidence);
    }

    #[test]
    fn independent_witnesses_and_replay_restore_privacy_are_mandatory() {
        let data = document();
        for (path, value) in [
            ("/origin", json!("approved")),
            ("/authority/principals/0/authority", json!("directory")),
            ("/authority/links", json!([])),
            (
                "/mirror/target/collector",
                data["mirror"]["source"]["collector"].clone(),
            ),
            ("/mirror/runs/8/created", json!(1)),
            ("/mirror/runs/9/created", json!(1)),
            ("/mirror/runs/1/run", data["snapshot"]["runs"][3]["run"].clone()),
            ("/completed_rows", json!(100)),
            ("/resumed", json!("a".repeat(64))),
            ("/writable_clone/instance", data["instance"].clone()),
            ("/writable_clone/denied/0/sent", json!(1)),
            ("/writable_clone/denied/1/payload_bytes", json!(1)),
            ("/writable_clone/denied/2/attempts", json!(1)),
            ("/writable_clone/recipients/0", json!("a".repeat(64))),
            ("/writable_clone/echoes", json!(1)),
            ("/snapshot/target/scope", json!("a".repeat(64))),
            ("/snapshot/runs/11/created", json!(1)),
            ("/snapshot/open_conflicts", json!(1)),
            ("/freeze/files_us", json!(201)),
            ("/restore/restored/0", json!("a".repeat(64))),
            ("/restore", data["mirror_restore"].clone()),
            ("/restore/verify_run", data["mirror_restore"]["verify_run"].clone()),
            ("/mirror_restore/other_org", data["snapshot"]["source"]["org"].clone()),
            ("/mirror_restore/other_org", data["restore"]["other_org"].clone()),
            ("/mirror_restore/writer", data["restore"]["other_org"].clone()),
            ("/restore/locker", data["restore"]["writer"].clone()),
            ("/mirror_restore/other_after", json!("a".repeat(64))),
            (
                "/mirror_snapshot/runs/0/connection",
                data["snapshot"]["source"]["connection"].clone(),
            ),
            ("/mirror_snapshot/runs/5/at_us", json!(200)),
            ("/mirror_snapshot/runs/12/created", json!(1)),
            ("/mirror_snapshot/unchecked", json!(1)),
        ] {
            let mut altered = data.clone();
            *altered.pointer_mut(path).unwrap() = value;
            assert_eq!(inspect(altered).unwrap_err(), Error::Evidence, "{path}");
        }
    }
}
