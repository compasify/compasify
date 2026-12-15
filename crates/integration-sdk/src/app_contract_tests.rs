use crate::{
    app_database::{
        self, Comparison, Condition, DatabaseBinding, DatabaseSchema, Field, Migration, Predicate, Value as DbValue,
        check_conditions,
    },
    app_grants::{
        Actor, Denied, Grants, Installation, Invocation, MAX_RESULT_BYTES, Policy, ProjectOverride, Resource, Scope,
        Source, SystemPolicy, decide,
    },
    app_manifest::{AppManifest, Capability, HostSupport, ManifestError, Origin, Release, Runtime, canonical_id},
};
use serde_json::{Value, json};

fn descriptor(id: &str) -> Value {
    json!({
        "manifest_version":1,"id":id,"version":"1.2.0","targets":["native","wasm"],
        "contract":{"entry":"run","input":"issue-v1","output":"report-v1"},
        "capabilities":["issue:read","issue:write","kv:read"],"slot":"issue_detail_panel",
        "config":[{"key":"endpoint","kind":"https_origin","required":true}],
        "secrets":[{"key":"access_token","required":true}]
    })
}

fn read(doc: Value) -> Result<AppManifest, ManifestError> {
    AppManifest::parse(&serde_json::to_vec(&doc).unwrap())
}

fn release(id: &str) -> Release {
    Release {
        manifest: read(descriptor(id)).unwrap(),
        origin: Origin::OfficialBinary,
        digest: "a".repeat(64),
        publisher_id: "compasify".to_owned(),
    }
}

fn supported() -> HostSupport {
    HostSupport {
        runtimes: [Runtime::Native, Runtime::Wasm].into(),
        capabilities: [Capability::IssueRead, Capability::IssueWrite, Capability::KvRead].into(),
        issue_panel: true,
    }
}

#[test]
fn manifest_has_a_closed_versioned_vocabulary_and_no_embedded_authority() {
    let doc = descriptor("test-cases");
    assert_eq!(read(doc.clone()).unwrap().id, "test-cases");
    assert_eq!(canonical_id("  Test-Cases ").unwrap(), "test-cases");
    assert!(canonical_id(&"x".repeat(64)).is_ok());
    assert!(canonical_id(&"x".repeat(65)).is_err());
    for (field, value) in [
        ("manifest_version", json!(2)),
        ("id", json!(" Test-Cases ")),
        ("id", json!("a--b")),
        ("version", json!("1.0.00")),
        ("targets", json!(["remote"])),
        ("targets", json!(["native", "native"])),
        ("slot", json!("project_sidebar_tab")),
        ("capabilities", json!(["database:admin"])),
        ("capabilities", json!(["issue:read", "issue:read"])),
        ("publisher_id", json!("compasify")),
        ("secrets", json!([{"key":"endpoint","required":true}])),
        (
            "secrets",
            json!([{"key":"access_token","required":true,"value":"fixture"}]),
        ),
    ] {
        let mut changed = doc.clone();
        changed[field] = value;
        assert!(read(changed).is_err(), "{field}");
    }
    assert!(AppManifest::parse(&vec![b' '; crate::app_manifest::MAX_MANIFEST_BYTES + 1]).is_err());
}

#[test]
fn outbound_descriptions_are_not_a_transport_grant() {
    let mut doc = descriptor("test-cases");
    doc["capabilities"] = json!(["issue:read", "http:outbound"]);
    doc["outbound"] = json!([{"destination":{"config":{"key":"endpoint"}},"secret_ref":"access_token"}]);
    let mut pkg = release("test-cases");
    pkg.manifest = read(doc.clone()).unwrap();
    assert_eq!(pkg.validate(&supported()), Err(ManifestError::Unsupported));
    doc["outbound"][0]["secret_ref"] = json!("missing");
    assert!(read(doc.clone()).is_err());
    doc["outbound"] = json!([{"destination":{"https":{"host":"*","port":443}}}]);
    assert!(read(doc).is_err());
}

#[test]
fn release_keeps_identity_and_contract_across_runtime_changes() {
    let prior = release("sync-trello");
    let mut next = prior.clone();
    next.origin = Origin::ReviewedPackage;
    next.digest = "b".repeat(64);
    next.validate(&supported()).unwrap();
    next.replaces(&prior).unwrap();
    next.publisher_id = "other".into();
    assert_eq!(next.replaces(&prior), Err(ManifestError::OwnerMismatch));
    next.publisher_id = prior.publisher_id.clone();
    next.manifest.contract.output = "report-v2".into();
    assert_eq!(next.replaces(&prior), Err(ManifestError::ContractMismatch));
    next.manifest.targets = vec![Runtime::Native];
    assert_eq!(next.validate(&supported()), Err(ManifestError::InvalidTarget));
    next.manifest.targets = vec![Runtime::Wasm];
    next.digest = "abc".into();
    assert_eq!(next.validate(&supported()), Err(ManifestError::InvalidDigest));
}

fn database() -> Value {
    json!({"sdk_version":1,"version":1,"migrations":[{"version":1,"digest":"e".repeat(64)}],
    "tables":[
        {"name":"test_cases","primary_key":["id"],"columns":[
            {"name":"id","data_type":"int64","nullable":false},
            {"name":"issue_id","data_type":"int64","nullable":false,"reference":"issue"},
            {"name":"title","data_type":"text","nullable":false}],
            "unique":[["issue_id","title"]],"indexes":[["issue_id","id"]]},
        {"name":"test_runs","primary_key":["id"],"columns":[
            {"name":"id","data_type":"int64","nullable":false},
            {"name":"test_case_id","data_type":"int64","nullable":false}],
            "foreign_keys":[{"columns":["test_case_id"],"table":"test_cases","target":["id"]}]}
    ]})
}

#[test]
fn declarative_schemas_require_exact_keys_and_one_unambiguous_authorization_path() {
    let mut doc = descriptor("test-cases");
    doc["capabilities"] = json!(["issue:read", "database:read"]);
    doc["database"] = database();
    read(doc.clone()).unwrap();
    for (pointer, bad) in [
        ("/version", json!(2)),
        ("/sdk_version", json!(2)),
        ("/migrations/0/version", json!(0)),
        ("/tables/1/name", json!("test_cases")),
        ("/tables/0/columns/1/name", json!("organization_id")),
        ("/tables/1/columns/1/data_type", json!("text")),
        ("/tables/0/indexes/0/1", json!("unknown")),
        ("/tables/1/foreign_keys/0/table", json!("test_runs")),
        ("/tables/1/columns/1/nullable", json!(true)),
    ] {
        let mut db = database();
        *db.pointer_mut(pointer).unwrap() = bad;
        assert!(
            serde_json::from_value::<DatabaseSchema>(db)
                .unwrap()
                .validate()
                .is_err(),
            "{pointer}"
        );
    }
    doc["database"]["tables"][1]["columns"][1]["reference"] = json!("issue");
    assert!(read(doc).is_err());
}

#[test]
fn grouped_predicates_are_bounded_and_validate_operator_arity() {
    let col = Field {
        source: "test_cases".into(),
        column: "id".into(),
    };
    let eq = Condition::Test(Predicate {
        field: col.clone(),
        op: Comparison::Eq,
        values: vec![DbValue::Int64(1)],
    });
    let empty = Condition::Test(Predicate {
        field: col.clone(),
        op: Comparison::In,
        values: vec![],
    });
    check_conditions(&[eq.clone(), eq.clone(), empty, Condition::Any(2), Condition::All(2)]).unwrap();
    assert!(check_conditions(&[eq.clone(), Condition::All(2)]).is_err());
    assert!(
        check_conditions(&[Condition::Test(Predicate {
            field: col,
            op: Comparison::Between,
            values: vec![]
        })])
        .is_err()
    );
    let mut too_deep = vec![eq];
    too_deep.extend(vec![Condition::All(1); 12]);
    assert_eq!(
        check_conditions(&too_deep),
        Err(app_database::DatabaseError::LimitExceeded)
    );
}

fn with_database(check: impl FnOnce(Policy<'_>, Actor<'_>, Invocation)) {
    use Capability::*;
    let mut doc = descriptor("test-cases");
    doc["capabilities"] = json!(["issue:read", "database:read", "database:write"]);
    doc["database"] = database();
    let rel = Release {
        manifest: read(doc).unwrap(),
        ..release("test-cases")
    };
    let support = HostSupport {
        capabilities: [IssueRead, DatabaseRead, DatabaseWrite].into(),
        ..supported()
    };
    let rights = &support.capabilities;
    let scope = Scope {
        organization_id: 1,
        project_id: Some(2),
    };
    let resource = Resource::Issue {
        project_id: 2,
        issue_id: 3,
    };
    let row = Installation {
        scope: Scope {
            project_id: None,
            ..scope
        },
        id: 4,
        generation: 5,
        data_region_id: 6,
        app_id: rel.manifest.id.clone(),
        publisher_id: rel.publisher_id.clone(),
        release_digest: rel.digest.clone(),
        policy_id: None,
        enabled: true,
        approved: rights.clone(),
    };
    let policy = Policy {
        release: &rel,
        support: &support,
        scope,
        system: SystemPolicy::Normal,
        org_blocked: false,
        system_grants: rights,
        org_grants: rights,
        organization: Some(&row),
        project: ProjectOverride::Inherit,
    };
    let actor = Actor {
        id: 7,
        scope,
        source: Source::Session,
        token_id: None,
        token_grants: None,
        actor_grants: rights,
        resource,
        resource_grants: rights,
    };
    let request = Invocation {
        actor_id: actor.id,
        token_id: None,
        scope,
        resource,
        source: actor.source,
        app_id: row.app_id.clone(),
        installation_id: row.id,
        generation: row.generation,
        digest: row.release_digest.clone(),
        operation_id: "op".into(),
        deadline_ms: 10,
        required: [DatabaseRead].into(),
    };
    check(policy, actor, request);
}

#[test]
fn database_authority_is_per_operation_and_transaction_owner() {
    with_database(|policy, actor, mut request| {
        use Capability::*;
        let read = decide(&policy, &actor, &request, 1).unwrap();
        let reader = || DatabaseBinding::authorize(&read, &policy, &actor, 2).unwrap();
        assert_eq!(reader().write().unwrap_err(), Denied::Forbidden);
        let proof = reader().read().unwrap();
        assert_eq!(proof.permit().request(), &request);
        assert_eq!(proof.permit().data_region_id(), 6);
        assert_eq!(proof.permit().installation_scope().project_id, None);
        assert_eq!(proof.permit().publisher_id(), "compasify");
        assert_eq!(proof.schema().version, 1);
        proof.check_owner(&read).unwrap();
        request.operation_id = "other".into();
        let other = decide(&policy, &actor, &request, 1).unwrap();
        assert_eq!(proof.check_owner(&other), Err(Denied::WrongScope));
        request.required = [DatabaseWrite].into();
        let write = decide(&policy, &actor, &request, 1).unwrap();
        let writer = || DatabaseBinding::authorize(&write, &policy, &actor, 2).unwrap();
        writer().write().unwrap();
        assert_eq!(writer().read().unwrap_err(), Denied::Forbidden);
        request.required = [IssueRead].into();
        let unrelated = decide(&policy, &actor, &request, 1).unwrap();
        assert_eq!(
            DatabaseBinding::authorize(&unrelated, &policy, &actor, 2).unwrap_err(),
            Denied::Forbidden
        );
    });
}

#[test]
fn database_binding_rechecks_scope_version_and_revocation() {
    with_database(|policy, actor, request| {
        let permit = decide(&policy, &actor, &request, 1).unwrap();
        let denial = |current: &Policy<'_>, now| DatabaseBinding::authorize(&permit, current, &actor, now).unwrap_err();
        assert_eq!(denial(&policy, 10), Denied::Expired);
        assert_eq!(
            denial(
                &Policy {
                    system: SystemPolicy::Blocked,
                    ..policy
                },
                2
            ),
            Denied::Blocked
        );
        assert_eq!(
            denial(
                &Policy {
                    org_grants: &Grants::new(),
                    ..policy
                },
                2
            ),
            Denied::Forbidden
        );
        let mut row = policy.organization.unwrap().clone();
        row.data_region_id += 1;
        assert_eq!(
            denial(
                &Policy {
                    organization: Some(&row),
                    ..policy
                },
                2
            ),
            Denied::Stale
        );
        row.data_region_id -= 1;
        row.generation += 1;
        assert_eq!(
            denial(
                &Policy {
                    organization: Some(&row),
                    ..policy
                },
                2
            ),
            Denied::Stale
        );
        let mut changed = policy.release.clone();
        let schema = changed.manifest.database.as_mut().unwrap();
        schema.version = 2;
        schema.migrations.push(Migration {
            version: 2,
            digest: "f".repeat(64),
        });
        assert_eq!(
            denial(
                &Policy {
                    release: &changed,
                    ..policy
                },
                2
            ),
            Denied::Stale
        );
    });
}

#[test]
fn host_validates_bounded_payload_against_the_permitted_output_schema() {
    with_database(|policy, actor, request| {
        let permit = decide(&policy, &actor, &request, 1).unwrap();
        let validate = |schema: &str, data: &Value| schema == "report-v1" && data == &json!({"count":1});
        let valid = br#"{"operation_id":"op","schema":"report-v1","payload":{"count":1}}"#;
        assert_eq!(
            permit.check_result(valid, validate).unwrap().payload,
            json!({"count":1})
        );
        assert_eq!(
            permit.check_result(valid, |_, _| false).unwrap_err(),
            Denied::InvalidResult
        );
        let bad = br#"{"operation_id":"op","schema":"report-v1","payload":{"count":"wrong"}}"#;
        assert_eq!(permit.check_result(bad, validate).unwrap_err(), Denied::InvalidResult);
        let mut oversized = valid.to_vec();
        oversized.resize(MAX_RESULT_BYTES + 1, b' ');
        for invalid in [
            &oversized[..],
            br#"{"operation_id":"other","schema":"report-v1","payload":null}"#,
            br#"{"operation_id":"op","schema":"report-v2","payload":null}"#,
            br#"{"operation_id":"op","schema":"report-v1","payload":null,"extra":1}"#,
            b"{",
        ] {
            assert_eq!(
                permit
                    .check_result(invalid, |_, _| panic!("invalid envelope"))
                    .unwrap_err(),
                Denied::InvalidResult
            );
        }
    });
}

#[test]
fn exact_minimum_and_revalidation_work_for_all_three_app_families() {
    for app in ["sync-redmine", "sync-trello", "test-cases"] {
        let rel = release(app);
        let support = supported();
        let all = &support.capabilities;
        let none = Grants::new();
        let scope = Scope {
            organization_id: 1,
            project_id: Some(21),
        };
        let org = Installation {
            scope: Scope {
                organization_id: 1,
                project_id: None,
            },
            id: 7,
            generation: 8,
            data_region_id: 123,
            app_id: app.into(),
            publisher_id: "compasify".into(),
            release_digest: rel.digest.clone(),
            policy_id: Some(40),
            enabled: true,
            approved: all.clone(),
        };
        let mut disabled = org.clone();
        disabled.scope = scope;
        disabled.enabled = false;
        disabled.id = 10;
        let mut policy = Policy {
            release: &rel,
            support: &support,
            scope,
            system: SystemPolicy::Normal,
            org_blocked: false,
            system_grants: all,
            org_grants: all,
            organization: Some(&org),
            project: ProjectOverride::Inherit,
        };
        let resource = Resource::Issue {
            project_id: 21,
            issue_id: 99,
        };
        let mut actor = Actor {
            id: 12,
            scope,
            source: Source::Api,
            token_id: Some(32),
            token_grants: Some(all),
            actor_grants: all,
            resource,
            resource_grants: all,
        };
        let mut request = Invocation {
            actor_id: 12,
            scope,
            resource,
            source: Source::Api,
            token_id: Some(32),
            app_id: app.into(),
            installation_id: 7,
            generation: 8,
            digest: rel.digest.clone(),
            operation_id: "fixture-01".into(),
            deadline_ms: 99,
            required: [Capability::IssueRead].into(),
        };
        let allowed = decide(&policy, &actor, &request, 1).unwrap();
        assert_eq!(allowed.request().required, [Capability::IssueRead].into());
        assert_eq!(allowed.data_region_id(), 123);
        assert_eq!(allowed.recheck(&policy, &actor, 99), Err(Denied::Expired));
        policy.project = ProjectOverride::Installed(&disabled);
        assert_eq!(allowed.recheck(&policy, &actor, 2), Err(Denied::Disabled));
        policy.project = ProjectOverride::Blocked;
        assert_eq!(allowed.recheck(&policy, &actor, 2), Err(Denied::Blocked));
        policy.org_blocked = true;
        policy.system = SystemPolicy::Required { policy_id: 40 };
        allowed.recheck(&policy, &actor, 3).unwrap();
        policy.system = SystemPolicy::Required { policy_id: 41 };
        assert_eq!(allowed.recheck(&policy, &actor, 4), Err(Denied::Blocked));
        policy.system = SystemPolicy::Blocked;
        assert_eq!(allowed.recheck(&policy, &actor, 5), Err(Denied::Blocked));
        policy.system = SystemPolicy::Normal;
        policy.project = ProjectOverride::Inherit;
        assert_eq!(allowed.recheck(&policy, &actor, 5), Err(Denied::Blocked));
        policy.org_blocked = false;
        policy.organization = None;
        assert_eq!(allowed.recheck(&policy, &actor, 5), Err(Denied::Unavailable));
        policy.organization = Some(&org);
        actor.token_grants = None;
        assert_eq!(allowed.recheck(&policy, &actor, 5), Err(Denied::MissingContext));
        actor.token_grants = Some(&none);
        assert_eq!(allowed.recheck(&policy, &actor, 5), Err(Denied::Forbidden));
        actor.token_grants = Some(all);
        actor.resource_grants = &none;
        assert_eq!(allowed.recheck(&policy, &actor, 5), Err(Denied::Forbidden));
        actor.resource_grants = all;
        actor.scope.organization_id = 2;
        assert_eq!(allowed.recheck(&policy, &actor, 5), Err(Denied::WrongScope));
        actor.scope = scope;
        actor.resource = Resource::Issue {
            project_id: 22,
            issue_id: 99,
        };
        assert_eq!(allowed.recheck(&policy, &actor, 5), Err(Denied::WrongScope));
        actor.resource = resource;
        request.generation += 1;
        assert_eq!(decide(&policy, &actor, &request, 5), Err(Denied::Stale));
        request.generation -= 1;
        request.required.insert(Capability::IssueWrite);
        let read_only = [Capability::IssueRead].into();
        actor.actor_grants = &read_only;
        assert_eq!(decide(&policy, &actor, &request, 5), Err(Denied::Forbidden));
        actor.actor_grants = all;
        policy.system_grants = &none;
        assert_eq!(decide(&policy, &actor, &request, 5), Err(Denied::Forbidden));
    }
}
