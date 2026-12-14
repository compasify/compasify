// Generated entirely in memory. Test-only labels are not signatures, secrets,
// real export pins, or authority to perform any of the described operations.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn pin(label: &str) -> String {
    hex::encode(Sha256::digest(label))
}

fn runs(name: &str, steps: &[&str], inventory: i64) -> Vec<Value> {
    let start = inventory - steps.iter().position(|s| *s == "inventory").unwrap_or(0) as i64;
    steps
        .iter()
        .enumerate()
        .map(|(i, step)| {
            json!({
                "stage":step, "at_us":start+i as i64,
                "run":pin(&format!("{name}:run:{step}")), "proof":pin(&format!("{name}:proof:{step}")),
                "connection":pin(&format!("{name}:connection")),
                "created":u8::from(matches!(*step, "journal"|"worklog"|"conditional_write"))
            })
        })
        .collect()
}

fn route(name: &str, inventory: &Value) -> Value {
    let mut steps = vec![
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
    let at = if name == "mirror" {
        steps = vec![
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
        100
    } else {
        if name == "mirror_snapshot" {
            steps.insert(0, "mirror");
        }
        200
    };
    let observation = |side: &str, step: &str| {
        json!({
            "route":name, "side":side, "redmine_version":"6.1.7", "instance":pin("instance"), "scope":pin("scope"),
            "org":pin(&format!("{name}:org")), "connection":pin(&format!("{name}:connection")),
            "as_of_us":at, "run":pin(&format!("{name}:run:{step}")), "collector":pin(&format!("{name}:collector:{side}")),
            "artifact":pin(&format!("{name}:artifact:{side}")), "inventory":inventory
        })
    };
    json!({
        "source":observation("source","inventory"), "target":observation("target","readback"),
        "runs":runs(name,&steps,at), "errors":0, "open_conflicts":0, "unchecked":0
    })
}

fn restore(name: &str) -> Value {
    let id = |label: &str| pin(&format!("{name}:{label}"));
    json!({
        "org":id("org"), "connection":id("connection"), "writer":id("writer"), "locker":id("locker"), "other_org":id("other"),
        "writer_run":id("run:writer_start"), "locker_run":id("run:lock_request"),
        "restore_run":id("run:restore"), "verify_run":id("run:verify_restore"),
        "confirmed":[id("one"),id("two")], "restored":[id("two"),id("one")],
        "backup":id("image"), "recovered":id("image"), "other_before":id("before"), "other_after":id("before")
    })
}

pub fn sample() -> (Vec<u8>, String) {
    let kinds = [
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
        "group",
        "version",
        "category",
        "watcher",
        "parent",
        "private_note",
    ];
    let mut records = vec![];
    let mut links = vec![];
    let user = pin("user:0");
    for kind in kinds {
        if matches!(
            kind,
            "group" | "version" | "category" | "watcher" | "parent" | "private_note"
        ) {
            continue;
        }
        let base = match kind {
            "subproject" => "project",
            "issue_clock" | "legacy_link" | "closed_issue" => "issue",
            "delayed_relation" => "relation",
            "file_sha256" => "attachment",
            other => other.strip_prefix("author.").unwrap_or(other),
        };
        let count = if matches!(
            kind,
            "project" | "issue" | "author.issue" | "issue_clock" | "legacy_link"
        ) {
            2
        } else {
            1
        };
        for i in 0..count {
            let id = pin(&format!("{base}:{i}"));
            let digest = if kind.starts_with("author.") {
                links.push(json!({"kind":base,"id":id,"user":user}));
                user.clone()
            } else {
                pin(&format!("{kind}:digest:{i}"))
            };
            records.push(json!({"kind":kind,"id":id,"digest":digest}));
        }
    }
    let inventory = json!({"kinds":kinds.as_slice(),"records":records});
    let denied = ["wider", "unknown", "retry_changed"]
        .map(|scenario| json!({"scenario":scenario,"proof":pin(scenario),"attempts":2,"sent":0,"payload_bytes":0}));
    let steps = [
        "acl_check",
        "conditional_write",
        "atomic_receipt",
        "conflict",
        "resolve",
        "cycle_1",
        "cycle_2",
    ];
    let clone = json!({
        "instance":pin("clone:instance"), "org":pin("clone:org"), "connection":pin("clone:connection"),
        "grant":pin("grant"), "runs":runs("clone",&steps,150), "allowed":[pin("r1"),pin("r2")],
        "recipients":[pin("r1")], "denied":denied, "echoes":0, "open_conflicts":0, "errors":0
    });
    let authority = json!({
        "instance":pin("instance"), "scope":pin("scope"), "as_of_us":200, "artifact":pin("authors"), "collector":pin("custodian"),
        "principals":[{"user":user,"state":"deleted","authority":"retained_archive","proof":pin("archive")}],
        "links":links
    });
    let bundle = json!({
        "version":1, "redmine_version":"6.1.7", "origin":"synthetic", "instance":pin("instance"),
        "scope":pin("scope"), "permissions":pin("permissions"), "api_limits":pin("limits"), "authority":authority,
        "mirror":route("mirror",&inventory), "snapshot":route("snapshot",&inventory),
        "mirror_snapshot":route("mirror_snapshot",&inventory), "interrupted":pin("page"), "resumed":pin("page"),
        "page_size":100, "completed_rows":7, "writable_clone":clone,
        "freeze":{"database":pin("database"),"files":pin("files"),"database_us":200,"files_us":200},
        "restore":restore("snapshot"), "mirror_restore":restore("mirror_snapshot")
    });
    let bytes = serde_json::to_vec(&bundle).unwrap();
    let digest = hex::encode(Sha256::digest(&bytes));
    (bytes, digest)
}
