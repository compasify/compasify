//! Bounded, read-only Redmine 6.1.7 normalized exports. See snapshot/README.md.
//! This module accepts bytes, not a path, URI, database connection or SQL.
mod evidence;
mod stream;
mod strict;

use std::{
    collections::{BTreeMap, BTreeSet},
    io::{BufRead, BufReader, Read},
    ops::Deref,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use jiff::Timestamp;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::graph::Manifest;
use evidence::Evidence;
pub use evidence::Inventory;
use stream::Stream;

const MIB: usize = 1024 * 1024;
const MAX_FILES: usize = 8192;
const MAX_FILE: usize = 16 * MIB;
const REDMINE: &str = "6.1.7";

/// Operator pins from the existing REST namespace, a witnessed freeze and
/// independently approved export/evidence digests. Never read from the payload.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trust {
    pub instance_fingerprint: String,
    pub frozen_at: Timestamp,
    pub manifest_sha256: String,
    pub authors_sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    version: u32,
    source: String,
    redmine_version: String,
    instance_fingerprint: String,
    frozen_at: Timestamp,
    authors_sha256: String,
    graph_sha256: String,
    issue_times_sha256: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IssueTimes {
    pub created_on: Timestamp,
    pub updated_on: Timestamp,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Clock {
    id: i64,
    created_on: Timestamp,
    updated_on: Timestamp,
}

/// Cannot be deserialized, constructed or mutated outside the reader. Consume
/// this token at the trust boundary before staging its parts.
pub struct Verified(VerifiedData);

pub struct VerifiedData {
    pub instance_fingerprint: String,
    pub frozen_at: Timestamp,
    pub hash: String,
    pub authors_sha256: String,
    pub inventory: Inventory,
    pub inactive_users: BTreeSet<i64>,
    pub graph: Manifest,
    pub issue_times: BTreeMap<i64, IssueTimes>,
}

impl Deref for Verified {
    type Target = VerifiedData;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Verified {
    pub fn into_parts(self) -> VerifiedData {
        self.0
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Error {
    Format,
    Version,
    Limit,
    Integrity,
    Instance,
    Identity,
    Time,
    Graph,
}

impl Error {
    pub fn code(self) -> &'static str {
        match self {
            Self::Format => "snapshot_format",
            Self::Version => "snapshot_version",
            Self::Limit => "snapshot_limit",
            Self::Integrity => "snapshot_integrity",
            Self::Instance => "snapshot_instance",
            Self::Identity => "snapshot_identity",
            Self::Time => "snapshot_time",
            Self::Graph => "snapshot_graph",
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(_: std::io::Error) -> Self {
        Self::Format
    }
}

type Result<T> = std::result::Result<T, Error>;

fn checked<T: DeserializeOwned>(bytes: Vec<u8>, pin: &str) -> Result<T> {
    if hex::encode(Sha256::digest(&bytes)) != pin {
        return Err(Error::Integrity);
    }
    strict::check(&bytes)?;
    serde_json::from_slice(&bytes).map_err(|_| Error::Format)
}

fn time(value: Timestamp, latest: Timestamp) -> Result<()> {
    // The target stores microseconds. A rounded timestamp is not the original.
    if value > latest || value.subsec_nanosecond() % 1_000 != 0 {
        return Err(Error::Time);
    }
    Ok(())
}

/// The raw manifest hash transitively binds the exact bytes of every member,
/// including binary attachments (via their metadata in the pinned graph).
pub fn read(mut input: impl Read, trust: &Trust) -> Result<Verified> {
    let mut prefix = [0; 2];
    input.read_exact(&mut prefix)?;
    let mut stream = Stream::new(BufReader::new(prefix.as_slice().chain(input)), prefix)?;
    let header: Header = checked(stream.member("manifest.json", 4096)?, &trust.manifest_sha256)?;
    if header.version != 1 || header.redmine_version != REDMINE || header.source != stream.source {
        return Err(Error::Version);
    }
    if header.instance_fingerprint != trust.instance_fingerprint
        || trust.instance_fingerprint.len() != 64
        || !trust
            .instance_fingerprint
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(Error::Instance);
    }
    if header.frozen_at != trust.frozen_at {
        return Err(Error::Time);
    }
    time(header.frozen_at, Timestamp::now())?;
    if header.authors_sha256 != trust.authors_sha256 {
        return Err(Error::Identity);
    }
    let authors: Evidence = checked(stream.member("authors.json", 8 * MIB)?, &trust.authors_sha256)?;
    let mut graph: Manifest = checked(stream.member("graph.json", 16 * MIB)?, &header.graph_sha256)?;
    if graph.version != REDMINE {
        return Err(Error::Version);
    }
    if graph.content.len() > 100_000 || graph.relations.len() > 100_000 {
        return Err(Error::Limit);
    }
    graph.validate().map_err(|_| Error::Graph)?;
    let (inventory, inactive_users) = authors.verify(trust, &graph)?;
    let clocks: Vec<Clock> = checked(stream.member("issue_times.json", 2 * MIB)?, &header.issue_times_sha256)?;
    let issue_times = history(&graph, clocks, header.frozen_at)?;
    attachments(&mut stream, &mut graph.content)?;
    stream.finish()?;
    graph.canonicalize_objects();
    Ok(Verified(VerifiedData {
        instance_fingerprint: header.instance_fingerprint,
        frozen_at: header.frozen_at,
        hash: trust.manifest_sha256.clone(),
        authors_sha256: header.authors_sha256,
        inventory,
        inactive_users,
        graph,
        issue_times,
    }))
}

fn history(graph: &Manifest, clocks: Vec<Clock>, freeze: Timestamp) -> Result<BTreeMap<i64, IssueTimes>> {
    let ids = graph.issues.iter().map(|row| row.id).collect::<BTreeSet<_>>();
    if clocks.len() != ids.len() {
        return Err(Error::Time);
    }
    let mut times = BTreeMap::new();
    for (
        id,
        Clock {
            id: key,
            created_on,
            updated_on,
        },
    ) in ids.into_iter().zip(clocks)
    {
        if key != id {
            return Err(Error::Time);
        }
        time(created_on, updated_on)?;
        time(updated_on, freeze)?;
        times.insert(id, IssueTimes { created_on, updated_on });
    }
    let mut journals = BTreeMap::<i64, BTreeSet<u64>>::new();
    for row in &graph.content {
        let stamp = |name: &str| -> Result<Timestamp> {
            let at = row[name]
                .as_str()
                .ok_or(Error::Time)?
                .parse()
                .map_err(|_| Error::Time)?;
            time(at, freeze)?;
            Ok(at)
        };
        let created = stamp("created_on")?;
        if row["kind"] == "time_entry" {
            stamp("started_at")?;
        }
        if row["kind"] == "journal" {
            let issue = row["issue_id"].as_i64().ok_or(Error::Graph)?;
            let index = row["position"].as_u64().ok_or(Error::Graph)?;
            if created < times.get(&issue).ok_or(Error::Time)?.created_on
                || !journals.entry(issue).or_default().insert(index)
            {
                return Err(Error::Graph);
            }
        }
    }
    if journals.values().any(|set| set.iter().copied().ne(0..set.len() as u64)) {
        return Err(Error::Graph);
    }
    Ok(times)
}

fn attachments(stream: &mut Stream<impl BufRead>, rows: &mut [Value]) -> Result<()> {
    let mut files = BTreeMap::new();
    let mut encoded = 0usize;
    for row in rows {
        if row["kind"] == "attachment" {
            let id = row["id"].as_i64().ok_or(Error::Graph)?;
            let size = row["size"].as_u64().ok_or(Error::Graph)?;
            if !(1..=MAX_FILE as u64).contains(&size) || files.len() >= MAX_FILES {
                return Err(Error::Limit);
            }
            encoded += (size as usize).div_ceil(3) * 4;
            if encoded > 96 * MIB {
                return Err(Error::Limit);
            }
            if row.get("data_base64").is_some() || files.insert(id, (size as usize, row)).is_some() {
                return Err(Error::Graph);
            }
        }
    }
    for (id, (size, row)) in files {
        let data = stream.member(&format!("files/{id}"), size)?;
        if data.len() != size || row["sha256"] != hex::encode(Sha256::digest(&data)) {
            return Err(Error::Integrity);
        }
        row["data_base64"] = Value::String(STANDARD.encode(data));
    }
    Ok(())
}
