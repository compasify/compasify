use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use ipnet::IpNet;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::error::{SdkError, SdkResult};

const DEFAULT_BLOCKED_HOSTNAMES: &[&str] = &[
    "localhost",
    "localhost.localdomain",
    "postgres",
    "redis",
    "reverb",
    "app",
    "worker",
    "scheduler",
];

const ALWAYS_BLOCKED_METADATA_HOSTS: &[&str] = &["metadata.google.internal", "metadata", "instance-data"];

/// SSRF validation policy with optional admin-configured allowlist entries.
///
/// Allowlist entries may be:
/// - CIDR blocks (e.g. `"10.20.0.0/16"`, `"fd00::/8"`)
/// - Exact IP addresses (e.g. `"192.168.1.10"`)
/// - Exact hostnames (e.g. `"gitlab.internal"`)
/// - Wildcard domain suffixes (e.g. `"*.corp.example.com"`)
///
/// Cloud metadata targets (`169.254.169.254`, `fd00:ec2::254`, `metadata.google.internal`,
/// `metadata`, `instance-data`) are **always** blocked and cannot be bypassed by allowlists.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SsrfPolicy {
    pub allowlist: Vec<String>,
}

/// URL validated against `SsrfPolicy`, optionally carrying DNS-pinned socket addresses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedTarget {
    pub scheme: String,
    pub host: String,
    pub port: u16,
    pub resolved_addrs: Vec<SocketAddr>,
    pub url: String,
}

impl SsrfPolicy {
    /// Creates an `SsrfPolicy` with the given allowlist entries.
    pub fn new(allowlist: Vec<String>) -> Self {
        Self { allowlist }
    }

    /// Creates a strict `SsrfPolicy` with an empty allowlist.
    pub fn strict() -> Self {
        Self::default()
    }

    /// Synchronously validates an `http://` or `https://` URL (syntax, host, and literal IP checks).
    pub fn validate_http_url(&self, raw: &str) -> SdkResult<ValidatedTarget> {
        self.validate_url_sync(raw, &["http", "https"], |scheme| match scheme {
            "http" => 80,
            "https" => 443,
            _ => 0,
        })
    }

    /// An SSRF-allowed endpoint is not automatically allowed to receive installation credentials.
    pub fn require_approved_http_endpoint(&self, target: &str, approved: Option<&str>) -> SdkResult<()> {
        let denied =
            || SdkError::InvalidConfig("Destination is not approved for this integration credential".to_owned());
        let parse = |raw: &str| {
            let target = self.validate_http_url(raw).map_err(|_| denied())?;
            let url = Url::parse(&target.url).map_err(|_| denied())?;
            if !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
                return Err(denied());
            }
            Ok(url)
        };
        let approved = approved.ok_or_else(denied)?;
        if parse(target)? != parse(approved)? {
            return Err(denied());
        }
        Ok(())
    }

    /// Validates an `http://` or `https://` URL and resolves DNS, checking and pinning all
    /// resolved socket addresses to defeat DNS rebinding.
    pub async fn validate_http_url_with_dns(&self, raw: &str) -> SdkResult<ValidatedTarget> {
        let target = self.validate_http_url(raw)?;
        self.resolve_and_pin(target).await
    }

    /// Synchronously validates an `ldap://` or `ldaps://` URL (syntax, host, and literal IP checks).
    pub fn validate_ldap_url(&self, raw: &str) -> SdkResult<ValidatedTarget> {
        self.validate_url_sync(raw, &["ldap", "ldaps"], |scheme| match scheme {
            "ldap" => 389,
            "ldaps" => 636,
            _ => 0,
        })
    }

    /// Validates an `ldap://` or `ldaps://` URL and resolves DNS, checking and pinning all
    /// resolved socket addresses.
    pub async fn validate_ldap_url_with_dns(&self, raw: &str) -> SdkResult<ValidatedTarget> {
        let target = self.validate_ldap_url(raw)?;
        self.resolve_and_pin(target).await
    }

    fn validate_url_sync(
        &self,
        raw: &str,
        allowed_schemes: &[&str],
        default_port_fn: fn(&str) -> u16,
    ) -> SdkResult<ValidatedTarget> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(SdkError::InvalidConfig("URL cannot be empty".to_owned()));
        }
        if trimmed.chars().any(char::is_control) {
            return Err(SdkError::InvalidConfig(
                "URL contains invalid control characters".to_owned(),
            ));
        }

        let parsed =
            Url::parse(trimmed).map_err(|err| SdkError::InvalidConfig(format!("invalid URL '{trimmed}': {err}")))?;

        let scheme = parsed.scheme().to_ascii_lowercase();
        if !allowed_schemes.contains(&scheme.as_str()) {
            return Err(SdkError::InvalidConfig(format!(
                "URL scheme '{scheme}' is not allowed; expected one of {}",
                allowed_schemes.join(", ")
            )));
        }

        let raw_host = parsed
            .host_str()
            .ok_or_else(|| SdkError::InvalidConfig("URL must include a valid host".to_owned()))?;
        let host = normalize_host(raw_host);
        if host.is_empty() {
            return Err(SdkError::InvalidConfig("URL must include a non-empty host".to_owned()));
        }

        let port = parsed.port().unwrap_or_else(|| default_port_fn(&scheme));
        if port == 0 {
            return Err(SdkError::InvalidConfig("URL port cannot be 0".to_owned()));
        }

        // Unconditional cloud metadata lock (cannot be overridden by any allowlist).
        if is_always_blocked_metadata_host(&host) {
            return Err(SdkError::SsrfBlocked(
                host,
                "cloud metadata endpoints are unconditionally blocked".to_owned(),
            ));
        }

        if let Ok(ip) = host.parse::<IpAddr>() {
            if is_always_blocked_metadata_ip(ip) {
                return Err(SdkError::SsrfBlocked(
                    host,
                    "cloud metadata IP addresses are unconditionally blocked".to_owned(),
                ));
            }
            if is_default_blocked_ip(ip) && !self.is_allowlisted_ip(ip) {
                return Err(SdkError::SsrfBlocked(
                    host,
                    "private, loopback, link-local, or reserved IP is blocked by SSRF policy".to_owned(),
                ));
            }
            return Ok(ValidatedTarget {
                scheme,
                host,
                port,
                resolved_addrs: vec![SocketAddr::new(ip, port)],
                url: parsed.to_string(),
            });
        }

        if is_default_blocked_hostname(&host) && !self.is_allowlisted_host(&host) {
            return Err(SdkError::SsrfBlocked(
                host,
                "internal hostname is blocked by SSRF policy".to_owned(),
            ));
        }

        Ok(ValidatedTarget {
            scheme,
            host,
            port,
            resolved_addrs: Vec::new(),
            url: parsed.to_string(),
        })
    }

    async fn resolve_and_pin(&self, mut target: ValidatedTarget) -> SdkResult<ValidatedTarget> {
        if !target.resolved_addrs.is_empty() {
            return Ok(target);
        }

        let host_allowlisted = self.is_allowlisted_host(&target.host);
        let addrs: Vec<SocketAddr> = tokio::net::lookup_host((target.host.as_str(), target.port))
            .await
            .map_err(|err| {
                SdkError::Transport(format!(
                    "DNS resolution failed for '{}:{}': {err}",
                    target.host, target.port
                ))
            })?
            .collect();

        if addrs.is_empty() {
            return Err(SdkError::Transport(format!(
                "DNS resolution returned no addresses for '{}'",
                target.host
            )));
        }

        for addr in &addrs {
            let ip = addr.ip();
            if is_always_blocked_metadata_ip(ip) {
                return Err(SdkError::SsrfBlocked(
                    target.host.clone(),
                    format!("target resolved to unconditionally blocked metadata IP '{ip}'"),
                ));
            }

            if host_allowlisted {
                if ip.is_unspecified() || ip.is_multicast() {
                    return Err(SdkError::SsrfBlocked(
                        target.host.clone(),
                        format!("target resolved to unusable IP '{ip}'"),
                    ));
                }
            } else if is_default_blocked_ip(ip) && !self.is_allowlisted_ip(ip) {
                return Err(SdkError::SsrfBlocked(
                    target.host.clone(),
                    format!("target resolved to blocked IP '{ip}'"),
                ));
            }
        }

        target.resolved_addrs = addrs;
        Ok(target)
    }

    /// Returns `true` if `host` matches an exact hostname or `*.domain` suffix in `allowlist`.
    pub fn is_allowlisted_host(&self, host: &str) -> bool {
        let normalized_host = normalize_host(host);
        if normalized_host.is_empty() || is_always_blocked_metadata_host(&normalized_host) {
            return false;
        }

        self.allowlist.iter().any(|raw_entry| {
            let entry = normalize_host(raw_entry);
            if entry.is_empty() {
                return false;
            }
            if entry.parse::<IpNet>().is_ok() || entry.parse::<IpAddr>().is_ok() {
                return false;
            }
            if let Some(domain) = entry.strip_prefix("*.") {
                if domain.is_empty() || domain == "*" {
                    return false;
                }
                let suffix = format!(".{domain}");
                return normalized_host.ends_with(&suffix) && normalized_host.len() > suffix.len();
            }
            normalized_host == entry
        })
    }

    /// Returns `true` if `ip` matches an exact IP or CIDR entry in `allowlist`.
    pub fn is_allowlisted_ip(&self, ip: IpAddr) -> bool {
        if is_always_blocked_metadata_ip(ip) {
            return false;
        }
        let mapped_v4 = match ip {
            IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4),
            IpAddr::V4(_) => None,
        };

        self.allowlist.iter().any(|raw_entry| {
            let entry = normalize_host(raw_entry);
            if entry.is_empty() {
                return false;
            }
            if let Ok(net) = entry.parse::<IpNet>() {
                return net.contains(&ip) || mapped_v4.is_some_and(|v4| net.contains(&v4));
            }
            if let Ok(allowed_ip) = entry.parse::<IpAddr>() {
                return allowed_ip == ip || mapped_v4.is_some_and(|v4| allowed_ip == v4);
            }
            false
        })
    }
}

fn normalize_host(raw: &str) -> String {
    let trimmed = raw.trim();
    let unbracketed = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(trimmed);
    unbracketed.trim_end_matches('.').to_ascii_lowercase()
}

/// Returns `true` if `host` is an unconditionally blocked cloud metadata hostname or literal IP.
pub fn is_always_blocked_metadata_host(host: &str) -> bool {
    let normalized = normalize_host(host);
    if ALWAYS_BLOCKED_METADATA_HOSTS.contains(&normalized.as_str()) {
        return true;
    }
    if let Ok(ip) = normalized.parse::<IpAddr>() {
        return is_always_blocked_metadata_ip(ip);
    }
    false
}

/// Returns `true` if `ip` is an unconditionally blocked cloud metadata IP (`169.254.169.254` or
/// `fd00:ec2::254`, including IPv4-mapped IPv6).
pub fn is_always_blocked_metadata_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4 == Ipv4Addr::new(169, 254, 169, 254),
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return mapped == Ipv4Addr::new(169, 254, 169, 254);
            }
            v6 == Ipv6Addr::new(0xfd00, 0x0ec2, 0, 0, 0, 0, 0, 0x0254)
        }
    }
}

fn is_default_blocked_hostname(host: &str) -> bool {
    DEFAULT_BLOCKED_HOSTNAMES.contains(&host)
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
}

/// Returns `true` if `ip` belongs to a loopback, private, link-local, CGNAT, ULA,
/// unspecified, broadcast, multicast, or documentation address range.
pub fn is_default_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_default_blocked_ipv4(v4),
        IpAddr::V6(v6) => is_default_blocked_ipv6(v6),
    }
}

fn is_default_blocked_ipv4(v4: Ipv4Addr) -> bool {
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

fn is_default_blocked_ipv6(v6: Ipv6Addr) -> bool {
    if let Some(mapped) = v6.to_ipv4_mapped() {
        return is_default_blocked_ipv4(mapped);
    }
    let segs = v6.segments();
    v6.is_loopback()
        || v6.is_unspecified()
        || v6.is_multicast()
        || (segs[0] & 0xfe00) == 0xfc00 // ULA fc00::/7
        || (segs[0] & 0xffc0) == 0xfe80 // Link-local fe80::/10
        || (segs[0] == 0x2001 && segs[1] == 0x0db8) // Documentation 2001:db8::/32
}
