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

#[test]
fn conflict_strategies_apply_only_to_concurrent_edits_of_the_same_field() {
    use conflict::{Resolution, Strategy, choose};

    let old = Some("2026-12-13T12:00:00Z".parse().unwrap());
    let new = Some("2026-12-13T12:00:01Z".parse().unwrap());
    assert_eq!(Strategy::default(), Strategy::Queue);
    for (strategy, wire, winner) in [
        (Strategy::Queue, "queue", Resolution::Review),
        (Strategy::SourceWins, "source_wins", Resolution::Source),
        (Strategy::CompasifyWins, "compasify_wins", Resolution::Compasify),
        (Strategy::LastWriteWins, "last_write_wins", Resolution::Compasify),
    ] {
        assert_eq!(serde_json::to_value(strategy).unwrap(), wire);
        let summary = choose(strategy, &"draft", &"ready", &"draft", None, None, false);
        let status = choose(strategy, &1, &1, &2, None, None, false);
        assert_eq!((summary, status), (Resolution::Source, Resolution::Compasify));
        assert_eq!(choose(strategy, &1, &2, &3, old, new, true), winner);
        // An acknowledged echo is a no-op both before and after advancing the baseline.
        for base in [1, 2] {
            assert_eq!(choose(strategy, &base, &2, &2, old, new, true), Resolution::Equal);
        }
    }
}

#[test]
fn last_write_wins_requires_unambiguous_trusted_timestamps() {
    use conflict::{Resolution, Strategy, choose, clocks_trusted};

    let older = "2026-12-13T12:00:00Z".parse().unwrap();
    let newer = "2026-12-13T12:00:01Z".parse().unwrap();
    let now = "2026-12-13T12:00:02Z".parse().unwrap();
    let just_over = "2026-12-13T12:00:02.000000001Z".parse().unwrap();
    let winner = |s, l, trusted| choose(Strategy::LastWriteWins, &1, &2, &3, s, l, trusted);
    assert_eq!(winner(Some(newer), Some(older), true), Resolution::Source);
    assert_eq!(winner(Some(newer), Some(older), false), Resolution::Review);
    assert_eq!(winner(Some(older), Some(older), true), Resolution::Review);
    for (s, l) in [(None, None), (Some(older), None), (None, Some(newer))] {
        assert!(!clocks_trusted(now, now, s, l));
        assert_eq!(winner(s, l, true), Resolution::Review);
    }
    for (source, observed) in [(older, now), (now, older)] {
        assert!(clocks_trusted(source, observed, Some(older), Some(older)));
    }
    for (source, observed) in [(older, just_over), (just_over, older)] {
        assert!(!clocks_trusted(source, observed, Some(older), Some(older)));
    }
    assert!(!clocks_trusted(now, now, Some(just_over), Some(newer)));
    assert!(!clocks_trusted(now, now, Some(newer), Some(just_over)));
}

#[test]
fn conflict_audiences_must_be_provably_contained_on_every_attempt() {
    use conflict::permits;

    let private = BTreeSet::from([7, 9]);
    let narrower = BTreeSet::from([7]);
    assert!(permits(&private, Some(&private)));
    assert!(permits(&private, Some(&narrower)));
    assert!(!permits(&narrower, Some(&private))); // revoked while pending
    assert!(!permits(&private, Some(&BTreeSet::from([7, 8]))));
    assert!(!permits(&private, None));
    assert!(!permits(&BTreeSet::new(), Some(&narrower)));
    assert!(!permits(&private, Some(&BTreeSet::new())));
    for invalid in [0, -1] {
        let unknown = BTreeSet::from([7, invalid]);
        assert!(!permits(&unknown, Some(&narrower)));
        assert!(!permits(&private, Some(&unknown)));
    }
}
