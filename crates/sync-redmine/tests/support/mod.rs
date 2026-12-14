// Synthetic fixtures only. Never derive operator trust from an incoming snapshot.
use std::collections::BTreeMap;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use integration_sync::Timestamp;
use serde_json::json;
use sha2::{Digest, Sha256};
use sync_redmine::{
    graph::Manifest,
    snapshot::{IssueTimes, Trust},
};

pub fn sample(
    mut graph: Manifest,
    times: BTreeMap<i64, IssueTimes>,
    instance_fingerprint: String,
    frozen_at: Timestamp,
    source: &str,
) -> (Vec<u8>, Trust) {
    let users = graph
        .users
        .iter()
        .enumerate()
        .map(|(i, u)| {
            json!({
                "id":u.id, "name":u.name,
                "state":match i { 1=>"deleted", 2=>"anonymized", _=>"active" },
                "authority":if i == 1 || i == 2 {"retained_archive"} else {"directory"},
                "evidence_id":format!("fixture:{}", u.id)
            })
        })
        .collect::<Vec<_>>();
    let mut attributions = graph
        .issues
        .iter()
        .map(|i| json!({"kind":"issue", "id":i.id, "author_id":i.author_id}))
        .collect::<Vec<_>>();
    let mut files = BTreeMap::new();
    for row in &mut graph.content {
        attributions.push(json!({"kind":row["kind"], "id":row["id"], "author_id":row["author_id"]}));
        if row["kind"] == "attachment" {
            let raw = row.as_object_mut().unwrap().remove("data_base64").unwrap();
            files.insert(
                row["id"].as_i64().unwrap(),
                STANDARD.decode(raw.as_str().unwrap()).unwrap(),
            );
        }
    }
    let authors = json!({ "instance_fingerprint":instance_fingerprint, "frozen_at":frozen_at,
        "users":users,"attributions":attributions });
    let clocks = times
        .into_iter()
        .map(|(id, t)| json!({"id":id,"created_on":t.created_on,"updated_on":t.updated_on}))
        .collect::<Vec<_>>();
    let body = serde_json::to_vec(&graph).unwrap();
    let clocks = serde_json::to_vec(&clocks).unwrap();
    let evidence = serde_json::to_vec(&authors).unwrap();
    let sha = |bytes: &[u8]| hex::encode(Sha256::digest(bytes));
    let meta = json!({
        "version":1, "source":source, "redmine_version":graph.version,
        "instance_fingerprint":instance_fingerprint, "frozen_at":frozen_at,
        "authors_sha256":sha(&evidence), "graph_sha256":sha(&body), "issue_times_sha256":sha(&clocks)
    });
    let meta = serde_json::to_vec(&meta).unwrap();
    let trust = Trust {
        instance_fingerprint,
        frozen_at,
        manifest_sha256: sha(&meta),
        authors_sha256: sha(&evidence),
    };
    let mut spool = Vec::new();
    for (name, body) in [
        ("manifest.json", meta),
        ("authors.json", evidence),
        ("graph.json", body),
        ("issue_times.json", clocks),
    ] {
        append(&mut spool, source, name, &body);
    }
    for (id, body) in files {
        append(&mut spool, source, &format!("files/{id}"), &body);
    }
    if source == "archive" {
        spool.extend([0; 1024]);
    }
    (spool, trust)
}

fn append(out: &mut Vec<u8>, source: &str, name: &str, payload: &[u8]) {
    if source != "archive" {
        out.extend(format!("{source}\t{name}\t{}\n", hex::encode(payload)).as_bytes());
        return;
    }
    let mut header = [0u8; 512];
    header[..name.len()].copy_from_slice(name.as_bytes());
    header[100..108].copy_from_slice(b"0000600\0");
    header[108..116].copy_from_slice(b"0000000\0");
    header[116..124].copy_from_slice(b"0000000\0");
    header[124..136].copy_from_slice(format!("{:011o}\0", payload.len()).as_bytes());
    header[136..148].copy_from_slice(b"00000000000\0");
    header[148..156].fill(b' ');
    header[156] = b'0';
    header[257..265].copy_from_slice(b"ustar\x0000");
    let checksum: usize = header.iter().map(|&b| b as usize).sum();
    header[148..156].copy_from_slice(format!("{checksum:06o}\0 ").as_bytes());
    out.extend(header);
    out.extend(payload);
    out.resize(out.len().next_multiple_of(512), 0);
}
