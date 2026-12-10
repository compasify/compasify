use std::collections::HashMap;
use std::fs;
use std::path::Path;

use integration_ldap::{
    LDAP_DIRECTORY_PLUGIN_ID, LdapClient, LdapDirectoryPlugin, LdapEnvDefaults, RawGroupEntry,
    build_ad_in_chain_group_filter, build_ldap_conn_settings, build_ldap_root_cert_store, build_rustls_client_config,
    escape_ldap_filter_value, is_account_disabled, map_search_entry_to_user, render_group_list_filter,
    render_user_list_filter, render_user_login_filter, resolve_nested_memberships,
};
use integration_sdk::{
    DirectoryAttributeMap, DirectoryFlavor, DirectoryProvider, DirectoryProviderConfig, DirectorySecrets,
    DirectoryTlsMode, DirectoryUser, IntegrationPlugin, PluginCategory, PluginContext, PluginRegistry, SdkError,
    SecretMap, SelfHostedTlsConfig, SsrfPolicy,
};
use ldap3::SearchEntry;

// Test-only dummy Root CA PEM (valid 2026-2095).
const TEST_CA_PEM: &str = "\
-----BEGIN CERTIFICATE-----
MIIDFDCCAfygAwIBAgIUSxorPnHJ04VU/tKq/SpIVSa5hMEwDQYJKoZIhvcNAQEL
BQAwITEfMB0GA1UEAwwWSmlyYUNyYWZ0IFRlc3QgUm9vdCBDQTAgFw0yNjEyMTAx
OTI2MjlaGA8yMDk1MDUyMjE5MjYyOVowITEfMB0GA1UEAwwWSmlyYUNyYWZ0IFRl
c3QgUm9vdCBDQTCCASIwDQYJKoZIhvcNAQEBBQADggEPADCCAQoCggEBANC25J+z
cwfSFP7Z6LzXJlGaaDYIbLWS1tAuxOAIYJggV6PhDKeK1G/RKzHoaB/38yKYga31
TgJh8mk+hiZn7lLKhuVA7JKU46N22gqdXQOlbDDRZoid48dj03o295vpx6Dm1mNs
Pr4FYNvunQm8vrKg6ZF047+DjflFB56sJpVz66KxN8C+zr66kp0bXNqig7tEpccO
3RjQjQ4EIOxvA1UuudhhBppiTz5TGwm0f5lGcEa7spAZvvvKaHeIAvB7pwR+Tmlx
bFKTCNc8JdzS+pIyUxrMRQRilXWbAWwsMOyaSznuk7AthjPfYz5aaD30rxboOApm
qwhfK+hlWIFbresCAwEAAaNCMEAwDwYDVR0TAQH/BAUwAwEB/zAOBgNVHQ8BAf8E
BAMCAQYwHQYDVR0OBBYEFAdM14R9OhyNlomW3TXE0cx6dIISMA0GCSqGSIb3DQEB
CwUAA4IBAQBeOyhv8+P4I+qsgFfqerdZRGkNsEUZctiL27Xb0qoN02xBrul/D/wm
rIA9BG1YWdM7zSiYepUuYG9yXGYJ6Z2LiD8Wwx8uhLcEdGItQfCe6ntxjbvOhCgG
bAKTzJJX2QsS+TRd/9F6xFdeoL8hss+dVbBJAQYJcIi7+1uL/0zxqd1/Q9ymA+Px
pqzUUqmiDrgkQErTgKA9H6XdMvXG0L+xyqj4tEyWMUT+9cuMNT5uWheMUjcbS0BV
OJwYMpgK+e2UN0u+R2fKSPx9/uBo4uRcIlqJ1BftItxtRxdCBBHDk64eYUFzdYEx
Pqy1yb0wRfi+JQUWsl1yx0sj2qxSz01S
-----END CERTIFICATE-----
";

fn sample_config(url: &str, ssrf_allowlist: Vec<String>) -> DirectoryProviderConfig {
    DirectoryProviderConfig {
        ldap_url: url.to_owned(),
        tls_mode: DirectoryTlsMode::None,
        tls: SelfHostedTlsConfig::default(),
        ssrf_policy: SsrfPolicy::new(ssrf_allowlist),
        bind_dn: "cn=readonly,dc=example,dc=com".to_owned(),
        base_dn: "dc=example,dc=com".to_owned(),
        user_search_base: Some("ou=users,dc=example,dc=com".to_owned()),
        user_filter: "(objectClass=inetOrgPerson)".to_owned(),
        group_search_base: Some("ou=groups,dc=example,dc=com".to_owned()),
        group_filter: "(objectClass=groupOfNames)".to_owned(),
        flavor: DirectoryFlavor::Generic,
        page_size: 250,
        attribute_map: DirectoryAttributeMap::default(),
    }
}

fn make_search_entry(dn: &str, attrs: &[(&str, &[&str])], bin_attrs: &[(&str, &[&[u8]])]) -> SearchEntry {
    let mut attr_map = HashMap::new();
    for (name, vals) in attrs {
        attr_map.insert((*name).to_owned(), vals.iter().map(|v| (*v).to_owned()).collect());
    }
    let mut bin_map = HashMap::new();
    for (name, vals) in bin_attrs {
        bin_map.insert((*name).to_owned(), vals.iter().map(|v| v.to_vec()).collect());
    }
    SearchEntry {
        dn: dn.to_owned(),
        attrs: attr_map,
        bin_attrs: bin_map,
    }
}

#[test]
fn rfc4515_filter_escaping_prevents_ldap_injection() {
    assert_eq!(escape_ldap_filter_value("alice"), "alice");
    assert_eq!(escape_ldap_filter_value(r"a\b*c(d)e"), r"a\5cb\2ac\28d\29e");
    assert_eq!(escape_ldap_filter_value("null\0byte"), r"null\00byte");

    let injection = "admin)(|(uid=*";
    let escaped = escape_ldap_filter_value(injection);
    assert_eq!(escaped, r"admin\29\28|\28uid=\2a");

    let attr_map = DirectoryAttributeMap::default();
    let templated = render_user_login_filter("(&(objectClass=person)(uid={login}))", injection, &attr_map);
    assert_eq!(templated, r"(&(objectClass=person)(uid=admin\29\28|\28uid=\2a))");

    let plain = render_user_login_filter("(objectClass=inetOrgPerson)", "alice*()", &attr_map);
    assert_eq!(
        plain,
        r"(&(objectClass=inetOrgPerson)(|(uid=alice\2a\28\29)(mail=alice\2a\28\29)(sAMAccountName=alice\2a\28\29)))"
    );

    assert_eq!(
        render_user_list_filter("(|(uid={login})(mail={email}))"),
        "(|(uid=*)(mail=*))"
    );
    assert_eq!(
        render_group_list_filter(""),
        "(|(objectClass=groupOfNames)(objectClass=groupOfUniqueNames)(objectClass=posixGroup)(objectClass=group))"
    );

    let in_chain =
        build_ad_in_chain_group_filter("(objectClass=group)", r"CN=Alice (Eng)\Admin,OU=Users,DC=corp,DC=local");
    assert_eq!(
        in_chain,
        r"(&(objectClass=group)(member:1.2.840.113556.1.4.1941:=CN=Alice \28Eng\29\5cAdmin,OU=Users,DC=corp,DC=local))"
    );
}

#[test]
fn disabled_account_detection_handles_ad_user_account_control_and_freeipa_ns_account_lock() {
    let mut active_ad = HashMap::new();
    active_ad.insert("userAccountControl".to_owned(), vec!["512".to_owned()]);
    assert!(!is_account_disabled(DirectoryFlavor::ActiveDirectory, &active_ad));

    let mut disabled_ad = HashMap::new();
    disabled_ad.insert("useraccountcontrol".to_owned(), vec!["514".to_owned()]);
    assert!(is_account_disabled(DirectoryFlavor::ActiveDirectory, &disabled_ad));

    let mut disabled_ad_no_expire = HashMap::new();
    disabled_ad_no_expire.insert("userAccountControl".to_owned(), vec!["66050".to_owned()]);
    assert!(is_account_disabled(
        DirectoryFlavor::ActiveDirectory,
        &disabled_ad_no_expire
    ));

    let mut locked_ipa = HashMap::new();
    locked_ipa.insert("nsAccountLock".to_owned(), vec!["TRUE".to_owned()]);
    assert!(is_account_disabled(DirectoryFlavor::FreeIpa, &locked_ipa));

    let mut unlocked_ipa = HashMap::new();
    unlocked_ipa.insert("nsaccountlock".to_owned(), vec!["false".to_owned()]);
    assert!(!is_account_disabled(DirectoryFlavor::FreeIpa, &unlocked_ipa));
}

#[test]
fn attribute_mapping_extracts_standard_and_fallback_fields_without_passwords() {
    let entry = make_search_entry(
        "uid=jdoe,ou=users,dc=example,dc=com",
        &[
            ("sAMAccountName", &["jdoe"]),
            ("mail", &["jdoe@example.com"]),
            ("cn", &["Jane Doe"]),
            ("title", &["Staff Engineer"]),
            ("ou", &["Platform"]),
            ("memberOf", &["cn=devs,ou=groups,dc=example,dc=com"]),
            ("userPassword", &["should-never-appear"]),
        ],
        &[("jpegPhoto", &[&[0xff, 0xd8, 0xff, 0xe0]])],
    );

    let cfg = sample_config("ldap://ldap.example.com:389", vec![]);
    let user = map_search_entry_to_user(&entry, &cfg);

    assert_eq!(user.external_subject, "uid=jdoe,ou=users,dc=example,dc=com");
    assert_eq!(user.username, "jdoe");
    assert_eq!(user.email, "jdoe@example.com");
    assert_eq!(user.display_name, "Jane Doe");
    assert_eq!(user.job_title.as_deref(), Some("Staff Engineer"));
    assert_eq!(user.department.as_deref(), Some("Platform"));
    assert_eq!(user.avatar_bytes.as_deref(), Some([0xff, 0xd8, 0xff, 0xe0].as_slice()));
    assert!(!user.is_disabled);
    assert_eq!(user.groups, vec!["cn=devs,ou=groups,dc=example,dc=com"]);
    assert!(user.raw_attributes.get("userPassword").is_none());
}

#[test]
fn nested_group_resolution_handles_cycles_self_loops_and_posix_member_uids() {
    let mut users = vec![
        DirectoryUser {
            external_subject: "uid=alice,ou=users,dc=example,dc=com".to_owned(),
            username: "alice".to_owned(),
            email: "alice@example.com".to_owned(),
            display_name: "Alice".to_owned(),
            job_title: None,
            department: None,
            avatar_bytes: None,
            is_disabled: false,
            groups: vec!["cn=leaf,ou=groups,dc=example,dc=com".to_owned()],
            raw_attributes: serde_json::Value::Null,
        },
        DirectoryUser {
            external_subject: "uid=bob,ou=users,dc=example,dc=com".to_owned(),
            username: "bob".to_owned(),
            email: "bob@example.com".to_owned(),
            display_name: "Bob".to_owned(),
            job_title: None,
            department: None,
            avatar_bytes: None,
            is_disabled: false,
            groups: vec![],
            raw_attributes: serde_json::Value::Null,
        },
    ];

    let raw_groups = vec![
        RawGroupEntry {
            dn: "cn=root,ou=groups,dc=example,dc=com".to_owned(),
            name: "Platform Admins".to_owned(),
            member_dns: vec![
                "cn=cycle_a,ou=groups,dc=example,dc=com".to_owned(),
                "cn=leaf,ou=groups,dc=example,dc=com".to_owned(),
                "cn=root,ou=groups,dc=example,dc=com".to_owned(), // self-loop
            ],
            member_uids: vec![],
        },
        RawGroupEntry {
            dn: "cn=cycle_a,ou=groups,dc=example,dc=com".to_owned(),
            name: "Cycle A".to_owned(),
            member_dns: vec!["cn=cycle_b,ou=groups,dc=example,dc=com".to_owned()],
            member_uids: vec!["bob".to_owned()],
        },
        RawGroupEntry {
            dn: "cn=cycle_b,ou=groups,dc=example,dc=com".to_owned(),
            name: "Cycle B".to_owned(),
            member_dns: vec!["cn=cycle_a,ou=groups,dc=example,dc=com".to_owned()], // A <-> B cycle
            member_uids: vec![],
        },
        RawGroupEntry {
            dn: "cn=leaf,ou=groups,dc=example,dc=com".to_owned(),
            name: "Leaf".to_owned(),
            member_dns: vec![],
            member_uids: vec![],
        },
    ];

    let resolved = resolve_nested_memberships(&mut users, &raw_groups);
    assert_eq!(resolved.len(), 4);

    let root = &resolved[0];
    assert_eq!(root.slug_hint, "platform-admins");
    assert!(
        root.member_subjects
            .contains(&"uid=alice,ou=users,dc=example,dc=com".to_owned())
    );
    assert!(
        root.member_subjects
            .contains(&"uid=bob,ou=users,dc=example,dc=com".to_owned())
    );
    assert_eq!(root.nested_group_subjects.len(), 3);
    assert!(
        !root
            .nested_group_subjects
            .contains(&"cn=root,ou=groups,dc=example,dc=com".to_owned())
    );

    // Alice got `leaf` via memberOf and `root` via upward/downward nested resolution.
    assert!(
        users[0]
            .groups
            .contains(&"cn=leaf,ou=groups,dc=example,dc=com".to_owned())
    );
    assert!(
        users[0]
            .groups
            .contains(&"cn=root,ou=groups,dc=example,dc=com".to_owned())
    );

    // Bob got `cycle_a`, `cycle_b`, and `root` via `memberUid` + cycle-safe traversal.
    assert!(
        users[1]
            .groups
            .contains(&"cn=cycle_a,ou=groups,dc=example,dc=com".to_owned())
    );
    assert!(
        users[1]
            .groups
            .contains(&"cn=cycle_b,ou=groups,dc=example,dc=com".to_owned())
    );
    assert!(
        users[1]
            .groups
            .contains(&"cn=root,ou=groups,dc=example,dc=com".to_owned())
    );
}

#[tokio::test]
async fn empty_password_and_empty_username_are_rejected_immediately() {
    let client = LdapClient::new();
    let cfg = sample_config("ldap://127.0.0.1:389", vec![]);
    let secrets = DirectorySecrets {
        bind_password: "svc".to_owned(),
    };

    // Even with a strict SSRF policy blocking 127.0.0.1, empty credentials short-circuit to Ok(None)
    // before any bind/search occurs.
    let res_empty_pw = client
        .authenticate_user(&cfg, &secrets, "alice", "")
        .await
        .expect("empty password must return Ok(None)");
    assert!(res_empty_pw.is_none());

    let res_empty_user = client
        .authenticate_user(&cfg, &secrets, "   ", "secret123")
        .await
        .expect("empty username must return Ok(None)");
    assert!(res_empty_user.is_none());
}

#[test]
fn tls_custom_ca_pem_builder_and_starttls_settings() {
    let base_store = build_ldap_root_cert_store(None).expect("native root store should build");
    let custom_store = build_ldap_root_cert_store(Some(TEST_CA_PEM)).expect("custom CA PEM store should build");
    assert_eq!(custom_store.len(), base_store.len() + 1);

    let bad_pem = build_ldap_root_cert_store(Some("not-a-pem"));
    assert!(matches!(bad_pem, Err(SdkError::TlsError(_))));

    let empty_block_pem = build_ldap_root_cert_store(Some("   \n  "));
    assert!(empty_block_pem.is_ok());

    let custom_tls = SelfHostedTlsConfig {
        custom_ca_pem: Some(TEST_CA_PEM.to_owned()),
        allow_insecure_tls: false,
        timeout_secs: 10,
    };
    assert!(build_rustls_client_config(&custom_tls).is_ok());

    let starttls_settings =
        build_ldap_conn_settings(DirectoryTlsMode::StartTls, &custom_tls).expect("StartTLS settings should build");
    assert!(starttls_settings.starttls());

    let ldaps_settings =
        build_ldap_conn_settings(DirectoryTlsMode::Ldaps, &custom_tls).expect("LDAPS settings should build");
    assert!(!ldaps_settings.starttls());

    let insecure_tls = SelfHostedTlsConfig {
        custom_ca_pem: None,
        allow_insecure_tls: true,
        timeout_secs: 5,
    };
    assert!(build_rustls_client_config(&insecure_tls).is_ok());
    assert!(build_ldap_conn_settings(DirectoryTlsMode::StartTls, &insecure_tls).is_ok());
}

#[tokio::test]
async fn ssrf_policy_blocks_private_and_metadata_ldap_targets() {
    let plugin = LdapDirectoryPlugin::new();
    let secrets = DirectorySecrets {
        bind_password: "pw".to_owned(),
    };

    for blocked_url in [
        "ldap://127.0.0.1:389",
        "ldaps://localhost:636",
        "ldap://10.20.30.40:389",
        "ldap://169.254.169.254:389",
    ] {
        let cfg = sample_config(blocked_url, vec![]);
        let err = plugin
            .test_connection(&cfg, &secrets)
            .await
            .expect_err("SSRF policy must block default internal/metadata LDAP URL");
        assert!(matches!(err, SdkError::SsrfBlocked(_, _)));

        let auth_err = plugin
            .authenticate_user(&cfg, &secrets, "alice", "password")
            .await
            .expect_err("SSRF policy must block authenticate_user");
        assert!(matches!(auth_err, SdkError::SsrfBlocked(_, _)));

        let list_err = plugin
            .list_users_and_groups(&cfg, &secrets)
            .await
            .expect_err("SSRF policy must block list_users_and_groups");
        assert!(matches!(list_err, SdkError::SsrfBlocked(_, _)));
    }

    // Cloud metadata remains unconditionally blocked even if explicitly allowlisted.
    let metadata_allowlisted = sample_config(
        "ldap://169.254.169.254:389",
        vec!["169.254.169.254".to_owned(), "169.254.0.0/16".to_owned()],
    );
    let err = plugin
        .test_connection(&metadata_allowlisted, &secrets)
        .await
        .expect_err("cloud metadata must remain blocked even with allowlist");
    assert!(matches!(err, SdkError::SsrfBlocked(_, _)));
}

#[test]
fn env_defaults_redacts_password_and_plugin_registers_cleanly() {
    let vars = HashMap::from([
        ("LDAP_URL", "ldap://dir.corp.example.com:389"),
        ("LDAP_BASE_DN", "dc=corp,dc=example,dc=com"),
        ("LDAP_USERNAME", "cn=svc,dc=corp,dc=example,dc=com"),
        ("LDAP_PASSWORD", "super-secret-value-never-leaked"),
        ("LDAP_STARTTLS", "true"),
        ("LDAP_ALLOW_INSECURE_TLS", "false"),
        ("LDAP_USER_FILTER", "(objectClass=person)"),
        ("LDAP_GROUP_FILTER", "(objectClass=group)"),
    ]);

    let defaults = LdapEnvDefaults::from_lookup(|k| vars.get(k).map(|v| (*v).to_owned()));
    assert!(defaults.is_configured());
    assert_eq!(defaults.resolved_tls_mode(), DirectoryTlsMode::StartTls);

    let debug_str = format!("{defaults:?}");
    assert!(!debug_str.contains("super-secret-value-never-leaked"));
    assert!(debug_str.contains("[REDACTED]"));

    let sanitized = defaults.to_sanitized_json();
    let json_str = sanitized.to_string();
    assert!(!json_str.contains("super-secret-value-never-leaked"));
    assert_eq!(sanitized["has_bind_password"], serde_json::json!(true));

    let (cfg, secrets) = defaults.into_provider_config(vec![], DirectoryFlavor::ActiveDirectory);
    assert_eq!(cfg.ldap_url, "ldap://dir.corp.example.com:389");
    assert_eq!(secrets.bind_password, "super-secret-value-never-leaked");
    assert!(!format!("{secrets:?}").contains("super-secret-value-never-leaked"));

    let registry = PluginRegistry::new();
    registry.register(std::sync::Arc::new(LdapDirectoryPlugin::new()));
    let desc = registry
        .get(LDAP_DIRECTORY_PLUGIN_ID)
        .expect("ldap plugin registered")
        .descriptor();
    assert_eq!(desc.category, PluginCategory::Identity);
    assert_eq!(desc.secret_fields, vec!["bind_password"]);
}

#[test]
fn static_invariant_zero_ldap_write_operations_in_crate_source() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let forbidden_tokens = [
        ".add(",
        ".modify(",
        ".delete(",
        ".modifydn(",
        "PassMod",
        "Mod::Add",
        "Mod::Delete",
        "Mod::Replace",
        "Mod::Increment",
        "LdapOp::Add",
        "LdapOp::Modify",
        "LdapOp::Delete",
        "LdapOp::ModifyDN",
        "exop_impl::passmod",
    ];

    let mut inspected = 0_usize;
    for entry in fs::read_dir(&src_dir).expect("read crates/integration-ldap/src") {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        inspected += 1;
        let content = fs::read_to_string(&path).expect("read rs source file");
        let code_only: String = content
            .lines()
            .filter(|line| {
                let trimmed = line.trim_start();
                !trimmed.starts_with("//")
            })
            .collect::<Vec<_>>()
            .join("\n");

        for token in forbidden_tokens {
            assert!(
                !code_only.contains(token),
                "forbidden LDAP write token '{token}' found in {}",
                path.display()
            );
        }
    }
    assert!(inspected >= 6, "expected all 6 src modules to be inspected");
}

#[tokio::test]
async fn integration_plugin_health_check_validates_config_and_ssrf() {
    let plugin = LdapDirectoryPlugin::new();

    let invalid_ctx = PluginContext {
        organization_id: 1,
        project_id: None,
        config: serde_json::json!({ "unexpected": true }),
        secrets: SecretMap::new(),
        ssrf_policy: SsrfPolicy::strict(),
        tls: SelfHostedTlsConfig::default(),
    };
    let err = plugin
        .health_check(&invalid_ctx)
        .await
        .expect_err("invalid config must return SdkError::InvalidConfig");
    assert!(matches!(err, SdkError::InvalidConfig(_)));

    let ssrf_ctx = PluginContext {
        organization_id: 1,
        project_id: None,
        config: serde_json::json!({
            "ldap_url": "ldap://127.0.0.1:389",
            "base_dn": "dc=example,dc=com"
        }),
        secrets: SecretMap::new(),
        ssrf_policy: SsrfPolicy::strict(),
        tls: SelfHostedTlsConfig::default(),
    };
    let ssrf_err = plugin
        .health_check(&ssrf_ctx)
        .await
        .expect_err("strict SSRF policy must block loopback LDAP target in health_check");
    assert!(matches!(ssrf_err, SdkError::SsrfBlocked(_, _)));
}
