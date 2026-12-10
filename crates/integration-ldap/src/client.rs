use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use integration_sdk::{
    DirectoryAttributeMap, DirectoryConnectionReport, DirectoryFlavor, DirectoryGroup, DirectoryProviderConfig,
    DirectorySecrets, DirectorySnapshot, DirectoryTlsMode, DirectoryUser, SdkError, SdkResult,
};
use ldap3::adapters::{Adapter, EntriesOnly, PagedResults};
use ldap3::result::LdapError;
use ldap3::{Ldap, LdapConnAsync, Scope, SearchEntry, SearchOptions};
use url::Url;

use crate::filter::{
    build_ad_in_chain_group_filter, render_group_list_filter, render_user_list_filter, render_user_login_filter,
};
use crate::tls::build_ldap_conn_settings;

/// Intermediate parsed group record used for portable recursive nested-group resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawGroupEntry {
    pub dn: String,
    pub name: String,
    pub member_dns: Vec<String>,
    pub member_uids: Vec<String>,
}

/// Strictly read-only LDAP / Active Directory client.
///
/// **Security Invariant:** This client performs ONLY read-only LDAP operations
/// (`LdapConnAsync::from_url_with_settings`, `simple_bind`, `unbind`, `streaming_search_with`,
/// and `search`). Zero directory mutations (`add`, `modify`, `delete`, `modifydn`, `PassMod`)
/// exist anywhere in this crate.
#[derive(Debug, Clone, Copy, Default)]
pub struct LdapClient;

impl LdapClient {
    /// Creates a new read-only `LdapClient`.
    pub fn new() -> Self {
        Self
    }

    /// Tests directory reachability, TLS negotiation, service bind credentials, and bounded
    /// sample user/group searches without modifying any directory objects.
    pub async fn test_connection(
        &self,
        cfg: &DirectoryProviderConfig,
        secrets: &DirectorySecrets,
    ) -> SdkResult<DirectoryConnectionReport> {
        let started = Instant::now();
        let validated = cfg.ssrf_policy.validate_ldap_url_with_dns(&cfg.ldap_url).await?;
        let parsed_url =
            Url::parse(&validated.url).map_err(|err| SdkError::InvalidConfig(format!("invalid LDAP URL: {err}")))?;
        let settings = build_ldap_conn_settings(cfg.tls_mode, &cfg.tls)?;
        let timeout = Duration::from_secs(cfg.tls.timeout_secs.clamp(3, 120));
        let tls_active = validated.scheme == "ldaps" || cfg.tls_mode == DirectoryTlsMode::StartTls;

        let mut diagnostics = Vec::new();
        let (conn, mut ldap) = match LdapConnAsync::from_url_with_settings(settings, &parsed_url).await {
            Ok(pair) => pair,
            Err(err) => {
                diagnostics.push(format!("LDAP connection failed: {err}"));
                return Ok(DirectoryConnectionReport {
                    reachable: false,
                    bind_ok: false,
                    tls_active,
                    server_banner: None,
                    sample_user_count: 0,
                    sample_group_count: 0,
                    latency_ms: started.elapsed().as_millis() as u64,
                    diagnostics,
                });
            }
        };
        ldap3::drive!(conn);

        let server_banner = self.read_root_dse_banner(&mut ldap, timeout).await;

        let bind_res = ldap
            .with_timeout(timeout)
            .simple_bind(&cfg.bind_dn, &secrets.bind_password)
            .await;
        let bind_ok = match bind_res {
            Ok(res) if res.rc == 0 => true,
            Ok(res) => {
                diagnostics.push(format!("LDAP service bind rejected: {res}"));
                false
            }
            Err(err) => {
                diagnostics.push(format!("LDAP service bind transport error: {err}"));
                false
            }
        };

        let mut sample_user_count = 0_usize;
        let mut sample_group_count = 0_usize;

        if bind_ok {
            let user_base = effective_user_base(cfg);
            let user_filter = render_user_list_filter(&cfg.user_filter);
            let user_attrs = vec!["dn".to_owned(), cfg.attribute_map.username.clone()];
            match self
                .search_entries(
                    &mut ldap,
                    user_base,
                    Scope::Subtree,
                    &user_filter,
                    &user_attrs,
                    cfg.page_size,
                    timeout,
                    Some(10),
                )
                .await
            {
                Ok((entries, warnings)) => {
                    sample_user_count = entries.len();
                    diagnostics.extend(warnings);
                }
                Err(err) => diagnostics.push(format!("sample user search failed: {err}")),
            }

            let group_base = effective_group_base(cfg);
            let group_filter = render_group_list_filter(&cfg.group_filter);
            let group_attrs = vec!["dn".to_owned(), cfg.attribute_map.group_name.clone()];
            match self
                .search_entries(
                    &mut ldap,
                    group_base,
                    Scope::Subtree,
                    &group_filter,
                    &group_attrs,
                    cfg.page_size,
                    timeout,
                    Some(10),
                )
                .await
            {
                Ok((entries, warnings)) => {
                    sample_group_count = entries.len();
                    diagnostics.extend(warnings);
                }
                Err(err) => diagnostics.push(format!("sample group search failed: {err}")),
            }
        }

        let _ = ldap.unbind().await;

        Ok(DirectoryConnectionReport {
            reachable: true,
            bind_ok,
            tls_active,
            server_banner,
            sample_user_count,
            sample_group_count,
            latency_ms: started.elapsed().as_millis() as u64,
            diagnostics,
        })
    }

    /// Authenticates an end-user against LDAP/AD via service-account search + fresh user `simple_bind`.
    ///
    /// Security invariants:
    /// - Rejects empty `username_or_email` or empty `password` immediately (prevents anonymous bind bypass).
    /// - Escapes all user-supplied identifiers per RFC 4515.
    /// - Requires an exact single directory match and rejects disabled accounts.
    /// - Never logs or persists user passwords.
    pub async fn authenticate_user(
        &self,
        cfg: &DirectoryProviderConfig,
        secrets: &DirectorySecrets,
        username_or_email: &str,
        password: &str,
    ) -> SdkResult<Option<DirectoryUser>> {
        if username_or_email.trim().is_empty() || password.is_empty() {
            return Ok(None);
        }

        let validated = cfg.ssrf_policy.validate_ldap_url_with_dns(&cfg.ldap_url).await?;
        let parsed_url =
            Url::parse(&validated.url).map_err(|err| SdkError::InvalidConfig(format!("invalid LDAP URL: {err}")))?;
        let settings = build_ldap_conn_settings(cfg.tls_mode, &cfg.tls)?;
        let timeout = Duration::from_secs(cfg.tls.timeout_secs.clamp(3, 120));

        let (conn, mut ldap) = LdapConnAsync::from_url_with_settings(settings.clone(), &parsed_url)
            .await
            .map_err(|err| SdkError::Directory(format!("failed to connect to LDAP server: {err}")))?;
        ldap3::drive!(conn);

        let bind_res = ldap
            .with_timeout(timeout)
            .simple_bind(&cfg.bind_dn, &secrets.bind_password)
            .await
            .map_err(|err| SdkError::Directory(format!("LDAP service bind error: {err}")))?;
        if bind_res.rc != 0 {
            let _ = ldap.unbind().await;
            return Err(SdkError::AuthFailed(format!("LDAP service bind failed: {bind_res}")));
        }

        let user_base = effective_user_base(cfg);
        let login_filter = render_user_login_filter(&cfg.user_filter, username_or_email, &cfg.attribute_map);
        let user_attrs = build_user_attribute_list(&cfg.attribute_map);

        let search_res = self
            .search_entries(
                &mut ldap,
                user_base,
                Scope::Subtree,
                &login_filter,
                &user_attrs,
                cfg.page_size,
                timeout,
                Some(2),
            )
            .await;

        let (entries, _) = match search_res {
            Ok(res) => res,
            Err(err) => {
                let _ = ldap.unbind().await;
                return Err(err);
            }
        };

        if entries.len() != 1 {
            let _ = ldap.unbind().await;
            return Ok(None);
        }

        let entry = &entries[0];
        let mut user = map_search_entry_to_user(entry, cfg);
        if user.is_disabled {
            let _ = ldap.unbind().await;
            return Ok(None);
        }

        let user_dn = entry.dn.clone();

        // Resolve nested group memberships while the service connection is open.
        let resolved_groups = self
            .resolve_single_user_groups(&mut ldap, cfg, &user, timeout)
            .await
            .unwrap_or_else(|_| user.groups.clone());
        user.groups = resolved_groups;

        let _ = ldap.unbind().await;

        // Open a fresh connection to verify the user's password via simple_bind.
        let (user_conn, mut user_ldap) = LdapConnAsync::from_url_with_settings(settings, &parsed_url)
            .await
            .map_err(|err| SdkError::Directory(format!("failed to connect for user bind: {err}")))?;
        ldap3::drive!(user_conn);

        let user_bind = user_ldap.with_timeout(timeout).simple_bind(&user_dn, password).await;
        let _ = user_ldap.unbind().await;

        match user_bind {
            Ok(res) if res.rc == 0 => Ok(Some(user)),
            Ok(res) if is_credential_rejection_rc(res.rc) => Ok(None),
            Ok(res) => Err(SdkError::Directory(format!(
                "unexpected LDAP user bind response: {res}"
            ))),
            Err(err) => Err(SdkError::Directory(format!("LDAP user bind transport error: {err}"))),
        }
    }

    /// Reads all directory users and groups using RFC 2696 paged search (with unpaged fallback)
    /// and resolves nested group memberships with a visited-DN cycle guard.
    pub async fn list_users_and_groups(
        &self,
        cfg: &DirectoryProviderConfig,
        secrets: &DirectorySecrets,
    ) -> SdkResult<DirectorySnapshot> {
        let validated = cfg.ssrf_policy.validate_ldap_url_with_dns(&cfg.ldap_url).await?;
        let parsed_url =
            Url::parse(&validated.url).map_err(|err| SdkError::InvalidConfig(format!("invalid LDAP URL: {err}")))?;
        let settings = build_ldap_conn_settings(cfg.tls_mode, &cfg.tls)?;
        let timeout = Duration::from_secs(cfg.tls.timeout_secs.clamp(3, 120));

        let (conn, mut ldap) = LdapConnAsync::from_url_with_settings(settings, &parsed_url)
            .await
            .map_err(|err| SdkError::Directory(format!("failed to connect to LDAP server: {err}")))?;
        ldap3::drive!(conn);

        let bind_res = ldap
            .with_timeout(timeout)
            .simple_bind(&cfg.bind_dn, &secrets.bind_password)
            .await
            .map_err(|err| SdkError::Directory(format!("LDAP service bind error: {err}")))?;
        if bind_res.rc != 0 {
            let _ = ldap.unbind().await;
            return Err(SdkError::AuthFailed(format!("LDAP service bind failed: {bind_res}")));
        }

        let mut warnings = Vec::new();

        let user_base = effective_user_base(cfg);
        let user_filter = render_user_list_filter(&cfg.user_filter);
        let user_attrs = build_user_attribute_list(&cfg.attribute_map);
        let (user_entries, user_warnings) = match self
            .search_entries(
                &mut ldap,
                user_base,
                Scope::Subtree,
                &user_filter,
                &user_attrs,
                cfg.page_size,
                timeout,
                None,
            )
            .await
        {
            Ok(res) => res,
            Err(err) => {
                let _ = ldap.unbind().await;
                return Err(err);
            }
        };
        warnings.extend(user_warnings);

        let mut users: Vec<DirectoryUser> = user_entries
            .iter()
            .map(|entry| map_search_entry_to_user(entry, cfg))
            .collect();

        let group_base = effective_group_base(cfg);
        let group_filter = render_group_list_filter(&cfg.group_filter);
        let group_attrs = build_group_attribute_list(&cfg.attribute_map);
        let raw_groups = match self
            .search_entries(
                &mut ldap,
                group_base,
                Scope::Subtree,
                &group_filter,
                &group_attrs,
                cfg.page_size,
                timeout,
                None,
            )
            .await
        {
            Ok((entries, group_warnings)) => {
                warnings.extend(group_warnings);
                entries
                    .iter()
                    .map(|entry| map_search_entry_to_raw_group(entry, &cfg.attribute_map))
                    .collect::<Vec<_>>()
            }
            Err(err) => {
                warnings.push(format!("group search failed (continuing with user memberOf): {err}"));
                Vec::new()
            }
        };

        let _ = ldap.unbind().await;

        let groups = resolve_nested_memberships(&mut users, &raw_groups);

        Ok(DirectorySnapshot {
            users,
            groups,
            warnings,
        })
    }

    async fn resolve_single_user_groups(
        &self,
        ldap: &mut Ldap,
        cfg: &DirectoryProviderConfig,
        user: &DirectoryUser,
        timeout: Duration,
    ) -> SdkResult<Vec<String>> {
        let group_base = effective_group_base(cfg);
        let group_attrs = build_group_attribute_list(&cfg.attribute_map);

        if cfg.flavor == DirectoryFlavor::ActiveDirectory {
            let in_chain_filter = build_ad_in_chain_group_filter(&cfg.group_filter, &user.external_subject);
            if let Ok((entries, _)) = self
                .search_entries(
                    ldap,
                    group_base,
                    Scope::Subtree,
                    &in_chain_filter,
                    &group_attrs,
                    cfg.page_size,
                    timeout,
                    None,
                )
                .await
                && !entries.is_empty()
            {
                let mut merged = user.groups.clone();
                for entry in entries {
                    if !merged.iter().any(|g| g.eq_ignore_ascii_case(&entry.dn)) {
                        merged.push(entry.dn);
                    }
                }
                return Ok(merged);
            }
        }

        // Portable fallback: read directory groups and compute transitive memberships via BFS.
        let group_filter = render_group_list_filter(&cfg.group_filter);
        let (entries, _) = self
            .search_entries(
                ldap,
                group_base,
                Scope::Subtree,
                &group_filter,
                &group_attrs,
                cfg.page_size,
                timeout,
                None,
            )
            .await?;

        let raw_groups: Vec<RawGroupEntry> = entries
            .iter()
            .map(|entry| map_search_entry_to_raw_group(entry, &cfg.attribute_map))
            .collect();
        let mut single = vec![user.clone()];
        let _ = resolve_nested_memberships(&mut single, &raw_groups);
        Ok(single.into_iter().next().map(|u| u.groups).unwrap_or_default())
    }

    async fn read_root_dse_banner(&self, ldap: &mut Ldap, timeout: Duration) -> Option<String> {
        let res = ldap
            .with_timeout(timeout)
            .search(
                "",
                Scope::Base,
                "(objectClass=*)",
                vec![
                    "vendorName",
                    "vendorVersion",
                    "defaultNamingContext",
                    "supportedLDAPVersion",
                ],
            )
            .await
            .ok()?;
        let (entries, _) = res.success().ok()?;
        let first = entries.into_iter().next()?;
        let parsed = SearchEntry::construct(first);

        let vendor = attr_first(&parsed.attrs, "vendorName").map(str::trim);
        let version = attr_first(&parsed.attrs, "vendorVersion").map(str::trim);
        match (vendor, version) {
            (Some(v), Some(ver)) if !v.is_empty() => Some(format!("{v} {ver}")),
            (Some(v), _) if !v.is_empty() => Some(v.to_owned()),
            _ if attr_first(&parsed.attrs, "defaultNamingContext").is_some() => {
                Some("Active Directory LDAPv3".to_owned())
            }
            _ => Some("LDAPv3".to_owned()),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn search_entries(
        &self,
        ldap: &mut Ldap,
        base: &str,
        scope: Scope,
        filter: &str,
        attrs: &[String],
        page_size: u32,
        timeout: Duration,
        size_limit: Option<i32>,
    ) -> SdkResult<(Vec<SearchEntry>, Vec<String>)> {
        let mut warnings = Vec::new();

        if page_size > 0 && size_limit.is_none() {
            let clamped = page_size.clamp(1, 10_000) as i32;
            let adapters: Vec<Box<dyn Adapter<'_, String, Vec<String>>>> =
                vec![Box::new(EntriesOnly::new()), Box::new(PagedResults::new(clamped))];

            match ldap
                .with_timeout(timeout)
                .streaming_search_with(adapters, base, scope, filter, attrs.to_vec())
                .await
            {
                Ok(mut stream) => {
                    let mut entries = Vec::new();
                    let mut stream_err = None;
                    loop {
                        match stream.next().await {
                            Ok(Some(re)) => entries.push(SearchEntry::construct(re)),
                            Ok(None) => break,
                            Err(err) => {
                                stream_err = Some(err);
                                break;
                            }
                        }
                    }

                    let finish_res = stream.finish().await;
                    if let Some(err) = stream_err {
                        if is_paged_unsupported_error(&err) {
                            warnings.push(format!(
                                "RFC 2696 paged search unsupported ({err}); falling back to unpaged search"
                            ));
                        } else {
                            return Err(SdkError::Directory(format!("LDAP paged search failed: {err}")));
                        }
                    } else if let Err(err) = finish_res.non_error() {
                        if is_paged_unsupported_error(&err) {
                            warnings.push(format!(
                                "RFC 2696 paged search rejected ({err}); falling back to unpaged search"
                            ));
                        } else {
                            return Err(SdkError::Directory(format!("LDAP paged search failed: {err}")));
                        }
                    } else {
                        return Ok((entries, warnings));
                    }
                }
                Err(err) if is_paged_unsupported_error(&err) => {
                    warnings.push(format!(
                        "RFC 2696 paged search unavailable ({err}); falling back to unpaged search"
                    ));
                }
                Err(err) => {
                    return Err(SdkError::Directory(format!("LDAP paged search init failed: {err}")));
                }
            }
        }

        // Unpaged search (bounded sample or RFC 2696 fallback)
        if let Some(limit) = size_limit {
            ldap.with_search_options(SearchOptions::new().sizelimit(limit));
        }
        let result = ldap
            .with_timeout(timeout)
            .search(base, scope, filter, attrs.to_vec())
            .await
            .map_err(|err| SdkError::Directory(format!("LDAP search failed: {err}")))?;

        let raw_entries = if size_limit.is_some() && result.1.rc == 4 {
            // sizeLimitExceeded is expected when sampling with sizelimit
            result.0
        } else {
            let (raw_entries, _res) = result
                .non_error()
                .map_err(|err| SdkError::Directory(format!("LDAP search error: {err}")))?;
            raw_entries
        };

        let entries = raw_entries.into_iter().map(SearchEntry::construct).collect();
        Ok((entries, warnings))
    }
}

/// Evaluates whether a directory user entry represents a disabled/locked account.
///
/// Supports:
/// - Active Directory `userAccountControl` (`0x0002` = `ACCOUNTDISABLE`)
/// - FreeIPA / 389 Directory Server `nsAccountLock == "true"`
pub fn is_account_disabled(_flavor: DirectoryFlavor, attrs: &HashMap<String, Vec<String>>) -> bool {
    if let Some(uac_raw) = attr_first(attrs, "userAccountControl")
        && let Ok(uac) = uac_raw.trim().parse::<u64>()
        && (uac & 0x0002) != 0
    {
        return true;
    }

    if let Some(lock_raw) = attr_first(attrs, "nsAccountLock")
        && lock_raw.trim().eq_ignore_ascii_case("true")
    {
        return true;
    }

    false
}

/// Maps a raw `ldap3::SearchEntry` into a normalized [`DirectoryUser`] using `cfg.attribute_map`.
pub fn map_search_entry_to_user(entry: &SearchEntry, cfg: &DirectoryProviderConfig) -> DirectoryUser {
    let map = &cfg.attribute_map;

    let username = attr_first_any(
        &entry.attrs,
        &[
            map.username.as_str(),
            "uid",
            "sAMAccountName",
            "userPrincipalName",
            "cn",
        ],
    )
    .unwrap_or("")
    .trim()
    .to_owned();

    let email = attr_first_any(&entry.attrs, &[map.email.as_str(), "mail"])
        .unwrap_or("")
        .trim()
        .to_owned();

    let display_name = attr_first_any(&entry.attrs, &[map.display_name.as_str(), "displayName", "cn"])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(if !username.is_empty() {
            username.as_str()
        } else {
            entry.dn.as_str()
        })
        .to_owned();

    let job_title = map
        .job_title
        .as_deref()
        .and_then(|k| attr_first_any(&entry.attrs, &[k, "title"]))
        .or_else(|| attr_first(&entry.attrs, "title"))
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    let department = map
        .department
        .as_deref()
        .and_then(|k| attr_first_any(&entry.attrs, &[k, "department", "ou", "departmentNumber"]))
        .or_else(|| attr_first_any(&entry.attrs, &["department", "ou", "departmentNumber"]))
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    let avatar_bytes = map
        .avatar
        .as_deref()
        .and_then(|k| bin_attr_first_any(entry, &[k, "jpegPhoto", "thumbnailPhoto"]))
        .or_else(|| bin_attr_first_any(entry, &["jpegPhoto", "thumbnailPhoto"]));

    let is_disabled = is_account_disabled(cfg.flavor, &entry.attrs);
    let groups = dedup_case_insensitive(attr_all(&entry.attrs, "memberOf"));

    let mut raw_map = serde_json::Map::new();
    raw_map.insert("dn".to_owned(), serde_json::Value::String(entry.dn.clone()));
    for (k, vals) in &entry.attrs {
        if is_sensitive_ldap_attribute(k) {
            continue;
        }
        let json_val = if vals.len() == 1 {
            serde_json::Value::String(vals[0].clone())
        } else {
            serde_json::Value::Array(vals.iter().cloned().map(serde_json::Value::String).collect())
        };
        raw_map.insert(k.clone(), json_val);
    }

    DirectoryUser {
        external_subject: entry.dn.trim().to_owned(),
        username,
        email,
        display_name,
        job_title,
        department,
        avatar_bytes,
        is_disabled,
        groups,
        raw_attributes: serde_json::Value::Object(raw_map),
    }
}

/// Maps a raw `ldap3::SearchEntry` into a [`RawGroupEntry`].
pub fn map_search_entry_to_raw_group(entry: &SearchEntry, attr_map: &DirectoryAttributeMap) -> RawGroupEntry {
    let name = attr_first_any(&entry.attrs, &[attr_map.group_name.as_str(), "cn", "name"])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(entry.dn.as_str())
        .to_owned();

    let mut member_dns = Vec::new();
    for attr_name in [attr_map.group_member.as_str(), "member", "uniqueMember"] {
        if attr_name.eq_ignore_ascii_case("memberUid") {
            continue;
        }
        member_dns.extend(attr_all(&entry.attrs, attr_name));
    }
    member_dns = dedup_case_insensitive(member_dns);

    let mut member_uids = attr_all(&entry.attrs, "memberUid");
    if attr_map.group_member.eq_ignore_ascii_case("memberUid") {
        member_uids.extend(attr_all(&entry.attrs, &attr_map.group_member));
    }
    member_uids = dedup_case_insensitive(member_uids);

    RawGroupEntry {
        dn: entry.dn.trim().to_owned(),
        name,
        member_dns,
        member_uids,
    }
}

/// Resolves direct and nested LDAP group memberships across `member`, `uniqueMember`,
/// `memberUid`, and user `memberOf` attributes using portable BFS with a `HashSet<String>`
/// visited-DN cycle guard.
///
/// Updates each `DirectoryUser.groups` with all direct + transitive group DNs and returns
/// normalized [`DirectoryGroup`] entries with resolved transitive `member_subjects` and
/// `nested_group_subjects`.
pub fn resolve_nested_memberships(users: &mut [DirectoryUser], raw_groups: &[RawGroupEntry]) -> Vec<DirectoryGroup> {
    let mut group_by_dn: HashMap<String, usize> = HashMap::with_capacity(raw_groups.len());
    for (idx, g) in raw_groups.iter().enumerate() {
        group_by_dn.insert(g.dn.to_ascii_lowercase(), idx);
    }

    let mut user_dn_by_username: HashMap<String, String> = HashMap::with_capacity(users.len());
    for u in users.iter() {
        if !u.username.is_empty() {
            user_dn_by_username
                .entry(u.username.to_ascii_lowercase())
                .or_insert_with(|| u.external_subject.clone());
        }
    }

    let mut direct_child_groups: Vec<Vec<usize>> = vec![Vec::new(); raw_groups.len()];
    let mut parent_groups: Vec<Vec<usize>> = vec![Vec::new(); raw_groups.len()];
    let mut direct_leaf_members: Vec<Vec<String>> = vec![Vec::new(); raw_groups.len()];

    for (idx, g) in raw_groups.iter().enumerate() {
        for member_dn in &g.member_dns {
            let trimmed = member_dn.trim();
            if trimmed.is_empty() {
                continue;
            }
            let lower = trimmed.to_ascii_lowercase();
            if let Some(&child_idx) = group_by_dn.get(&lower) {
                if child_idx != idx && !direct_child_groups[idx].contains(&child_idx) {
                    direct_child_groups[idx].push(child_idx);
                    parent_groups[child_idx].push(idx);
                }
            } else {
                direct_leaf_members[idx].push(trimmed.to_owned());
            }
        }

        for uid in &g.member_uids {
            let trimmed = uid.trim();
            if trimmed.is_empty() {
                continue;
            }
            let subject = user_dn_by_username
                .get(&trimmed.to_ascii_lowercase())
                .cloned()
                .unwrap_or_else(|| trimmed.to_owned());
            direct_leaf_members[idx].push(subject);
        }
    }

    // Also include direct user `memberOf` edges in `direct_leaf_members`.
    for user in users.iter() {
        for g_dn in &user.groups {
            if let Some(&g_idx) = group_by_dn.get(&g_dn.to_ascii_lowercase()) {
                direct_leaf_members[g_idx].push(user.external_subject.clone());
            }
        }
    }

    for members in &mut direct_leaf_members {
        *members = dedup_case_insensitive(std::mem::take(members));
    }

    // Downward BFS from each group with visited-DN cycle guard.
    let mut resolved_groups = Vec::with_capacity(raw_groups.len());
    let mut user_extra_groups: HashMap<String, Vec<String>> = HashMap::new();

    for (idx, g) in raw_groups.iter().enumerate() {
        let mut visited_dns: HashSet<String> = HashSet::new();
        let mut queue: VecDeque<usize> = VecDeque::new();
        visited_dns.insert(g.dn.to_ascii_lowercase());
        queue.push_back(idx);

        let mut member_subjects = Vec::new();
        let mut nested_group_subjects = Vec::new();

        while let Some(curr) = queue.pop_front() {
            member_subjects.extend(direct_leaf_members[curr].iter().cloned());

            for &child_idx in &direct_child_groups[curr] {
                let child_dn = &raw_groups[child_idx].dn;
                let child_lower = child_dn.to_ascii_lowercase();
                if visited_dns.insert(child_lower) {
                    nested_group_subjects.push(child_dn.clone());
                    queue.push_back(child_idx);
                }
            }
        }

        member_subjects = dedup_case_insensitive(member_subjects);
        nested_group_subjects = dedup_case_insensitive(nested_group_subjects);

        for subject in &member_subjects {
            user_extra_groups
                .entry(subject.to_ascii_lowercase())
                .or_default()
                .push(g.dn.clone());
        }

        resolved_groups.push(DirectoryGroup {
            external_subject: g.dn.clone(),
            name: g.name.clone(),
            slug_hint: slugify_group_name(&g.name),
            member_subjects,
            nested_group_subjects,
        });
    }

    // Upward BFS from each user's direct `memberOf` groups (handles `memberOf`-only edges)
    // and merge with downward-resolved memberships.
    for user in users.iter_mut() {
        let mut visited_dns: HashSet<String> = HashSet::new();
        let mut queue: VecDeque<usize> = VecDeque::new();
        let mut all_groups = Vec::new();

        for g_dn in &user.groups {
            let lower = g_dn.to_ascii_lowercase();
            if let Some(&g_idx) = group_by_dn.get(&lower) {
                let canonical = raw_groups[g_idx].dn.clone();
                if visited_dns.insert(canonical.to_ascii_lowercase()) {
                    all_groups.push(canonical);
                    queue.push_back(g_idx);
                }
            } else {
                all_groups.push(g_dn.clone());
            }
        }

        while let Some(curr) = queue.pop_front() {
            for &parent_idx in &parent_groups[curr] {
                let parent_dn = &raw_groups[parent_idx].dn;
                if visited_dns.insert(parent_dn.to_ascii_lowercase()) {
                    all_groups.push(parent_dn.clone());
                    queue.push_back(parent_idx);
                }
            }
        }

        if let Some(extra) = user_extra_groups.get(&user.external_subject.to_ascii_lowercase()) {
            all_groups.extend(extra.iter().cloned());
        }
        if !user.username.is_empty()
            && let Some(extra) = user_extra_groups.get(&user.username.to_ascii_lowercase())
        {
            all_groups.extend(extra.iter().cloned());
        }

        user.groups = dedup_case_insensitive(all_groups);
    }

    resolved_groups
}

fn effective_user_base(cfg: &DirectoryProviderConfig) -> &str {
    cfg.user_search_base
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(cfg.base_dn.trim())
}

fn effective_group_base(cfg: &DirectoryProviderConfig) -> &str {
    cfg.group_search_base
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(cfg.base_dn.trim())
}

fn build_user_attribute_list(map: &DirectoryAttributeMap) -> Vec<String> {
    let mut attrs = Vec::new();
    for candidate in [
        map.username.as_str(),
        map.email.as_str(),
        map.display_name.as_str(),
        map.job_title.as_deref().unwrap_or(""),
        map.department.as_deref().unwrap_or(""),
        map.avatar.as_deref().unwrap_or(""),
        "uid",
        "sAMAccountName",
        "userPrincipalName",
        "mail",
        "displayName",
        "cn",
        "title",
        "department",
        "ou",
        "jpegPhoto",
        "thumbnailPhoto",
        "memberOf",
        "userAccountControl",
        "nsAccountLock",
        "entryUUID",
        "ipaUniqueID",
    ] {
        let trimmed = candidate.trim();
        if !trimmed.is_empty() && !attrs.iter().any(|a: &String| a.eq_ignore_ascii_case(trimmed)) {
            attrs.push(trimmed.to_owned());
        }
    }
    attrs
}

fn build_group_attribute_list(map: &DirectoryAttributeMap) -> Vec<String> {
    let mut attrs = Vec::new();
    for candidate in [
        map.group_name.as_str(),
        map.group_member.as_str(),
        "cn",
        "name",
        "member",
        "uniqueMember",
        "memberUid",
        "entryUUID",
        "ipaUniqueID",
    ] {
        let trimmed = candidate.trim();
        if !trimmed.is_empty() && !attrs.iter().any(|a: &String| a.eq_ignore_ascii_case(trimmed)) {
            attrs.push(trimmed.to_owned());
        }
    }
    attrs
}

fn attr_first<'a>(attrs: &'a HashMap<String, Vec<String>>, name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .and_then(|(_, vals)| vals.first().map(String::as_str))
}

fn attr_first_any<'a>(attrs: &'a HashMap<String, Vec<String>>, names: &[&str]) -> Option<&'a str> {
    for name in names {
        if let Some(val) = attr_first(attrs, name).filter(|s| !s.trim().is_empty()) {
            return Some(val);
        }
    }
    None
}

fn attr_all(attrs: &HashMap<String, Vec<String>>, name: &str) -> Vec<String> {
    attrs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, vals)| vals.clone())
        .unwrap_or_default()
}

fn bin_attr_first_any(entry: &SearchEntry, names: &[&str]) -> Option<Vec<u8>> {
    for name in names {
        if let Some(bytes) = entry
            .bin_attrs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .and_then(|(_, vals)| vals.first())
            .filter(|b| !b.is_empty())
        {
            return Some(bytes.clone());
        }
        if let Some(val) = attr_first(&entry.attrs, name).filter(|s| !s.is_empty()) {
            return Some(val.as_bytes().to_vec());
        }
    }
    None
}

fn dedup_case_insensitive(items: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_ascii_lowercase()) {
            out.push(trimmed.to_owned());
        }
    }
    out
}

fn is_sensitive_ldap_attribute(name: &str) -> bool {
    name.eq_ignore_ascii_case("userPassword")
        || name.eq_ignore_ascii_case("unicodePwd")
        || name.eq_ignore_ascii_case("ntPassword")
        || name.eq_ignore_ascii_case("lmPassword")
        || name.eq_ignore_ascii_case("krbPrincipalKey")
}

fn is_credential_rejection_rc(rc: u32) -> bool {
    // 49 = invalidCredentials, 53 = unwillingToPerform (e.g. AD account disabled/expired),
    // 32 = noSuchObject, 48 = inappropriateAuthentication
    matches!(rc, 32 | 48 | 49 | 53)
}

fn is_paged_unsupported_error(err: &LdapError) -> bool {
    match err {
        LdapError::AdapterInit(_) => true,
        LdapError::LdapResult { result } => matches!(result.rc, 2 | 12 | 18 | 53),
        _ => false,
    }
}

fn slugify_group_name(name: &str) -> String {
    let mut slug = String::with_capacity(name.len());
    let mut prev_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    let trimmed = slug.trim_matches('-').to_owned();
    if trimmed.is_empty() {
        "group".to_owned()
    } else {
        trimmed
    }
}
