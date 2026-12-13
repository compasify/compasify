use super::*;

fn node() -> Node {
    Node {
        key: Key::global("issue", 7),
        version: "1".into(),
        updated_at: None,
        fields: BTreeMap::new(),
        visibility: Visibility::Public,
    }
}

#[test]
fn keys_are_namespaced_even_when_delimiters_are_in_ids() {
    let project = Key::global("project", 7);
    let issue = Key::global("issue", 7);
    let comment = Key::global("comment", 7);
    assert_eq!(BTreeSet::from([&project, &issue, &comment]).len(), 3);
    let local = project.child("issue", "7:a").child("comment", 7);
    assert_ne!(local.source_id(), Key::global("comment", local.source_id()).source_id());
    assert_ne!(
        local.source_id(),
        project.child("issue", 7).child("comment", "a:7").source_id()
    );
    assert_ne!(project.child("comment", 7), issue.child("comment", 7));
    assert!(!Key::global("issue", "").child("comment", 7).valid());
}

#[test]
fn content_is_canonical_but_visibility_null_and_order_are_meaningful() {
    let mut a = node();
    let mut b = node();
    a.fields
        .insert("labels".into(), Field::Set([1, 2, 1].map(Field::Integer).into()));
    a.fields
        .insert("time".into(), Field::Time("2026-12-12T23:00:00Z".parse().unwrap()));
    b.fields
        .insert("time".into(), Field::Time("2026-12-13T06:00:00+07:00".parse().unwrap()));
    b.fields
        .insert("labels".into(), Field::Set([2, 1].map(Field::Integer).into()));
    b.version = "2".into();
    b.updated_at = Some("2026-12-13T00:00:00Z".parse().unwrap());
    assert_eq!(a.checksum(), b.checksum());
    b.fields.insert("closed".into(), Field::Null);
    assert_ne!(a.checksum(), b.checksum());
    b.fields.remove("closed");
    b.visibility = Visibility::Restricted([Key::global("user", 7)].into());
    assert_ne!(a.checksum(), b.checksum());
    b.visibility = Visibility::Public;
    a.fields
        .insert("events".into(), Field::List(vec![Field::Integer(1), Field::Integer(2)]));
    b.fields
        .insert("events".into(), Field::List(vec![Field::Integer(2), Field::Integer(1)]));
    assert_ne!(a.checksum(), b.checksum());
}

#[test]
fn no_drift_or_visibility_bypass_on_replay() {
    let mut current = node();
    let checksum = current.checksum();
    let baseline = Some(Baseline {
        checksum: &checksum,
        target_version: "v1",
        source_updated_at: None,
    });
    assert_eq!(decide(&current, None, None, true), Decision::Create);
    assert_eq!(
        decide(&current, baseline.clone(), Some("v1"), true),
        Decision::Unchanged
    );
    assert_eq!(decide(&current, baseline.clone(), Some("v2"), true), Decision::Conflict);
    assert_eq!(decide(&current, baseline.clone(), None, true), Decision::Conflict);
    current.fields.insert("closed".into(), Field::Bool(true));
    assert_eq!(decide(&current, baseline.clone(), Some("v1"), true), Decision::Update);
    assert_eq!(decide(&current, baseline, Some("v1"), false), Decision::Error);
    current.visibility = Visibility::Unknown;
    assert_eq!(decide(&current, None, None, true), Decision::Error);
}

#[test]
fn only_read_write_bidirectional_connections_may_export() {
    for mode in [Mode::Cutover, Mode::Mirror, Mode::Bidirectional] {
        for read in [false, true] {
            for write in [false, true] {
                let capabilities = Capabilities { read, write };
                assert_eq!(
                    mode.allowed(capabilities),
                    read && (write || mode != Mode::Bidirectional)
                );
                assert_eq!(
                    mode.outbound(capabilities),
                    read && write && mode == Mode::Bidirectional
                );
            }
        }
    }
}
