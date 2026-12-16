use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use app::actions::directory::sync::{dry_run_directory_sync, reconcile_user_mapped_groups, run_directory_sync};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    DefaultAssignee, DirectoryConfig, ExternalIdentity, GranteeType, Group, GroupMember, PermissionScheme,
    PermissionSchemeGrant, Project, ProjectPermission, ProjectRole, ProjectRoleAssignment, ProjectTemplate,
    SubjectType, User,
};
use app::services::permissions::PermissionService;
use integration_ldap::{LdapDirectoryPlugin, LdapEnvDefaults};
use integration_sdk::{DirectoryFlavor, DirectoryProvider, DirectoryTlsMode, SelfHostedTlsConfig};
use laravel::auth::Access;
use laravel::db::Json as DbJson;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

static CONTAINER_SEQ: AtomicU64 = AtomicU64::new(1);

struct EphemeralOpenLdap {
    name: String,
    ldap_port: u16,
    ldaps_port: u16,
    ca_pem: String,
}

impl EphemeralOpenLdap {
    fn start() -> Self {
        let seq = CONTAINER_SEQ.fetch_add(1, Ordering::Relaxed);
        let name = format!("compasify-m6-openldap-{}-{seq}", std::process::id());

        let _ = Command::new("docker").args(["rm", "-f", &name]).output();

        let run_out = Command::new("docker")
            .args([
                "run",
                "-d",
                "--name",
                &name,
                "--ulimit",
                "nofile=1024:1024",
                "-e",
                "LDAP_ORGANISATION=Example Inc",
                "-e",
                "LDAP_DOMAIN=example.org",
                "-e",
                "LDAP_ADMIN_PASSWORD=adminpassword",
                "-e",
                "LDAP_TLS=true",
                "-e",
                "LDAP_TLS_VERIFY_CLIENT=never",
                "-p",
                "127.0.0.1:0:389",
                "-p",
                "127.0.0.1:0:636",
                "osixia/openldap:1.5.0",
            ])
            .output()
            .expect("docker run osixia/openldap:1.5.0");

        assert!(
            run_out.status.success(),
            "Failed to start osixia/openldap:1.5.0: {}",
            String::from_utf8_lossy(&run_out.stderr)
        );

        let guard = Self {
            name: name.clone(),
            ldap_port: 0,
            ldaps_port: 0,
            ca_pem: String::new(),
        };

        let mut ready = false;
        for _ in 0..60 {
            let logs = Command::new("docker").args(["logs", &name]).output();
            let started_final = logs
                .as_ref()
                .map(|o| {
                    let s = String::from_utf8_lossy(&o.stdout);
                    let e = String::from_utf8_lossy(&o.stderr);
                    s.contains("slapd starting") || e.contains("slapd starting")
                })
                .unwrap_or(false);
            if started_final {
                let probe = Command::new("docker")
                    .args([
                        "exec",
                        &name,
                        "ldapwhoami",
                        "-x",
                        "-H",
                        "ldap://localhost:389",
                        "-D",
                        "cn=admin,dc=example,dc=org",
                        "-w",
                        "adminpassword",
                    ])
                    .output();
                if let Ok(out) = probe
                    && out.status.success()
                {
                    ready = true;
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        assert!(
            ready,
            "Timed out waiting for OpenLDAP container '{name}' to become ready"
        );

        let ldap_port = Self::inspect_host_port(&name, "389");
        let ldaps_port = Self::inspect_host_port(&name, "636");
        let ca_out = Command::new("docker")
            .args(["exec", &name, "cat", "/container/service/slapd/assets/certs/ca.crt"])
            .output()
            .expect("read OpenLDAP CA cert");
        let ca_pem = String::from_utf8_lossy(&ca_out.stdout).to_string();

        // Forget temporary guard and return fully populated guard.
        std::mem::forget(guard);
        Self {
            name,
            ldap_port,
            ldaps_port,
            ca_pem,
        }
    }

    fn inspect_host_port(container: &str, container_port: &str) -> u16 {
        let out = Command::new("docker")
            .args(["port", container, container_port])
            .output()
            .expect("docker port");
        assert!(out.status.success(), "docker port failed for {container_port}");
        let stdout = String::from_utf8_lossy(&out.stdout);
        let first_line = stdout.lines().next().expect("port mapping line").trim();
        let port_str = first_line.rsplit(':').next().expect("port suffix");
        port_str.parse::<u16>().expect("valid host port")
    }

    fn ldap_url(&self) -> String {
        format!("ldap://127.0.0.1:{}", self.ldap_port)
    }

    fn ldaps_url(&self) -> String {
        format!("ldaps://127.0.0.1:{}", self.ldaps_port)
    }

    fn ldapadd(&self, ldif: &str) {
        let mut child = Command::new("docker")
            .args([
                "exec",
                "-i",
                &self.name,
                "ldapadd",
                "-x",
                "-H",
                "ldap://localhost:389",
                "-D",
                "cn=admin,dc=example,dc=org",
                "-w",
                "adminpassword",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn ldapadd");

        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(ldif.as_bytes())
            .expect("write ldif");
        let out = child.wait_with_output().expect("wait ldapadd");
        assert!(
            out.status.success(),
            "ldapadd failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn ldapdelete(&self, dn: &str) {
        let out = Command::new("docker")
            .args([
                "exec",
                &self.name,
                "ldapdelete",
                "-x",
                "-H",
                "ldap://localhost:389",
                "-D",
                "cn=admin,dc=example,dc=org",
                "-w",
                "adminpassword",
                dn,
            ])
            .output()
            .expect("ldapdelete");
        assert!(
            out.status.success(),
            "ldapdelete failed for {dn}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

impl Drop for EphemeralOpenLdap {
    fn drop(&mut self) {
        let _ = Command::new("docker").args(["rm", "-f", &self.name]).output();
    }
}

#[laravel::test]
async fn openldap_docker_e2e_jit_nested_groups_sync_suspend_fault_isolation_and_break_glass(
    app: Application,
) -> laravel::Result<()> {
    let ldap = EphemeralOpenLdap::start();

    // Seed OUs, 3 users (alice, bob, nomail), and nested groupOfNames (alice -> backend-devs -> engineering)
    ldap.ldapadd(
        "\
dn: ou=users,dc=example,dc=org
objectClass: organizationalUnit
ou: users

dn: ou=groups,dc=example,dc=org
objectClass: organizationalUnit
ou: groups

dn: uid=alice,ou=users,dc=example,dc=org
objectClass: inetOrgPerson
uid: alice
cn: Alice Developer
sn: Developer
displayName: Alice Developer
mail: alice@example.org
title: Staff Engineer
ou: Platform
userPassword: AlicePass123!

dn: uid=bob,ou=users,dc=example,dc=org
objectClass: inetOrgPerson
uid: bob
cn: Bob Ops
sn: Ops
displayName: Bob Ops
mail: bob@example.org
title: SRE
ou: Infrastructure
userPassword: BobPass123!

dn: uid=nomail,ou=users,dc=example,dc=org
objectClass: inetOrgPerson
uid: nomail
cn: No Mail User
sn: User
userPassword: NoMailPass123!

dn: cn=backend-devs,ou=groups,dc=example,dc=org
objectClass: groupOfNames
cn: backend-devs
member: uid=alice,ou=users,dc=example,dc=org

dn: cn=engineering,ou=groups,dc=example,dc=org
objectClass: groupOfNames
cn: engineering
member: cn=backend-devs,ou=groups,dc=example,dc=org
member: uid=bob,ou=users,dc=example,dc=org
",
    );

    // Local break-glass super-admin (Org A) + secondary Org B with an unreachable LDAP config (fault isolation)
    let super_admin = create!(User::factory() {
        email: "breakglass-docker@example.org",
        password: "BreakGlassDockerPassword123!",
        auth_source: "local",
        is_super_admin: true,
    })
    .await?;
    let org_a = create_organization_with_defaults(&super_admin, "OpenLDAP Org A", Some("openldap-a")).await?;

    let org_b_owner = User::factory().create().await?;
    let org_b = create_organization_with_defaults(&org_b_owner, "Faulty Org B", Some("openldap-b")).await?;

    // Unreachable DirectoryConfig created FIRST (id < org_a cfg) to verify fault isolation in login & sync
    create!(DirectoryConfig {
        organization_id: org_b.id,
        name: "Unreachable Org B LDAP",
        ldap_url: "ldap://127.0.0.1:19489",
        tls_mode: "none",
        ssrf_allowlist: DbJson(vec!["127.0.0.1".to_owned()]),
        base_dn: "dc=example,dc=org",
        user_filter: "(&(objectClass=inetOrgPerson)(|(uid={login})(mail={login})))",
        group_filter: "(objectClass=groupOfNames)",
        is_active: true,
    })
    .await?;

    // Configure Org A live OpenLDAP via HTTP Admin endpoint
    let create_res = app
        .post("/admin/directories")
        .acting_as(&super_admin)
        .json(json!({
            "name": "Live OpenLDAP",
            "directory_flavor": "open_ldap",
            "ldap_url": ldap.ldap_url(),
            "tls_mode": "none",
            "ssrf_allowlist": ["127.0.0.1"],
            "bind_dn": "cn=admin,dc=example,dc=org",
            "bind_password": "adminpassword",
            "base_dn": "dc=example,dc=org",
            "user_search_base": "ou=users,dc=example,dc=org",
            "user_filter": "(&(objectClass=inetOrgPerson)(|(uid={login})(mail={login})))",
            "group_search_base": "ou=groups,dc=example,dc=org",
            "group_filter": "(objectClass=groupOfNames)",
            "group_mapping": {
                "cn=engineering,ou=groups,dc=example,dc=org": "developers"
            },
            "auto_provision": true,
            "auto_suspend": true,
            "is_active": true
        }))
        .await;
    create_res.assert_status(201);
    let cfg_dto: Value = create_res.json();
    let cfg_id = cfg_dto["id"].as_u64().expect("directory config id");

    // 1. Test Connection (plain) & LDAPS (with Custom CA PEM / allow_insecure_tls for 127.0.0.1 IP cert)
    let conn_res = app
        .post(format!("/admin/directories/{cfg_id}/test-connection"))
        .acting_as(&super_admin)
        .json(json!({}))
        .await
        .assert_ok()
        .json();
    assert_eq!(conn_res["reachable"], true, "test-connection response: {conn_res}");
    assert_eq!(conn_res["bind_ok"], true);
    assert!(conn_res["sample_user_count"].as_u64().unwrap_or(0) >= 2);
    assert!(conn_res["sample_group_count"].as_u64().unwrap_or(0) >= 2);

    // Also verify LDAPS connection against OpenLDAP port 636 using Custom CA PEM from the container
    let ldaps_plugin = LdapDirectoryPlugin::new();
    let ldaps_cfg = integration_sdk::DirectoryProviderConfig {
        ldap_url: ldap.ldaps_url(),
        tls_mode: DirectoryTlsMode::Ldaps,
        tls: SelfHostedTlsConfig {
            custom_ca_pem: Some(ldap.ca_pem.clone()),
            allow_insecure_tls: true,
            timeout_secs: 10,
        },
        ssrf_policy: integration_sdk::SsrfPolicy::new(vec!["127.0.0.1".to_owned()]),
        bind_dn: "cn=admin,dc=example,dc=org".to_owned(),
        base_dn: "dc=example,dc=org".to_owned(),
        user_search_base: Some("ou=users,dc=example,dc=org".to_owned()),
        user_filter: "(&(objectClass=inetOrgPerson)(|(uid={login})(mail={login})))".to_owned(),
        group_search_base: Some("ou=groups,dc=example,dc=org".to_owned()),
        group_filter: "(objectClass=groupOfNames)".to_owned(),
        flavor: DirectoryFlavor::OpenLdap,
        page_size: 500,
        attribute_map: Default::default(),
    };
    let ldaps_secrets = integration_sdk::DirectorySecrets {
        bind_password: "adminpassword".to_owned(),
    };
    let ldaps_report = ldaps_plugin.test_connection(&ldaps_cfg, &ldaps_secrets).await.unwrap();
    assert!(ldaps_report.reachable && ldaps_report.bind_ok && ldaps_report.tls_active);

    // 2. Test Auth (valid + invalid + empty password rejection)
    let auth_ok = app
        .post(format!("/admin/directories/{cfg_id}/test-auth"))
        .acting_as(&super_admin)
        .json(json!({ "username": "alice", "password": "AlicePass123!" }))
        .await
        .assert_ok()
        .json();
    assert_eq!(auth_ok["authenticated"], true);
    assert_eq!(auth_ok["user"]["email"], "alice@example.org");

    let auth_bad = app
        .post(format!("/admin/directories/{cfg_id}/test-auth"))
        .acting_as(&super_admin)
        .json(json!({ "username": "alice", "password": "WrongPassword!" }))
        .await
        .assert_ok()
        .json();
    assert_eq!(auth_bad["authenticated"], false);

    assert!(
        ldaps_plugin
            .authenticate_user(&ldaps_cfg, &ldaps_secrets, "alice", "")
            .await
            .unwrap()
            .is_none()
    );

    // 3. Project & PermissionScheme using "developers" group -> verifies nested LDAP group grants BrowseProjects
    let dev_group = Group::first_where(Group::organization_id.eq(org_a.id) & Group::slug.eq("developers"))
        .await?
        .expect("default developers group");
    let scheme = create!(PermissionScheme {
        organization_id: org_a.id,
        name: "LDAP Role Scheme",
        is_default: false,
    })
    .await?;
    let devs_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org_a.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(PermissionSchemeGrant {
        permission_scheme_id: scheme.id,
        permission: ProjectPermission::BrowseProjects,
        grantee_type: GranteeType::ProjectRole,
        grantee_id: Some(devs_role.id),
    })
    .await?;
    let project = create!(Project {
        organization_id: org_a.id,
        key: "OLDP",
        name: "OpenLDAP Project",
        template: ProjectTemplate::Scrum,
        lead_id: Some(super_admin.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: "#0C66E4",
        permission_scheme_id: scheme.id,
    })
    .await?;
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: devs_role.id,
        subject_type: SubjectType::Group,
        subject_id: dev_group.id,
    })
    .await?;

    // 4. JIT Provisioning via POST /login using LDAP username "alice" (even though Org B LDAP is unreachable!)
    let alice_login = app
        .post("/login")
        .form([("email", "alice"), ("password", "AlicePass123!")])
        .await;
    alice_login.assert_redirect_to("/your-work");

    let alice = User::first_where(User::email.eq("alice@example.org"))
        .await?
        .expect("alice JIT provisioned");
    assert_eq!(alice.auth_source, "ldap");
    assert_eq!(alice.job_title.as_deref(), Some("Staff Engineer"));
    alice_login.assert_authenticated_as(&alice);

    // Alice got "developers" via nested group (alice -> backend-devs -> engineering) -> BrowseProjects allowed!
    assert_eq!(
        PermissionService::authorize_project(&alice, &project, ProjectPermission::BrowseProjects).await?,
        Access::allow()
    );

    // Wrong password on POST /login fails cleanly
    app.post("/login")
        .form([("email", "alice"), ("password", "WrongPass")])
        .await
        .assert_invalid(&["email"]);

    // 5. Dry-run sync -> 0 DB writes (bob not yet provisioned, nomail warning emitted)
    let dry_res = app
        .post(format!("/admin/directories/{cfg_id}/dry-run"))
        .acting_as(&super_admin)
        .json(json!({}))
        .await
        .assert_ok()
        .json();
    assert_eq!(dry_res["dry_run"], true);
    assert_eq!(dry_res["users_scanned"], 3);
    assert_eq!(dry_res["users_created"], 1);
    assert!(
        dry_res["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w.as_str().unwrap_or("").contains("nomail"))
    );
    assert!(User::first_where(User::email.eq("bob@example.org")).await?.is_none());

    // Add alice to an unmapped manual group before full sync
    let manual_group = create!(Group {
        organization_id: org_a.id,
        name: "Manual Ops Guild",
        slug: "manual-ops-guild",
        is_system: false,
    })
    .await?;
    create!(GroupMember {
        group_id: manual_group.id,
        user_id: alice.id,
        created_at: laravel::now(),
    })
    .await?;

    // 6. Full sync -> provisions bob, skips nomail with warning, preserves alice's manual group
    let sync_res = app
        .post(format!("/admin/directories/{cfg_id}/sync"))
        .acting_as(&super_admin)
        .json(json!({}))
        .await
        .assert_ok()
        .json();
    assert_eq!(sync_res["dry_run"], false);
    assert_eq!(sync_res["users_scanned"], 3);
    assert_eq!(sync_res["users_created"], 1);
    assert!(
        sync_res["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w.as_str().unwrap_or("").contains("nomail"))
    );

    let bob = User::first_where(User::email.eq("bob@example.org"))
        .await?
        .expect("bob provisioned by sync");
    assert_eq!(bob.auth_source, "ldap");
    assert!(
        GroupMember::query()
            .filter(GroupMember::group_id.eq(manual_group.id) & GroupMember::user_id.eq(alice.id))
            .exists()
            .await?
    );

    // Create PersonalApiToken for bob and confirm active session + API token both work before suspension
    let tok_res = app
        .post("/profile/api-tokens")
        .acting_as(&bob)
        .json(json!({ "name": "Bob CLI Token", "scopes": ["read"] }))
        .await;
    tok_res.assert_status(201);
    let bob_token = tok_res.json()["plaintext_token"].as_str().unwrap().to_owned();
    app.get("/api/v1/me").token(&bob_token).await.assert_ok();
    app.get("/your-work").acting_as(&bob).await.assert_ok();

    // 7. Remove bob from OpenLDAP -> sync auto-suspends bob, blocks session/login/API token
    ldap.ldapdelete("uid=bob,ou=users,dc=example,dc=org");
    let sync_suspend = app
        .post(format!("/admin/directories/{cfg_id}/sync"))
        .acting_as(&super_admin)
        .json(json!({}))
        .await
        .assert_ok()
        .json();
    assert_eq!(sync_suspend["users_suspended"], 1);

    let bob_suspended = User::find_or_fail(bob.id).await?;
    assert!(bob_suspended.suspended_at.is_some());
    let bob_ei = ExternalIdentity::first_where(ExternalIdentity::user_id.eq(bob.id))
        .await?
        .unwrap();
    assert!(bob_ei.suspended_by_directory);

    // Suspended user's session & API token & login are blocked
    app.get("/your-work")
        .acting_as(&bob_suspended)
        .await
        .assert_redirect_to("/login");
    app.get("/api/v1/me").token(&bob_token).await.assert_unauthorized();

    // 8. Re-add bob to OpenLDAP -> sync reactivates directory-suspended bob
    ldap.ldapadd(
        "\
dn: uid=bob,ou=users,dc=example,dc=org
objectClass: inetOrgPerson
uid: bob
cn: Bob Ops
sn: Ops
displayName: Bob Ops
mail: bob@example.org
userPassword: BobPass123!
",
    );
    let sync_reactivate = app
        .post(format!("/admin/directories/{cfg_id}/sync"))
        .acting_as(&super_admin)
        .json(json!({}))
        .await
        .assert_ok()
        .json();
    assert_eq!(sync_reactivate["users_reactivated"], 1);

    let bob_reactivated = User::find_or_fail(bob.id).await?;
    assert!(bob_reactivated.suspended_at.is_none());
    app.get("/your-work").acting_as(&bob_reactivated).await.assert_ok();

    // 9. Manual admin suspension sets suspended_by_directory=false -> directory sync MUST keep user suspended!
    app.post(format!("/admin/users/{}/suspend", bob.id))
        .acting_as(&super_admin)
        .json(json!({}))
        .await
        .assert_ok();
    let bob_manual = User::find_or_fail(bob.id).await?;
    assert!(bob_manual.suspended_at.is_some());

    app.post(format!("/admin/directories/{cfg_id}/sync"))
        .acting_as(&super_admin)
        .json(json!({}))
        .await
        .assert_ok();
    let bob_after_sync = User::find_or_fail(bob.id).await?;
    assert!(
        bob_after_sync.suspended_at.is_some(),
        "Manually suspended user must NOT be auto-reactivated by directory sync"
    );

    // Unmapped group preservation helper sanity check
    reconcile_user_mapped_groups(
        org_a.id,
        alice.id,
        &[],
        &json!({ "cn=engineering,ou=groups,dc=example,dc=org": "developers" }),
    )
    .await?;
    assert!(
        GroupMember::query()
            .filter(GroupMember::group_id.eq(manual_group.id) & GroupMember::user_id.eq(alice.id))
            .exists()
            .await?
    );

    // Confirm Org B unreachable sync marks failed without impacting Org A
    let mut cfg_b = DirectoryConfig::first_where(DirectoryConfig::organization_id.eq(org_b.id))
        .await?
        .unwrap();
    let b_summary = run_directory_sync(&mut cfg_b, "manual").await?;
    assert!(!b_summary.warnings.is_empty());
    assert_eq!(cfg_b.last_sync_status.as_deref(), Some("failed"));
    assert!(
        dry_run_directory_sync(&DirectoryConfig::find_or_fail(cfg_id).await?)
            .await
            .is_ok()
    );

    // 10. Break-Glass Local Super-Admin Fallback: stop/remove OpenLDAP container completely while DirectoryConfig is active
    drop(ldap);

    app.post("/login")
        .form([
            ("email", "breakglass-docker@example.org"),
            ("password", "BreakGlassDockerPassword123!"),
        ])
        .await
        .assert_redirect_to("/your-work")
        .assert_authenticated_as(&super_admin);

    Ok(())
}

fn read_dotenv_map() -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let Ok(raw) = std::fs::read_to_string(".env") else {
        return map;
    };
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim().to_owned();
        let mut val = v.trim().to_owned();
        if ((val.starts_with('"') && val.ends_with('"')) || (val.starts_with('\'') && val.ends_with('\'')))
            && val.len() >= 2
        {
            val = val[1..val.len() - 1].to_owned();
        }
        val = val.replace("\\n", "\n");
        map.insert(key, val);
    }
    map
}

#[laravel::test]
#[ignore = "Read-only probe against optional .env LDAP_URL; run explicitly via --ignored"]
async fn readonly_env_ldap_connection_and_dry_run(_app: Application) -> laravel::Result<()> {
    let mut defaults = LdapEnvDefaults::from_env();
    if !defaults.is_configured() {
        let dotenv = read_dotenv_map();
        defaults = LdapEnvDefaults::from_lookup(|key| {
            std::env::var(key)
                .ok()
                .filter(|v| !v.trim().is_empty())
                .or_else(|| dotenv.get(key).cloned())
        });
    }
    if !defaults.is_configured() {
        println!("ENV_LDAP_CONFIGURED=false");
        return Ok(());
    }

    let (cfg, secrets) = defaults.into_provider_config(
        vec![
            "10.0.0.0/8".to_owned(),
            "172.16.0.0/12".to_owned(),
            "192.168.0.0/16".to_owned(),
        ],
        DirectoryFlavor::Generic,
    );
    let plugin = LdapDirectoryPlugin::new();

    let classify = |r: &integration_sdk::DirectoryConnectionReport| -> &'static str {
        r.diagnostics
            .first()
            .map(|d| {
                let lower = d.to_ascii_lowercase();
                if lower.contains("cert")
                    || lower.contains("tls")
                    || lower.contains("handshake")
                    || lower.contains("rustls")
                {
                    "tls_error"
                } else if lower.contains("timed out") || lower.contains("timeout") {
                    "timeout"
                } else if lower.contains("refused")
                    || lower.contains("unreachable")
                    || lower.contains("10060")
                    || lower.contains("10061")
                    || lower.contains("10051")
                {
                    "network_unreachable"
                } else if lower.contains("bind") || lower.contains("invalidcredentials") || lower.contains("rc=49") {
                    "bind_rejected"
                } else if lower.contains("connect") {
                    "connect_error"
                } else {
                    "other"
                }
            })
            .unwrap_or("none")
    };

    // Probe 1: exact env defaults (StartTls when LDAP_STARTTLS unset)
    let report = plugin
        .test_connection(&cfg, &secrets)
        .await
        .expect("read-only test_connection");

    let mut insecure_report = None;
    let mut plain_report = None;
    let mut effective_cfg = cfg.clone();
    let mut effective_report = report.clone();

    if !effective_report.bind_ok && defaults.starttls.is_none() {
        let mut insecure_cfg = cfg.clone();
        insecure_cfg.tls.allow_insecure_tls = true;
        if let Ok(r) = plugin.test_connection(&insecure_cfg, &secrets).await {
            if r.bind_ok {
                effective_cfg = insecure_cfg;
                effective_report = r.clone();
            }
            insecure_report = Some(r);
        }

        if !effective_report.bind_ok {
            let mut plain_cfg = cfg.clone();
            plain_cfg.tls_mode = DirectoryTlsMode::None;
            if let Ok(r) = plugin.test_connection(&plain_cfg, &secrets).await {
                if r.bind_ok || r.reachable {
                    effective_cfg = plain_cfg;
                    effective_report = r.clone();
                }
                plain_report = Some(r);
            }
        }
    }

    let snapshot = if effective_report.bind_ok {
        Some(
            plugin
                .list_users_and_groups(&effective_cfg, &secrets)
                .await
                .expect("read-only list_users_and_groups"),
        )
    } else {
        None
    };

    // SECURITY RULE: Print ONLY non-secret reachability/bind/TLS booleans, error category, and aggregate counts!
    println!(
        "ENV_LDAP_READONLY starttls=(reachable:{},bind:{},kind:{}) starttls_insecure=(reachable:{},bind:{},kind:{}) plain=(reachable:{},bind:{},kind:{}) effective_tls={:?} sample_users={} sample_groups={} snapshot_users={} snapshot_groups={} warnings={}",
        report.reachable,
        report.bind_ok,
        classify(&report),
        insecure_report.as_ref().map(|r| r.reachable).unwrap_or(false),
        insecure_report.as_ref().map(|r| r.bind_ok).unwrap_or(false),
        insecure_report.as_ref().map(classify).unwrap_or("skipped"),
        plain_report.as_ref().map(|r| r.reachable).unwrap_or(false),
        plain_report.as_ref().map(|r| r.bind_ok).unwrap_or(false),
        plain_report.as_ref().map(classify).unwrap_or("skipped"),
        effective_cfg.tls_mode,
        effective_report.sample_user_count,
        effective_report.sample_group_count,
        snapshot.as_ref().map(|s| s.users.len()).unwrap_or(0),
        snapshot.as_ref().map(|s| s.groups.len()).unwrap_or(0),
        snapshot.as_ref().map(|s| s.warnings.len()).unwrap_or(0),
    );

    if effective_report.reachable && !effective_report.bind_ok {
        eprintln!(
            "NOTE: .env LDAP host was reachable over StartTLS(insecure)/plain, but simple_bind returned bind_rejected (verify whether LDAP_USERNAME needs full DN/UPN and whether LDAP_CA_CERT_PEM/LDAP_ALLOW_INSECURE_TLS is needed)."
        );
    }
    Ok(())
}
