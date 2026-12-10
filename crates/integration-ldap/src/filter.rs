use integration_sdk::DirectoryAttributeMap;

/// Escapes an assertion value according to RFC 4515 Section 3 so untrusted user input
/// cannot inject LDAP filter syntax (`\`, `*`, `(`, `)`, NUL).
pub fn escape_ldap_filter_value(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str(r"\5c"),
            '*' => out.push_str(r"\2a"),
            '(' => out.push_str(r"\28"),
            ')' => out.push_str(r"\29"),
            '\0' => out.push_str(r"\00"),
            _ => out.push(ch),
        }
    }
    out
}

/// Renders a user authentication filter from `template` and raw `login` input, applying
/// RFC 4515 escaping to every placeholder substitution.
///
/// Supports both template placeholders (`{login}`, `{username}`, `{email}`) and plain
/// objectClass filters (e.g. `(objectClass=inetOrgPerson)`), automatically wrapping plain
/// filters with `(&<template>(|(<username_attr>=<escaped>)(<email_attr>=<escaped>)))`.
pub fn render_user_login_filter(template: &str, login: &str, attr_map: &DirectoryAttributeMap) -> String {
    let escaped = escape_ldap_filter_value(login.trim());
    let trimmed = template.trim();

    if trimmed.is_empty() {
        return build_default_login_clause(&escaped, attr_map);
    }

    if contains_login_placeholder(trimmed) {
        return trimmed
            .replace("{login}", &escaped)
            .replace("{username}", &escaped)
            .replace("{email}", &escaped);
    }

    let wrapped_base = wrap_filter_clause(trimmed);
    let identity_clause = build_default_login_clause(&escaped, attr_map);
    format!("(&{wrapped_base}{identity_clause})")
}

/// Renders a user enumeration filter suitable for `list_users_and_groups`.
/// If `template` contains `{login}` / `{username}` / `{email}`, replaces placeholders with `*`.
pub fn render_user_list_filter(template: &str) -> String {
    let trimmed = template.trim();
    if trimmed.is_empty() {
        return "(objectClass=inetOrgPerson)".to_owned();
    }
    if contains_login_placeholder(trimmed) {
        return trimmed
            .replace("{login}", "*")
            .replace("{username}", "*")
            .replace("{email}", "*");
    }
    wrap_filter_clause(trimmed)
}

/// Renders a group enumeration filter with a sensible fallback if blank.
pub fn render_group_list_filter(template: &str) -> String {
    let trimmed = template.trim();
    if trimmed.is_empty() {
        "(|(objectClass=groupOfNames)(objectClass=groupOfUniqueNames)(objectClass=posixGroup)(objectClass=group))"
            .to_owned()
    } else {
        wrap_filter_clause(trimmed)
    }
}

/// Builds an Active Directory `LDAP_MATCHING_RULE_IN_CHAIN` (`1.2.840.113556.1.4.1941`)
/// filter matching all groups (direct and transitive) containing `user_dn`.
pub fn build_ad_in_chain_group_filter(group_filter: &str, user_dn: &str) -> String {
    let base = render_group_list_filter(group_filter);
    let escaped_dn = escape_ldap_filter_value(user_dn);
    format!("(&{base}(member:1.2.840.113556.1.4.1941:={escaped_dn}))")
}

fn contains_login_placeholder(template: &str) -> bool {
    template.contains("{login}") || template.contains("{username}") || template.contains("{email}")
}

fn build_default_login_clause(escaped_login: &str, attr_map: &DirectoryAttributeMap) -> String {
    let mut clauses = Vec::new();
    let mut seen = Vec::new();

    for attr in [
        attr_map.username.trim(),
        attr_map.email.trim(),
        "uid",
        "sAMAccountName",
        "mail",
    ] {
        if !attr.is_empty() && !seen.iter().any(|existing: &&str| existing.eq_ignore_ascii_case(attr)) {
            seen.push(attr);
            clauses.push(format!("({attr}={escaped_login})"));
        }
    }

    if clauses.len() == 1 {
        clauses.into_iter().next().unwrap_or_default()
    } else {
        format!("(|{})", clauses.join(""))
    }
}

fn wrap_filter_clause(filter: &str) -> String {
    if filter.starts_with('(') && filter.ends_with(')') {
        filter.to_owned()
    } else {
        format!("({filter})")
    }
}
