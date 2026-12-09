//! Where the server may send a request on an admin's behalf (webhooks).
//!
//! A webhook address is chosen by a workspace admin, so without a check it is a way to make the
//! server call things only it can reach: another service on its host, the cloud metadata
//! address, a router. Two rules:
//!
//! * Addresses that are never a legitimate receiver (unspecified, link-local, which holds the
//!   cloud metadata service, multicast, broadcast) are always refused.
//! * Addresses on private networks (loopback, RFC 1918, unique-local IPv6, carrier-grade NAT)
//!   are refused unless the operator sets `allow_private_webhooks` for a self-hosted setup whose
//!   receiver lives on the same network.
//!
//! The name is resolved here, every address it gives is checked, and the delivery connects to the
//! addresses that were checked ([`reqwest::ClientBuilder::resolve_to_addrs`]), so a name that
//! answers differently the second time cannot move the request somewhere else (DNS rebinding).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

/// Why an address was refused. The message is meant for the admin who typed the address.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// Not an `http://` or `https://` address with a host.
    NotAUrl,
    /// The host resolves to an address the server never calls.
    Forbidden(IpAddr),
    /// The host resolves to a private address and the operator has not allowed those.
    Private(IpAddr),
    /// The name did not resolve to anything.
    Unresolvable,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::NotAUrl => write!(f, "the address must be an http:// or https:// URL"),
            Refused::Forbidden(ip) => {
                write!(
                f,
                "the server never sends requests to {ip} (link-local, multicast and unspecified addresses are refused)"
            )
            }
            Refused::Private(ip) => write!(
                f,
                "{ip} is on a private network; the server's operator must set \
                 allow_private_webhooks = true to let webhooks reach private addresses"
            ),
            Refused::Unresolvable => write!(f, "the host name does not resolve"),
        }
    }
}

/// Where a request may go: the host to connect to and the addresses it was checked against.
#[derive(Debug)]
pub struct Target {
    pub host: String,
    pub addrs: Vec<SocketAddr>,
}

fn v4_never(ip: Ipv4Addr) -> bool {
    ip.is_unspecified() || ip.is_link_local() || ip.is_multicast() || ip.is_broadcast()
}

fn v4_private(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        // 100.64.0.0/10, carrier-grade NAT.
        || (a == 100 && (b & 0xc0) == 64)
        // 192.0.0.0/24, IETF protocol assignments.
        || (a == 192 && b == 0 && c == 0)
}

fn v6_never(ip: Ipv6Addr) -> bool {
    ip.is_unspecified() || ip.is_multicast() || (ip.segments()[0] & 0xffc0) == 0xfe80
}

fn v6_private(ip: Ipv6Addr) -> bool {
    ip.is_loopback() || (ip.segments()[0] & 0xfe00) == 0xfc00
}

/// Judge one address. IPv4 inside IPv6 (`::ffff:a.b.c.d`) is judged as the IPv4 it carries.
pub fn check_ip(ip: IpAddr, allow_private: bool) -> Result<(), Refused> {
    let ip = match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(IpAddr::V6(v6), IpAddr::V4),
        v4 => v4,
    };
    let (never, private) = match ip {
        IpAddr::V4(v4) => (v4_never(v4), v4_private(v4)),
        IpAddr::V6(v6) => (v6_never(v6), v6_private(v6)),
    };
    if never {
        Err(Refused::Forbidden(ip))
    } else if private && !allow_private {
        Err(Refused::Private(ip))
    } else {
        Ok(())
    }
}

/// Resolve `url` and refuse it if any address it gives is not allowed.
pub async fn resolve(url: &str, allow_private: bool) -> Result<Target, Refused> {
    let parsed = reqwest::Url::parse(url).map_err(|_| Refused::NotAUrl)?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(Refused::NotAUrl);
    }
    let host = parsed.host_str().ok_or(Refused::NotAUrl)?.to_owned();
    let port = parsed.port_or_known_default().ok_or(Refused::NotAUrl)?;
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    let addrs: Vec<SocketAddr> = match bare.parse::<IpAddr>() {
        Ok(ip) => vec![SocketAddr::new(ip, port)],
        Err(_) => tokio::net::lookup_host((bare, port))
            .await
            .map_err(|_| Refused::Unresolvable)?
            .collect(),
    };
    if addrs.is_empty() {
        return Err(Refused::Unresolvable);
    }
    for addr in &addrs {
        check_ip(addr.ip(), allow_private)?;
    }
    Ok(Target { host, addrs })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn metadata_and_link_local_are_never_allowed() {
        for s in [
            "169.254.169.254",
            "fe80::1",
            "0.0.0.0",
            "224.0.0.1",
            "ff02::1",
        ] {
            assert!(
                matches!(check_ip(ip(s), true), Err(Refused::Forbidden(_))),
                "{s}"
            );
        }
    }

    #[test]
    fn private_networks_need_the_operator_switch() {
        for s in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.68.110",
            "100.64.0.1",
            "::1",
            "fd12:3456::1",
        ] {
            assert!(
                matches!(check_ip(ip(s), false), Err(Refused::Private(_))),
                "{s}"
            );
            assert!(check_ip(ip(s), true).is_ok(), "{s}");
        }
        for s in ["93.184.216.34", "2606:4700::1111", "172.32.0.1"] {
            assert!(check_ip(ip(s), false).is_ok(), "{s}");
        }
    }

    #[test]
    fn ipv4_hidden_in_ipv6_is_judged_as_ipv4() {
        assert!(matches!(
            check_ip(ip("::ffff:169.254.169.254"), true),
            Err(Refused::Forbidden(_))
        ));
        assert!(matches!(
            check_ip(ip("::ffff:127.0.0.1"), false),
            Err(Refused::Private(_))
        ));
    }

    #[tokio::test]
    async fn names_and_literals_are_checked_after_resolution() {
        assert!(matches!(
            resolve("http://127.0.0.1:7878/hook", false).await,
            Err(Refused::Private(_))
        ));
        assert!(resolve("http://127.0.0.1:7878/hook", true).await.is_ok());
        assert!(matches!(
            resolve("http://localhost/hook", false).await,
            Err(Refused::Private(_))
        ));
        assert!(matches!(
            resolve("http://[::1]:80/", false).await,
            Err(Refused::Private(_))
        ));
        assert!(matches!(
            resolve("http://169.254.169.254/latest/meta-data", true).await,
            Err(Refused::Forbidden(_))
        ));
        assert!(matches!(
            resolve("ftp://example.com/", true).await,
            Err(Refused::NotAUrl)
        ));
        assert!(matches!(
            resolve("not a url", true).await,
            Err(Refused::NotAUrl)
        ));
    }
}
