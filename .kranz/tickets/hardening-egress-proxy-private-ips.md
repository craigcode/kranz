---
title: Block private RFC 1918, CGNAT and IPv6 ULA ranges in the filtering egress proxy
priority: 1
schedule: once
---

## Goal

Prevent the `fs+net` filtering egress proxy from forwarding connections to private, VPN, CGNAT, or non-globally-routable IP ranges unless the operator explicitly allowlisted that exact IP literal.

## Context

Found during the 2026-12-09 audit of `main` at v0.6.0.

In `crates/engine/src/egress_proxy.rs`, `is_resolved_ip_allowed_for_entries()` blocks loopback, unspecified (`0.0.0.0`/`::`), and link-local (`169.254.0.0/16`, `fe80::/10`), and normalizes IPv4-mapped IPv6 (`::ffff:0:0/96`), but still allows:
- RFC 1918 private IPv4 (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`)
- CGNAT / Shared Address Space (`100.64.0.0/10`, covering Tailscale VPNs and cloud metadata endpoints such as `100.100.100.200`)
- IPv6 Unique Local (`fc00::/7`), deprecated site-local (`fec0::/10`), NAT64 (`64:ff9b::/96`), IPv4-compatible IPv6 (`::/96`), benchmarking (`198.18.0.0/15`), and multicast/broadcast (`224.0.0.0/4`, `ff00::/8`, `255.255.255.255`).

Any allowlisted domain (or wildcard entry) whose DNS resolves to an internal/VPN IP is therefore proxied from an `fs+net` session.

## Scoping answers

- Keep the existing explicit-IP escape hatch: if `matching_entries` contains a non-wildcard IP literal equal to `canonical_ip` (or `localhost` for loopback), allow it.
- Otherwise, reject all non-globally-routable IPv4 and IPv6 ranges listed above, including IPv4-mapped IPv6 forms.
- Do not change the proxy wire protocol or event schema.

## Acceptance hints

- Unit tests in `egress_proxy.rs` confirming domain/wildcard allowlist entries are denied when resolving to `10.0.0.1`, `172.16.0.1`, `192.168.1.1`, `100.64.0.1`, `100.100.100.200`, `224.0.0.1`, `fc00::1`, `fd12::1`, `fec0::1`, `64:ff9b::10.0.0.1`, and `::ffff:10.0.0.1`.
- Unit tests confirming public IPs and explicitly allowlisted IP literals continue to pass.
- Anti-vacuity: test filters match only newly added tests.
