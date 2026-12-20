use std::net::IpAddr;

use sable_core_ext::network::{
    IpNetwork, NetworkError, RemoteAccessPolicy, RemoteAccessResult, SubnetMatcher, is_lan_ip,
    is_local_or_tailscale, is_rfc1918, is_tailscale_cgnat, is_tailscale_ip, is_tailscale_ipv6,
    is_trusted_proxy, normalize_base_url, parse_host, parse_subnet_entry,
    parse_subnets_with_polarity, resolve_client_ip,
};

fn ip(s: &str) -> IpAddr {
    s.parse().unwrap()
}

/// Ported from `Jellyfin.Networking.Tests/NetworkParseTests.cs::TryParseValidIPStringsTrue`.
#[test]
fn parse_valid_ip_and_subnet_strings_ported() {
    let valid = [
        "127.0.0.1",
        "127.0.0.1/8",
        "192.168.1.2",
        "192.168.1.2/24",
        "fd23:184f:2029:0:3139:7386:67d7:d517",
        "[fd23:184f:2029:0:3139:7386:67d7:d517]",
        "fe80::7add:12ff:febb:c67b%16",
        "[fe80::7add:12ff:febb:c67b%16]:123",
        "fe80::7add:12ff:febb:c67b%16:123",
        "[fe80::7add:12ff:febb:c67b%16]",
        "fd23:184f:2029:0:3139:7386:67d7:d517/56",
        "192.168.1.2/255.255.255.0",
    ];

    for addr in valid {
        assert!(
            IpNetwork::parse(addr).is_ok(),
            "expected valid subnet/ip for '{addr}'"
        );
        let negated = format!("!{addr}");
        assert!(
            parse_subnet_entry(&negated, true).is_ok(),
            "expected valid negated subnet for '{negated}'"
        );
    }
}

/// Ported from `Jellyfin.Networking.Tests/NetworkParseTests.cs::TryParseInvalidIPStringsFalse`.
#[test]
fn parse_invalid_ip_and_subnet_strings_ported() {
    let invalid = [
        "127.0.0.1#",
        "localhost!",
        "256.128.0.0.0.1",
        "fd23:184f:2029:0:3139:7386:67d7:d517:1231",
        "[fd23:184f:2029:0:3139:7386:67d7:d517:1231]",
        "fd23:184f:2029:0100/56",
        "192.168.1.0/33",
        "fd00::/129",
        "192.168.1.0/255.0.255.0",
    ];

    for addr in invalid {
        assert!(
            IpNetwork::parse(addr).is_err(),
            "expected error for invalid input '{addr}'"
        );
    }
}

/// Ported from `NetworkParseTests.cs::TryParseToSubnets_InvalidEntries_LogsWarnings`
/// and `TryParseToSubnets_PolarityMismatch*`.
#[test]
fn parse_subnets_with_polarity_warnings_and_silent_off_polarity() {
    let values = ["10.0.0.0/8", "fd23:184f:2029:0100/56", "not-an-address"];
    let (nets, warnings) = parse_subnets_with_polarity(&values, false);
    assert_eq!(nets.len(), 1);
    assert_eq!(warnings.len(), 2);
    assert!(matches!(warnings[0].error, NetworkError::Ipv6PrefixOnly(_)));
    assert_eq!(warnings[1].entry, "not-an-address");

    // IPv4 polarity mismatch must NOT emit warnings.
    let v4_mixed = ["127.0.0.0/8", "192.168.178.0/24", "!10.0.0.0/8"];
    let (lan, w1) = parse_subnets_with_polarity(&v4_mixed, false);
    let (excl, w2) = parse_subnets_with_polarity(&v4_mixed, true);
    assert_eq!(lan.len(), 2);
    assert_eq!(excl.len(), 1);
    assert!(w1.is_empty());
    assert!(w2.is_empty());

    // IPv6 polarity mismatch must NOT emit warnings.
    let v6_mixed = ["fd00::/8", "fe80::/10", "!fd12:3456:789a::/48"];
    let (lan6, w3) = parse_subnets_with_polarity(&v6_mixed, false);
    let (excl6, w4) = parse_subnets_with_polarity(&v6_mixed, true);
    assert_eq!(lan6.len(), 2);
    assert_eq!(excl6.len(), 1);
    assert!(w3.is_empty());
    assert!(w4.is_empty());
}

/// Ported from `NetworkParseTests.cs::IPv4SubnetMask*` and `IPv6SubnetMask*`.
#[test]
fn ipv4_and_ipv6_cidr_containment_ported() {
    let v4_matches = [
        ("192.168.5.85/24", "192.168.5.1"),
        ("192.168.5.85/24", "192.168.5.254"),
        ("10.128.240.50/30", "10.128.240.48"),
        ("10.128.240.50/30", "10.128.240.49"),
        ("10.128.240.50/30", "10.128.240.50"),
        ("10.128.240.50/30", "10.128.240.51"),
        ("127.0.0.1/8", "127.0.0.1"),
        ("192.168.5.0/24", "::ffff:192.168.5.42"),
    ];
    for (cidr, addr) in v4_matches {
        assert!(IpNetwork::parse(cidr).unwrap().contains(ip(addr)));
    }

    let v4_non_matches = [
        ("192.168.5.85/24", "192.168.4.254"),
        ("192.168.5.85/24", "191.168.5.254"),
        ("10.128.240.50/30", "10.128.240.47"),
        ("10.128.240.50/30", "10.128.240.52"),
        ("10.128.240.50/30", "10.128.239.50"),
        ("10.128.240.50/30", "10.127.240.51"),
    ];
    for (cidr, addr) in v4_non_matches {
        assert!(!IpNetwork::parse(cidr).unwrap().contains(ip(addr)));
    }

    let v6_matches = [
        (
            "2001:db8:abcd:0012::0/64",
            "2001:0DB8:ABCD:0012:0000:0000:0000:0000",
        ),
        (
            "2001:db8:abcd:0012::0/64",
            "2001:0DB8:ABCD:0012:FFFF:FFFF:FFFF:FFFF",
        ),
        (
            "2001:db8:abcd:0012::0/64",
            "2001:0DB8:ABCD:0012:0001:0000:0000:0000",
        ),
        (
            "2001:db8:abcd:0012::0/64",
            "2001:0DB8:ABCD:0012:FFFF:FFFF:FFFF:FFF0",
        ),
        (
            "2001:db8:abcd:0012::0/128",
            "2001:0DB8:ABCD:0012:0000:0000:0000:0000",
        ),
    ];
    for (cidr, addr) in v6_matches {
        assert!(IpNetwork::parse(cidr).unwrap().contains(ip(addr)));
    }

    let v6_non_matches = [
        (
            "2001:db8:abcd:0012::0/64",
            "2001:0DB8:ABCD:0011:FFFF:FFFF:FFFF:FFFF",
        ),
        (
            "2001:db8:abcd:0012::0/64",
            "2001:0DB8:ABCD:0013:0000:0000:0000:0000",
        ),
        (
            "2001:db8:abcd:0012::0/64",
            "2001:0DB8:ABCD:0013:0001:0000:0000:0000",
        ),
        (
            "2001:db8:abcd:0012::0/64",
            "2001:0DB8:ABCD:0011:FFFF:FFFF:FFFF:FFF0",
        ),
        (
            "2001:db8:abcd:0012::0/128",
            "2001:0DB8:ABCD:0012:0000:0000:0000:0001",
        ),
    ];
    for (cidr, addr) in v6_non_matches {
        assert!(!IpNetwork::parse(cidr).unwrap().contains(ip(addr)));
    }
}

/// Ported from `Jellyfin.Networking.Tests/NetworkManagerTests.cs::InNetwork_*`.
#[test]
fn subnet_matcher_inclusion_and_exclusion_ported() {
    let in_true = [
        ("192.168.2.1/24", "192.168.2.123"),
        ("192.168.2.1/24, !192.168.2.122/32", "192.168.2.123"),
        (
            "fd23:184f:2029:0::/56",
            "fd23:184f:2029:0:3139:7386:67d7:d517",
        ),
        (
            "fd23:184f:2029:0::/56, !fd23:184f:2029:0:3139:7386:67d7:d518/128",
            "fd23:184f:2029:0:3139:7386:67d7:d517",
        ),
    ];
    for (spec, addr) in in_true {
        let (matcher, warnings) = SubnetMatcher::parse_delimited(spec);
        assert!(warnings.is_empty());
        assert!(matcher.matches(ip(addr)), "expected {addr} in '{spec}'");
    }

    let in_false = [
        ("192.168.10.0/24", "192.168.11.1"),
        ("192.168.10.0/24, !192.168.10.60/32", "192.168.10.60"),
        ("192.168.10.0/24", "fd23:184f:2029:0:3139:7386:67d7:d517"),
        (
            "fd23:184f:2029:0::/56",
            "fd24:184f:2029:0:3139:7386:67d7:d517",
        ),
        (
            "fd23:184f:2029:0::/56, !fd23:184f:2029:0:3139:7386:67d7:d500/120",
            "fd23:184f:2029:0:3139:7386:67d7:d517",
        ),
        ("fd23:184f:2029:0::/56", "192.168.10.60"),
        ("2001:abcd:abcd:6b40::0/60", "192.168.10.60"),
    ];
    for (spec, addr) in in_false {
        let (matcher, warnings) = SubnetMatcher::parse_delimited(spec);
        assert!(warnings.is_empty());
        assert!(
            !matcher.matches(ip(addr)),
            "expected {addr} NOT in '{spec}'"
        );
    }
}

/// Ported from `Jellyfin.Networking.Tests/NetworkExtensionsTests.cs`.
#[test]
fn parse_host_ported_cases() {
    let valid = [
        "127.0.0.1",
        "127.0.0.1:123",
        "localhost",
        "localhost:1345",
        "fd23:184f:2029:0:3139:7386:67d7:d517",
        "fd23:184f:2029:0:3139:7386:67d7:d517/56",
        "[fd23:184f:2029:0:3139:7386:67d7:d517]:124",
        "fe80::7add:12ff:febb:c67b%16",
        "[fe80::7add:12ff:febb:c67b%16]:123",
        "fe80::7add:12ff:febb:c67b%16:123",
        "[fe80::7add:12ff:febb:c67b%16]",
        "192.168.1.2/255.255.255.0",
        "192.168.1.2/24",
    ];
    for h in valid {
        assert!(parse_host(h).is_ok(), "expected valid host '{h}'");
    }

    let invalid = [
        "256.128.0.0.0.1",
        "127.0.0.1#",
        "localhost!",
        "fd23:184f:2029:0:3139:7386:67d7:d517:1231",
        "[fd23:184f:2029:0:3139:7386:67d7:d517:1231]",
    ];
    for h in invalid {
        assert!(parse_host(h).is_err(), "expected invalid host '{h}'");
    }
}

/// Ported from `Jellyfin.Networking.Tests/Configuration/NetworkConfigurationTests.cs`.
#[test]
fn normalize_base_url_ported_cases() {
    let cases = [
        ("", ""),
        ("/Test", "/Test"),
        ("Test", "/Test"),
        ("Test/", "/Test"),
        ("/Test/", "/Test"),
        ("/Test/2", "/Test/2"),
        ("Test/2", "/Test/2"),
        ("Test/2/", "/Test/2"),
        ("/Test/2/", "/Test/2"),
    ];
    for (input, expected) in cases {
        assert_eq!(normalize_base_url(input), expected);
    }
}

#[test]
fn rfc1918_lan_and_tailscale_cgnat_detection() {
    // RFC 1918 boundaries
    assert!(is_rfc1918(ip("10.0.0.0")));
    assert!(is_rfc1918(ip("10.255.255.255")));
    assert!(is_rfc1918(ip("172.16.0.0")));
    assert!(is_rfc1918(ip("172.31.255.255")));
    assert!(!is_rfc1918(ip("172.15.255.255")));
    assert!(!is_rfc1918(ip("172.32.0.0")));
    assert!(is_rfc1918(ip("192.168.0.1")));
    assert!(is_rfc1918(ip("::ffff:192.168.1.50")));
    assert!(!is_rfc1918(ip("8.8.8.8")));

    // Tailscale CGNAT 100.64.0.0/10 boundaries (`100.64.0.0` ..= `100.127.255.255`)
    assert!(!is_tailscale_cgnat(ip("100.63.255.255")));
    assert!(is_tailscale_cgnat(ip("100.64.0.0")));
    assert!(is_tailscale_cgnat(ip("100.100.100.100")));
    assert!(is_tailscale_cgnat(ip("100.127.255.255")));
    assert!(!is_tailscale_cgnat(ip("100.128.0.0")));
    assert!(is_tailscale_cgnat(ip("::ffff:100.80.12.34")));

    // Tailscale IPv6 ULA (`fd7a:115c:a1e0::/48`)
    assert!(is_tailscale_ipv6(ip("fd7a:115c:a1e0::1")));
    assert!(!is_tailscale_ipv6(ip("fd7a:115c:a1e1::1")));
    assert!(is_tailscale_ip(ip("100.75.1.2")));
    assert!(is_tailscale_ip(ip("fd7a:115c:a1e0::ab:cd")));

    // LAN & combined local-or-tailscale
    assert!(is_lan_ip(ip("127.0.0.1")));
    assert!(is_lan_ip(ip("::1")));
    assert!(is_lan_ip(ip("169.254.1.2")));
    assert!(is_lan_ip(ip("fd12:3456:789a::1")));
    assert!(is_lan_ip(ip("fe80::1")));
    assert!(!is_lan_ip(ip("100.64.0.1")));
    assert!(is_local_or_tailscale(ip("100.64.0.1")));
    assert!(!is_local_or_tailscale(ip("1.1.1.1")));
}

#[test]
fn reverse_proxy_xff_trust_and_spoofing_protection() {
    let trusted = vec![
        IpNetwork::parse("127.0.0.1/32").unwrap(),
        IpNetwork::parse("::1/128").unwrap(),
        IpNetwork::parse("10.0.0.0/8").unwrap(),
    ];

    assert!(is_trusted_proxy(ip("127.0.0.1"), &trusted));
    assert!(is_trusted_proxy(ip("10.10.0.5"), &trusted));
    assert!(!is_trusted_proxy(ip("203.0.113.9"), &trusted));

    // Untrusted direct client spoofing X-Forwarded-For -> header MUST be ignored.
    assert_eq!(
        resolve_client_ip(
            ip("203.0.113.9"),
            Some("127.0.0.1, 192.168.1.5"),
            Some("127.0.0.1"),
            &trusted
        ),
        ip("203.0.113.9")
    );

    // Trusted proxy forwarding a single real client IP.
    assert_eq!(
        resolve_client_ip(ip("127.0.0.1"), Some("198.51.100.42"), None, &trusted),
        ip("198.51.100.42")
    );

    // Multi-hop chain with spoofed left-hand header:
    // Client sent `X-Forwarded-For: 127.0.0.1` (spoofed), edge proxy appended real client
    // `198.51.100.77`, internal proxy `10.0.0.2` forwarded to backend via `127.0.0.1`.
    // Walking right-to-left skips trusted `10.0.0.2` and stops at `198.51.100.77`!
    assert_eq!(
        resolve_client_ip(
            ip("127.0.0.1"),
            Some("127.0.0.1, 198.51.100.77, 10.0.0.2"),
            None,
            &trusted
        ),
        ip("198.51.100.77")
    );

    // Fallback to X-Real-IP when X-Forwarded-For is absent and peer is trusted.
    assert_eq!(
        resolve_client_ip(ip("10.0.0.5"), None, Some("198.51.100.88"), &trusted),
        ip("198.51.100.88")
    );

    // Malformed XFF entry stops right-to-left walk safely instead of trusting left side.
    assert_eq!(
        resolve_client_ip(
            ip("127.0.0.1"),
            Some("127.0.0.1, not-an-ip, 10.0.0.2"),
            None,
            &trusted
        ),
        ip("10.0.0.2")
    );

    // All-trusted chain returns leftmost valid hop.
    assert_eq!(
        resolve_client_ip(ip("127.0.0.1"), Some("10.1.2.3, 10.4.5.6"), None, &trusted),
        ip("10.1.2.3")
    );

    // IPv6 XFF with bracketed port and trusted IPv6 loopback proxy.
    assert_eq!(
        resolve_client_ip(ip("::1"), Some("[2001:db8::99]:44321, ::1"), None, &trusted),
        ip("2001:db8::99")
    );

    // IPv4:port entry in XFF.
    assert_eq!(
        resolve_client_ip(ip("127.0.0.1"), Some("203.0.113.5:54321"), None, &trusted),
        ip("203.0.113.5")
    );

    // /0 wildcard CIDR matches any address in its address family.
    let any_v4 = IpNetwork::parse("0.0.0.0/0").unwrap();
    let any_v6 = IpNetwork::parse("::/0").unwrap();
    assert!(any_v4.contains(ip("198.51.100.1")));
    assert!(!any_v4.contains(ip("2001:db8::1")));
    assert!(any_v6.contains(ip("2001:db8::1")));
    assert!(!any_v6.contains(ip("198.51.100.1")));
}

/// Ported from `NetworkParseTests.cs::HasRemoteAccess_*`.
#[test]
fn remote_access_allowlist_blocklist_and_disabled_policy_ported() {
    let allowlist = RemoteAccessPolicy {
        enable_remote_access: true,
        is_blocklist: false,
        filter: vec![
            IpNetwork::parse("185.10.10.10").unwrap(),
            IpNetwork::parse("200.200.200.200").unwrap(),
        ],
    };
    assert_eq!(
        allowlist.evaluate(ip("79.2.3.4")),
        RemoteAccessResult::RejectNotAllowlisted
    );
    assert_eq!(
        allowlist.evaluate(ip("185.10.10.10")),
        RemoteAccessResult::Allow
    );

    let disabled = RemoteAccessPolicy {
        enable_remote_access: false,
        is_blocklist: false,
        filter: vec![IpNetwork::parse("185.10.10.10").unwrap()],
    };
    assert_eq!(
        disabled.evaluate(ip("79.2.3.4")),
        RemoteAccessResult::RejectRemoteAccessDisabled
    );
    assert_eq!(
        disabled.evaluate(ip("127.0.0.1")),
        RemoteAccessResult::Allow
    );

    let blocklist = RemoteAccessPolicy {
        enable_remote_access: true,
        is_blocklist: true,
        filter: vec![IpNetwork::parse("185.10.10.10").unwrap()],
    };
    assert_eq!(
        blocklist.evaluate(ip("79.2.3.4")),
        RemoteAccessResult::Allow
    );
    assert_eq!(
        blocklist.evaluate(ip("185.10.10.10")),
        RemoteAccessResult::RejectBlocklisted
    );
}
