use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

pub struct ValidatedUrl {
    pub host: String,
    pub port: u16,
}

pub fn validate_outbound_url(raw: &str) -> Result<ValidatedUrl, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Webhook URL cannot be empty.".to_owned());
    }
    if trimmed.chars().any(char::is_control) {
        return Err("Webhook URL contains invalid control characters.".to_owned());
    }

    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return Err("Webhook URL must use http or https.".to_owned());
    };
    let scheme_lower = scheme.to_ascii_lowercase();
    let default_port = match scheme_lower.as_str() {
        "http" => 80_u16,
        "https" => 443_u16,
        _ => return Err("Webhook URL must use http or https.".to_owned()),
    };

    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() {
        return Err("Webhook URL must include a valid host.".to_owned());
    }
    let host_port = authority.rsplit_once('@').map(|(_, h)| h).unwrap_or(authority);

    let (host_raw, port) = if let Some(after_bracket) = host_port.strip_prefix('[') {
        let Some((ipv6_inner, tail)) = after_bracket.split_once(']') else {
            return Err("Webhook URL has malformed IPv6 host.".to_owned());
        };
        let port = if let Some(port_str) = tail.strip_prefix(':') {
            port_str
                .parse::<u16>()
                .map_err(|_| "Webhook URL has an invalid port.".to_owned())?
        } else if tail.is_empty() {
            default_port
        } else {
            return Err("Webhook URL has a malformed authority.".to_owned());
        };
        (ipv6_inner, port)
    } else if let Some((h, p_str)) = host_port.rsplit_once(':') {
        if h.contains(':') {
            // Unbracketed IPv6 literal? Not valid in URLs, treat carefully
            (host_port, default_port)
        } else if p_str.is_empty() {
            (h, default_port)
        } else {
            let port = p_str
                .parse::<u16>()
                .map_err(|_| "Webhook URL has an invalid port.".to_owned())?;
            (h, port)
        }
    } else {
        (host_port, default_port)
    };

    let host = host_raw.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return Err("Webhook URL must include a valid host.".to_owned());
    }

    if is_blocked_hostname(&host) {
        return Err(format!("Outbound requests to internal host '{host}' are blocked."));
    }

    if let Ok(ip) = host.parse::<IpAddr>()
        && is_blocked_ip(ip)
    {
        return Err(format!(
            "Outbound requests to private or loopback IP '{ip}' are blocked."
        ));
    }

    Ok(ValidatedUrl { host, port })
}

pub async fn validate_outbound_url_for_delivery(raw: &str) -> Result<ValidatedUrl, String> {
    let parsed = validate_outbound_url(raw)?;
    if parsed.host.parse::<IpAddr>().is_ok() {
        return Ok(parsed);
    }

    if let Ok(addrs) = tokio::net::lookup_host((parsed.host.as_str(), parsed.port)).await {
        for addr in addrs {
            if is_blocked_ip(addr.ip()) {
                return Err(format!(
                    "Outbound target '{}' resolves to blocked IP '{}'.",
                    parsed.host,
                    addr.ip()
                ));
            }
        }
    }

    Ok(parsed)
}

pub fn validate_outbound_url_with_allowlist(
    raw: &str,
    allowlist: &[String],
) -> Result<integration_sdk::ValidatedTarget, String> {
    let policy = integration_sdk::SsrfPolicy::new(allowlist.to_vec());
    policy.validate_http_url(raw).map_err(|err| err.to_string())
}

pub async fn validate_outbound_url_for_delivery_with_allowlist(
    raw: &str,
    allowlist: &[String],
) -> Result<integration_sdk::ValidatedTarget, String> {
    let policy = integration_sdk::SsrfPolicy::new(allowlist.to_vec());
    policy
        .validate_http_url_with_dns(raw)
        .await
        .map_err(|err| err.to_string())
}

fn is_blocked_hostname(host: &str) -> bool {
    matches!(
        host,
        "localhost"
            | "localhost.localdomain"
            | "postgres"
            | "redis"
            | "reverb"
            | "app"
            | "worker"
            | "scheduler"
            | "metadata"
            | "metadata.google.internal"
            | "instance-data"
    ) || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
}

pub fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_blocked_ipv4(v4),
        IpAddr::V6(v6) => is_blocked_ipv6(v6),
    }
}

fn is_blocked_ipv4(v4: Ipv4Addr) -> bool {
    let octets = v4.octets();
    v4.is_loopback()
        || v4.is_private()
        || v4.is_link_local()
        || v4.is_unspecified()
        || v4.is_broadcast()
        || v4.is_multicast()
        || v4.is_documentation()
        || (octets[0] == 100 && (octets[1] & 0b1100_0000) == 64)
        || octets[0] == 0
}

fn is_blocked_ipv6(v6: Ipv6Addr) -> bool {
    if let Some(mapped) = v6.to_ipv4_mapped() {
        return is_blocked_ipv4(mapped);
    }
    let segs = v6.segments();
    v6.is_loopback()
        || v6.is_unspecified()
        || v6.is_multicast()
        || (segs[0] & 0xfe00) == 0xfc00
        || (segs[0] & 0xffc0) == 0xfe80
}
