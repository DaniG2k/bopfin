//! IPv4/IPv6 CIDR network parsing & matching, RFC 1918 LAN detection, Tailscale CGNAT
//! detection, remote access allow/block policy, and reverse-proxy `X-Forwarded-For`
//! client IP resolution.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::str::FromStr;

/// Errors returned while parsing IP addresses, CIDR subnets, or host specifications.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetworkError {
    /// Input string was empty.
    Empty,
    /// Invalid IPv4 or IPv6 address syntax.
    InvalidAddress(String),
    /// IPv6 prefix-only shorthand without `::` (e.g. `fd23:184f:2029:0100/56`).
    Ipv6PrefixOnly(String),
    /// Invalid CIDR prefix length or non-contiguous dotted subnet mask.
    InvalidPrefix(String),
    /// Invalid hostname or port.
    InvalidHost(String),
}

impl fmt::Display for NetworkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "empty network specification"),
            Self::InvalidAddress(s) => write!(f, "invalid IP address: {s}"),
            Self::Ipv6PrefixOnly(s) => write!(
                f,
                "IPv6 prefix-only notation without '::' is invalid; append '::' before '/': {s}"
            ),
            Self::InvalidPrefix(s) => write!(f, "invalid subnet prefix or mask: {s}"),
            Self::InvalidHost(s) => write!(f, "invalid host specification: {s}"),
        }
    }
}

impl std::error::Error for NetworkError {}

/// An IPv4 or IPv6 CIDR network (`address/prefix_len`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IpNetwork {
    network: IpAddr,
    prefix_len: u8,
}

impl IpNetwork {
    /// Constructs a validated `IpNetwork`, masking host bits to the canonical network address.
    pub fn new(addr: IpAddr, prefix_len: u8) -> Result<Self, NetworkError> {
        match addr {
            IpAddr::V4(v4) => {
                if prefix_len > 32 {
                    return Err(NetworkError::InvalidPrefix(prefix_len.to_string()));
                }
                let masked = mask_v4(v4, prefix_len);
                Ok(Self {
                    network: IpAddr::V4(masked),
                    prefix_len,
                })
            }
            IpAddr::V6(v6) => {
                if prefix_len > 128 {
                    return Err(NetworkError::InvalidPrefix(prefix_len.to_string()));
                }
                let masked = mask_v6(v6, prefix_len);
                Ok(Self {
                    network: IpAddr::V6(masked),
                    prefix_len,
                })
            }
        }
    }

    /// Returns the masked canonical network address.
    #[must_use]
    pub const fn network(&self) -> IpAddr {
        self.network
    }

    /// Returns the CIDR prefix length (`0..=32` for IPv4, `0..=128` for IPv6).
    #[must_use]
    pub const fn prefix_len(&self) -> u8 {
        self.prefix_len
    }

    /// Parses an IP address or CIDR subnet string.
    ///
    /// Supports:
    /// - Bare IPv4 / IPv6 (`192.168.1.2` -> `/32`, `fd23::1` -> `/128`)
    /// - CIDR notation (`192.168.1.0/24`, `fd23:184f:2029:0::/56`)
    /// - IPv4 dotted subnet masks (`192.168.1.2/255.255.255.0` -> `/24`)
    /// - Bracketed IPv6, optional zone IDs, and optional ports
    ///   (`[fe80::7add:12ff:febb:c67b%16]:123`, `fe80::7add:12ff:febb:c67b%16:123`)
    pub fn parse(input: &str) -> Result<Self, NetworkError> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err(NetworkError::Empty);
        }

        if let Some((addr_part, prefix_part)) = trimmed.split_once('/') {
            if prefix_part.contains('/') {
                return Err(NetworkError::InvalidPrefix(trimmed.to_owned()));
            }
            let addr = parse_ip_flexible(addr_part).map_err(|err| {
                if is_ipv6_prefix_only(addr_part) {
                    NetworkError::Ipv6PrefixOnly(trimmed.to_owned())
                } else {
                    err
                }
            })?;
            let prefix_len = parse_prefix_len(addr, prefix_part)?;
            Self::new(addr, prefix_len)
        } else {
            let addr = parse_ip_flexible(trimmed)?;
            let prefix_len = match addr {
                IpAddr::V4(_) => 32,
                IpAddr::V6(_) => 128,
            };
            Self::new(addr, prefix_len)
        }
    }

    /// Returns `true` if `ip` belongs to this CIDR network.
    ///
    /// IPv4-mapped IPv6 addresses (`::ffff:a.b.c.d`) are transparently unmapped when
    /// matched against an IPv4 network.
    #[must_use]
    pub fn contains(&self, ip: IpAddr) -> bool {
        match (self.network, ip) {
            (IpAddr::V4(net), IpAddr::V4(addr)) => mask_v4(addr, self.prefix_len) == net,
            (IpAddr::V4(net), IpAddr::V6(v6)) => v6
                .to_ipv4_mapped()
                .is_some_and(|v4| mask_v4(v4, self.prefix_len) == net),
            (IpAddr::V6(net), IpAddr::V6(addr)) => mask_v6(addr, self.prefix_len) == net,
            (IpAddr::V6(_), IpAddr::V4(_)) => false,
        }
    }
}

impl FromStr for IpNetwork {
    type Err = NetworkError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl fmt::Display for IpNetwork {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.network, self.prefix_len)
    }
}

#[inline]
fn mask_v4(ip: Ipv4Addr, prefix_len: u8) -> Ipv4Addr {
    if prefix_len == 0 {
        return Ipv4Addr::UNSPECIFIED;
    }
    let mask = !0u32 << (32 - prefix_len);
    Ipv4Addr::from(u32::from(ip) & mask)
}

#[inline]
fn mask_v6(ip: Ipv6Addr, prefix_len: u8) -> Ipv6Addr {
    if prefix_len == 0 {
        return Ipv6Addr::UNSPECIFIED;
    }
    let mask = !0u128 << (128 - prefix_len);
    Ipv6Addr::from(u128::from(ip) & mask)
}

/// Detects Jellyfin-style IPv6 prefix-only typos like `fd23:184f:2029:0100` (missing `::`).
fn is_ipv6_prefix_only(addr_part: &str) -> bool {
    let s = addr_part
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']');
    if !s.contains(':') || s.contains("::") {
        return false;
    }
    let groups: Vec<&str> = s.split(':').collect();
    if groups.is_empty() || groups.len() >= 8 {
        return false;
    }
    groups
        .iter()
        .all(|g| !g.is_empty() && g.len() <= 4 && g.chars().all(|c| c.is_ascii_hexdigit()))
}

fn parse_prefix_len(addr: IpAddr, prefix_part: &str) -> Result<u8, NetworkError> {
    let p = prefix_part.trim();
    if p.is_empty() {
        return Err(NetworkError::InvalidPrefix(prefix_part.to_owned()));
    }

    if let Ok(bits) = p.parse::<u8>() {
        let max_bits = match addr {
            IpAddr::V4(_) => 32,
            IpAddr::V6(_) => 128,
        };
        if bits <= max_bits {
            return Ok(bits);
        }
        return Err(NetworkError::InvalidPrefix(prefix_part.to_owned()));
    }

    // Support IPv4 dotted netmasks such as `255.255.255.0`.
    if matches!(addr, IpAddr::V4(_))
        && let Ok(mask_v4) = p.parse::<Ipv4Addr>()
    {
        let raw = u32::from(mask_v4);
        let ones = raw.leading_ones() as u8;
        let expected = if ones == 0 {
            0u32
        } else {
            !0u32 << (32 - ones)
        };
        if raw == expected {
            return Ok(ones);
        }
    }

    Err(NetworkError::InvalidPrefix(prefix_part.to_owned()))
}

/// Parses an IPv4 or IPv6 address, accepting brackets (`[ip]`), optional IPv6 zone IDs
/// (`%16`, `%eth0`), and optional trailing ports (`[ip]:port`, `ip%zone:port`).
fn parse_ip_flexible(input: &str) -> Result<IpAddr, NetworkError> {
    let s = input.trim();
    if s.is_empty() {
        return Err(NetworkError::Empty);
    }

    // Fast path: standard IPv4 or IPv6 literal.
    if let Ok(ip) = s.parse::<IpAddr>() {
        return Ok(ip);
    }

    // Bracketed IPv6, with optional `:port` and optional `%zone`.
    if let Some(rest) = s.strip_prefix('[') {
        let (inside, after) = rest
            .split_once(']')
            .ok_or_else(|| NetworkError::InvalidAddress(s.to_owned()))?;
        if !after.is_empty() {
            let port_str = after
                .strip_prefix(':')
                .ok_or_else(|| NetworkError::InvalidAddress(s.to_owned()))?;
            if port_str.parse::<u16>().is_err() {
                return Err(NetworkError::InvalidAddress(s.to_owned()));
            }
        }
        let addr_only = strip_valid_ipv6_zone(inside)?;
        let v6 = addr_only
            .parse::<Ipv6Addr>()
            .map_err(|_| NetworkError::InvalidAddress(s.to_owned()))?;
        return Ok(IpAddr::V6(v6));
    }

    // Unbracketed IPv6 with `%zone` and optional `:port` (e.g. `fe80::1%16` or `fe80::1%16:123`).
    if let Some((addr_part, zone_and_port)) = s.split_once('%') {
        let zone = match zone_and_port.split_once(':') {
            Some((z, port_str)) => {
                if port_str.parse::<u16>().is_err() {
                    return Err(NetworkError::InvalidAddress(s.to_owned()));
                }
                z
            }
            None => zone_and_port,
        };
        if !is_valid_zone_id(zone) {
            return Err(NetworkError::InvalidAddress(s.to_owned()));
        }
        let v6 = addr_part
            .parse::<Ipv6Addr>()
            .map_err(|_| NetworkError::InvalidAddress(s.to_owned()))?;
        return Ok(IpAddr::V6(v6));
    }

    Err(NetworkError::InvalidAddress(s.to_owned()))
}

fn strip_valid_ipv6_zone(s: &str) -> Result<&str, NetworkError> {
    match s.split_once('%') {
        Some((addr, zone)) => {
            if is_valid_zone_id(zone) {
                Ok(addr)
            } else {
                Err(NetworkError::InvalidAddress(s.to_owned()))
            }
        }
        None => Ok(s),
    }
}

fn is_valid_zone_id(zone: &str) -> bool {
    !zone.is_empty()
        && zone
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Parses a single subnet entry with optional `!` negation polarity.
///
/// Mirrors Jellyfin's `NetworkUtils.TryParseToSubnet(address, out _, isNegated)`.
pub fn parse_subnet_entry(input: &str, expect_negated: bool) -> Result<IpNetwork, NetworkError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(NetworkError::Empty);
    }

    if let Some(rest) = trimmed.strip_prefix('!') {
        if !expect_negated {
            return Err(NetworkError::InvalidAddress(trimmed.to_owned()));
        }
        IpNetwork::parse(rest)
    } else {
        if expect_negated {
            return Err(NetworkError::InvalidAddress(trimmed.to_owned()));
        }
        IpNetwork::parse(trimmed)
    }
}

/// Warning emitted for a malformed entry while parsing a list of subnet definitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubnetParseWarning {
    pub entry: String,
    pub error: NetworkError,
}

/// Parses a list of subnet strings filtering by `!` negation polarity.
///
/// Entries whose polarity does not match `negated` are skipped silently (producing no
/// warnings), mirroring `NetworkUtils.TryParseToSubnets`.
#[must_use]
pub fn parse_subnets_with_polarity(
    entries: &[&str],
    negated: bool,
) -> (Vec<IpNetwork>, Vec<SubnetParseWarning>) {
    let mut parsed = Vec::new();
    let mut warnings = Vec::new();

    for &raw in entries {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let has_bang = trimmed.starts_with('!');
        if has_bang != negated {
            // Off-polarity entry: skip silently.
            continue;
        }
        let body = if has_bang { &trimmed[1..] } else { trimmed };
        match IpNetwork::parse(body) {
            Ok(net) => parsed.push(net),
            Err(error) => warnings.push(SubnetParseWarning {
                entry: trimmed.to_owned(),
                error,
            }),
        }
    }

    (parsed, warnings)
}

/// Collection of included and excluded (`!`-prefixed) CIDR networks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubnetMatcher {
    pub included: Vec<IpNetwork>,
    pub excluded: Vec<IpNetwork>,
}

impl SubnetMatcher {
    /// Parses a list of subnet specs (which may include `!`-prefixed exclusions).
    #[must_use]
    pub fn parse_list(entries: &[&str]) -> (Self, Vec<SubnetParseWarning>) {
        let (included, mut warnings) = parse_subnets_with_polarity(entries, false);
        let (excluded, excl_warnings) = parse_subnets_with_polarity(entries, true);
        warnings.extend(excl_warnings);
        (Self { included, excluded }, warnings)
    }

    /// Parses a comma- or semicolon-delimited string of subnet specs.
    #[must_use]
    pub fn parse_delimited(spec: &str) -> (Self, Vec<SubnetParseWarning>) {
        let entries: Vec<&str> = spec.split([',', ';']).collect();
        Self::parse_list(&entries)
    }

    /// Returns `true` if `ip` matches at least one included subnet and no excluded subnet.
    #[must_use]
    pub fn matches(&self, ip: IpAddr) -> bool {
        if self.excluded.iter().any(|net| net.contains(ip)) {
            return false;
        }
        self.included.iter().any(|net| net.contains(ip))
    }
}

/// Parsed host value returned by [`parse_host`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedHost {
    Network(IpNetwork),
    IpWithPort { ip: IpAddr, port: u16 },
    Hostname { host: String, port: Option<u16> },
}

/// Parses an IP, IP:port, CIDR subnet, IPv4/netmask, or hostname(:port).
///
/// Mirrors Jellyfin's `NetworkUtils.TryParseHost`.
pub fn parse_host(input: &str) -> Result<ParsedHost, NetworkError> {
    let s = input.trim();
    if s.is_empty() {
        return Err(NetworkError::Empty);
    }

    // Check CIDR / IP / bracketed IPv6 / zone+port first.
    if let Ok(net) = IpNetwork::parse(s) {
        return Ok(ParsedHost::Network(net));
    }

    // Check IPv4:port (`127.0.0.1:123`).
    if let Some((addr_part, port_part)) = s.rsplit_once(':')
        && !addr_part.contains(':')
        && let (Ok(v4), Ok(port)) = (addr_part.parse::<Ipv4Addr>(), port_part.parse::<u16>())
    {
        return Ok(ParsedHost::IpWithPort {
            ip: IpAddr::V4(v4),
            port,
        });
    }

    // Reject anything that looks like a malformed IPv6 literal (brackets or >1 colons).
    if s.starts_with('[') || s.ends_with(']') || s.matches(':').count() > 1 {
        return Err(NetworkError::InvalidHost(s.to_owned()));
    }

    // Hostname with optional `:port`.
    let (host, port) = match s.rsplit_once(':') {
        Some((h, p)) => {
            let parsed_port = p
                .parse::<u16>()
                .map_err(|_| NetworkError::InvalidHost(s.to_owned()))?;
            (h, Some(parsed_port))
        }
        None => (s, None),
    };

    if is_valid_hostname(host) {
        Ok(ParsedHost::Hostname {
            host: host.to_owned(),
            port,
        })
    } else {
        Err(NetworkError::InvalidHost(s.to_owned()))
    }
}

fn is_valid_hostname(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 {
        return false;
    }
    let labels: Vec<&str> = host.split('.').collect();
    // Reject all-numeric dotted strings like `256.128.0.0.0.1` (invalid IPv4, not a hostname).
    if labels
        .iter()
        .all(|l| !l.is_empty() && l.chars().all(|c| c.is_ascii_digit()))
    {
        return false;
    }
    labels.iter().all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    })
}

/// Normalizes an HTTP base URL path (e.g. `"Test/"` -> `"/Test"`, `""` -> `""`),
/// mirroring Jellyfin's `NetworkConfiguration.BaseUrl`.
#[must_use]
pub fn normalize_base_url(input: &str) -> String {
    let trimmed = input.trim().trim_matches('/');
    if trimmed.is_empty() {
        String::new()
    } else {
        format!("/{trimmed}")
    }
}

/// Unmaps an IPv4-mapped IPv6 address (`::ffff:a.b.c.d`) into its IPv4 representation.
#[must_use]
pub fn normalize_ip(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(ip, IpAddr::V4),
        IpAddr::V4(_) => ip,
    }
}

/// Returns `true` if `ip` is in an RFC 1918 private IPv4 range:
/// `10.0.0.0/8`, `172.16.0.0/12`, or `192.168.0.0/16` (including IPv4-mapped IPv6).
#[must_use]
pub fn is_rfc1918(ip: IpAddr) -> bool {
    match normalize_ip(ip) {
        IpAddr::V4(v4) => {
            let [a, b, _, _] = v4.octets();
            a == 10 || (a == 172 && (16..=31).contains(&b)) || (a == 192 && b == 168)
        }
        IpAddr::V6(_) => false,
    }
}

/// Returns `true` if `ip` is in the RFC 6598 Shared Address Space / Tailscale CGNAT range
/// `100.64.0.0/10` (`100.64.0.0` ..= `100.127.255.255`).
#[must_use]
pub fn is_tailscale_cgnat(ip: IpAddr) -> bool {
    match normalize_ip(ip) {
        IpAddr::V4(v4) => {
            let [a, b, _, _] = v4.octets();
            a == 100 && (64..=127).contains(&b)
        }
        IpAddr::V6(_) => false,
    }
}

/// Returns `true` if `ip` is in Tailscale's IPv6 ULA prefix `fd7a:115c:a1e0::/48`.
#[must_use]
pub fn is_tailscale_ipv6(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V6(v6) => {
            let segs = v6.segments();
            segs[0] == 0xfd7a && segs[1] == 0x115c && segs[2] == 0xa1e0
        }
        IpAddr::V4(_) => false,
    }
}

/// Returns `true` if `ip` is either in Tailscale CGNAT (`100.64.0.0/10`) or
/// Tailscale's IPv6 ULA range (`fd7a:115c:a1e0::/48`).
#[must_use]
pub fn is_tailscale_ip(ip: IpAddr) -> bool {
    is_tailscale_cgnat(ip) || is_tailscale_ipv6(ip)
}

/// Returns `true` if `ip` is a local/LAN address: loopback (`127.0.0.0/8`, `::1`),
/// RFC 1918 private IPv4, IPv4 link-local (`169.254.0.0/16`), IPv6 ULA (`fc00::/7`),
/// or IPv6 link-local (`fe80::/10`).
#[must_use]
pub fn is_lan_ip(ip: IpAddr) -> bool {
    match normalize_ip(ip) {
        IpAddr::V4(v4) => v4.is_loopback() || is_rfc1918(IpAddr::V4(v4)) || v4.is_link_local(),
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || (v6.segments()[0] & 0xfe00) == 0xfc00 // fc00::/7 ULA
                || (v6.segments()[0] & 0xffc0) == 0xfe80 // fe80::/10 link-local
        }
    }
}

/// Returns `true` if `ip` is a local LAN address or a Tailscale mesh address.
#[must_use]
pub fn is_local_or_tailscale(ip: IpAddr) -> bool {
    is_lan_ip(ip) || is_tailscale_ip(ip)
}

/// Returns `true` if `peer_ip` matches any CIDR network in `trusted_proxies`.
#[must_use]
pub fn is_trusted_proxy(peer_ip: IpAddr, trusted_proxies: &[IpNetwork]) -> bool {
    trusted_proxies.iter().any(|net| net.contains(peer_ip))
}

/// Resolves the effective client IP behind optional reverse proxies.
///
/// Security rules:
/// 1. If `peer_ip` is **not** in `trusted_proxies`, forwarded headers are completely
///    ignored and `peer_ip` is returned (preventing client spoofing).
/// 2. If `peer_ip` **is** trusted and `X-Forwarded-For` is present, entries are walked
///    from **right to left**, stripping trusted proxy hops and returning the first
///    untrusted client IP. If a malformed entry is encountered while walking right-to-left,
///    traversal stops safely and returns the last valid resolved IP (never trusting
///    arbitrary client-supplied left-side entries).
/// 3. If `X-Forwarded-For` is absent/empty and `X-Real-IP` is a valid IP address,
///    `X-Real-IP` is returned.
#[must_use]
pub fn resolve_client_ip(
    peer_ip: IpAddr,
    x_forwarded_for: Option<&str>,
    x_real_ip: Option<&str>,
    trusted_proxies: &[IpNetwork],
) -> IpAddr {
    let peer = normalize_ip(peer_ip);
    if !is_trusted_proxy(peer, trusted_proxies) {
        return peer;
    }

    if let Some(xff) = x_forwarded_for {
        let mut last_valid: Option<IpAddr> = None;
        for raw_hop in xff.split(',').rev() {
            let trimmed = raw_hop.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(hop_ip) = parse_forwarded_ip(trimmed) else {
                // Malformed entry in header: stop walking so spoofed garbage cannot bypass trust.
                return last_valid.unwrap_or(peer);
            };
            let hop_ip = normalize_ip(hop_ip);
            if !is_trusted_proxy(hop_ip, trusted_proxies) {
                return hop_ip;
            }
            last_valid = Some(hop_ip);
        }
        if let Some(ip) = last_valid {
            return ip;
        }
    }

    if let Some(real_ip) = x_real_ip
        && let Ok(parsed) = parse_forwarded_ip(real_ip.trim())
    {
        return normalize_ip(parsed);
    }

    peer
}

fn parse_forwarded_ip(token: &str) -> Result<IpAddr, NetworkError> {
    if let Ok(ip) = parse_ip_flexible(token) {
        return Ok(ip);
    }
    // Also accept `ipv4:port` (e.g. some reverse proxies include ephemeral client port).
    if let Some((addr, port)) = token.rsplit_once(':')
        && !addr.contains(':')
        && port.parse::<u16>().is_ok()
        && let Ok(v4) = addr.parse::<Ipv4Addr>()
    {
        return Ok(IpAddr::V4(v4));
    }
    Err(NetworkError::InvalidAddress(token.to_owned()))
}

/// Decision produced by [`RemoteAccessPolicy::evaluate`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteAccessResult {
    Allow,
    RejectRemoteAccessDisabled,
    RejectNotAllowlisted,
    RejectBlocklisted,
}

/// Remote access IP filter policy mirroring Jellyfin's `NetworkManager.ShouldAllowServerAccess`.
#[derive(Debug, Clone)]
pub struct RemoteAccessPolicy {
    pub enable_remote_access: bool,
    pub is_blocklist: bool,
    pub filter: Vec<IpNetwork>,
}

impl RemoteAccessPolicy {
    /// Evaluates whether `remote_ip` should be allowed to connect.
    ///
    /// Local LAN addresses are always allowed. Non-LAN addresses are evaluated against
    /// `enable_remote_access` and the allowlist/blocklist `filter`.
    #[must_use]
    pub fn evaluate(&self, remote_ip: IpAddr) -> RemoteAccessResult {
        if is_lan_ip(remote_ip) {
            return RemoteAccessResult::Allow;
        }
        if !self.enable_remote_access {
            return RemoteAccessResult::RejectRemoteAccessDisabled;
        }
        if self.filter.is_empty() {
            return RemoteAccessResult::Allow;
        }
        let matched = self.filter.iter().any(|net| net.contains(remote_ip));
        if self.is_blocklist {
            if matched {
                RemoteAccessResult::RejectBlocklisted
            } else {
                RemoteAccessResult::Allow
            }
        } else if matched {
            RemoteAccessResult::Allow
        } else {
            RemoteAccessResult::RejectNotAllowlisted
        }
    }
}
