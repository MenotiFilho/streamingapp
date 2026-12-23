//! Whose page may open the socket (ADR-0017 §2).

use std::net::{Ipv4Addr, Ipv6Addr};

/// Whether an upgrade carrying these headers is taken. `announced` is the
/// Host's `name:port` on the network, asked only for a name.
pub(crate) fn allowed(
    origin: Option<&str>,
    host: Option<&str>,
    announced: impl FnOnce() -> Option<String>,
) -> bool {
    // Only a browser sends one, and a client that is not a browser could have
    // written any.
    let Some(origin) = origin else {
        return true;
    };
    let Some((scheme, authority)) = origin.split_once("://") else {
        return false;
    };
    let default = match scheme.to_ascii_lowercase().as_str() {
        "http" => 80,
        "https" => 443,
        _ => return false,
    };
    let Some(page) = parse(authority, default) else {
        return false;
    };
    if host.and_then(|host| parse(host, default)).as_ref() != Some(&page) {
        return false;
    }
    // Agreeing is not enough: a page that pointed its own name at this address
    // (DNS rebinding) sends the two alike.
    let name = page.0.as_str();
    let address = match name.strip_prefix('[') {
        Some(rest) => rest.trim_end_matches(']').parse::<Ipv6Addr>().is_ok(),
        None => name.parse::<Ipv4Addr>().is_ok(),
    };
    address
        || name == "localhost"
        || announced()
            .and_then(|announced| parse(&announced, default))
            .is_some_and(|(announced, _)| announced == name)
}

/// An authority's host, lower-cased and with its brackets, and its port.
fn parse(authority: &str, default: u16) -> Option<(String, u16)> {
    // Where the port starts: after the bracket that closes a v6 address, whose
    // own colons are not it.
    let end = if authority.starts_with('[') {
        authority.find(']')? + 1
    } else {
        authority.find(':').unwrap_or(authority.len())
    };
    let (host, rest) = authority.split_at(end);
    if host.is_empty() || host.contains(['/', '?', '#', '@']) {
        return None;
    }
    let port = match rest.strip_prefix(':') {
        Some(digits) if digits.bytes().all(|byte| byte.is_ascii_digit()) => digits.parse().ok()?,
        None if rest.is_empty() => default,
        _ => return None,
    };
    Some((host.to_ascii_lowercase(), port))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named() -> Option<String> {
        Some("desktop-4k7q2m.local:8090".to_owned())
    }

    #[test]
    fn the_hosts_own_page_by_address_or_by_name_is_taken() {
        for (origin, host) in [
            ("http://192.168.1.9:8090", "192.168.1.9:8090"),
            ("http://[fe80::1]:8090", "[FE80::1]:8090"),
            ("http://localhost:1420", "localhost:1420"),
            (
                "http://DESKTOP-4K7Q2M.local:8090",
                "desktop-4k7q2m.local:8090",
            ),
            // The default port, written or not.
            ("http://192.168.1.9", "192.168.1.9:80"),
            ("http://192.168.1.9:80", "192.168.1.9"),
            ("https://192.168.1.9", "192.168.1.9:443"),
        ] {
            assert!(allowed(Some(origin), Some(host), named), "{origin} {host}");
        }
    }

    #[test]
    fn a_client_that_sends_no_origin_is_taken() {
        assert!(allowed(None, Some("anything"), || None));
    }

    #[test]
    fn another_page_is_refused() {
        for (origin, host) in [
            // Another site, and the same machine on another port.
            ("http://pages.example", "192.168.1.9:8090"),
            ("http://192.168.1.7", "192.168.1.9"),
            ("http://localhost:3000", "localhost:8090"),
            ("https://192.168.1.9", "192.168.1.9:80"),
            // A name that resolves here without being one of the Host's: DNS
            // rebinding, where both headers agree.
            ("http://pages.example:8090", "pages.example:8090"),
            (
                "http://192.168.1.9.pages.example",
                "192.168.1.9.pages.example",
            ),
        ] {
            assert!(!allowed(Some(origin), Some(host), named), "{origin} {host}");
        }
    }

    #[test]
    fn an_origin_that_cannot_be_read_is_refused() {
        for origin in [
            "null",
            "",
            "192.168.1.9",
            "file://192.168.1.9",
            "http://192.168.1.9/",
            "http://user@192.168.1.9",
            "http://192.168.1.9:+80",
            "http://192.168.1.9:99999",
            "http://[192.168.1.9]",
        ] {
            assert!(
                !allowed(Some(origin), Some("192.168.1.9"), named),
                "{origin}"
            );
        }
        assert!(!allowed(Some("http://192.168.1.9"), None, named));
    }

    #[test]
    fn a_name_is_refused_while_none_is_announced() {
        assert!(!allowed(
            Some("http://streamingapp.local:8090"),
            Some("streamingapp.local:8090"),
            || None
        ));
    }
}
