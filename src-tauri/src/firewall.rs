//! The command that lets another device reach the Host through this machine's
//! firewall.
//!
//! Some Linux distributions ship with a firewall that drops everything coming in,
//! and then the remote client's page never opens and nothing on either screen says
//! why. The Host cannot open a port, and should not: that takes the owner's
//! password and is theirs to decide. What it can do is say what to type.
//!
//! Only whether a firewall is *on* can be read without that password, not whether
//! it already lets the Host through, so this is a hint and never a fault.

use std::net::IpAddr;

/// What to type, where a firewall this knows is on. Windows asks by itself the
/// first time a program listens.
#[cfg(target_os = "linux")]
pub fn command(ip: IpAddr, port: u16) -> Option<String> {
    use std::path::Path;

    // In a Flatpak the machine's own `/etc` is under `/run/host`.
    let etc = if Path::new("/.flatpak-info").exists() {
        Path::new("/run/host/etc")
    } else {
        Path::new("/etc")
    };

    let conf = std::fs::read_to_string(etc.join("ufw/ufw.conf")).unwrap_or_default();
    if ufw_is_on(&conf) {
        let routes = std::fs::read_to_string("/proc/net/route").unwrap_or_default();
        return Some(ufw(network_of(&routes, ip).as_deref(), port));
    }
    // A service that starts with the machine is a link here, whose target a
    // Flatpak cannot see: the link alone is the answer.
    etc.join("systemd/system/multi-user.target.wants/firewalld.service")
        .symlink_metadata()
        .is_ok()
        .then(|| firewall_cmd(port))
}

#[cfg(not(target_os = "linux"))]
pub fn command(_ip: IpAddr, _port: u16) -> Option<String> {
    None
}

#[cfg(any(target_os = "linux", test))]
fn ufw_is_on(conf: &str) -> bool {
    conf.lines()
        .any(|line| line.trim().eq_ignore_ascii_case("ENABLED=yes"))
}

/// For the owner's own network alone, where it is known.
#[cfg(any(target_os = "linux", test))]
fn ufw(network: Option<&str>, port: u16) -> String {
    match network {
        Some(network) => {
            format!("sudo ufw allow from {network} to any port {port} proto tcp")
        }
        None => format!("sudo ufw allow {port}/tcp"),
    }
}

#[cfg(any(target_os = "linux", test))]
fn firewall_cmd(port: u16) -> String {
    format!("sudo firewall-cmd --permanent --add-port={port}/tcp && sudo firewall-cmd --reload")
}

/// The network `ip` is on, as `192.168.1.0/24`, read from the kernel's routing
/// table (`/proc/net/route`): the narrowest route that holds it.
#[cfg(any(target_os = "linux", test))]
fn network_of(routes: &str, ip: IpAddr) -> Option<String> {
    let IpAddr::V4(ip) = ip else {
        return None;
    };
    // The table spells an address as the number its bytes are in memory.
    let address = |field: &str| {
        u32::from_str_radix(field, 16)
            .ok()
            .map(|raw| u32::from_be_bytes(raw.to_ne_bytes()))
    };
    routes
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let destination = address(fields.nth(1)?)?;
            let mask = address(fields.nth(5)?)?;
            (mask != 0 && u32::from(ip) & mask == destination).then_some((destination, mask))
        })
        .max_by_key(|(_, mask)| mask.count_ones())
        .map(|(destination, mask)| {
            format!(
                "{}/{}",
                std::net::Ipv4Addr::from(destination),
                mask.count_ones()
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_endian = "little")]
    const ROUTES: &str = "\
Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT
enp5s0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0
docker0\t000011AC\t00000000\t0001\t0\t0\t0\t0000FFFF\t0\t0\t0
enp5s0\t0001A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0
";

    #[cfg(target_endian = "little")]
    #[test]
    fn the_network_is_the_one_the_address_is_on_and_never_the_default_route() {
        let network = |ip: &str| network_of(ROUTES, ip.parse().expect("an address"));

        assert_eq!(network("192.168.1.127").as_deref(), Some("192.168.1.0/24"));
        assert_eq!(network("172.17.0.1").as_deref(), Some("172.17.0.0/16"));
        assert_eq!(network("10.0.0.2"), None);
        assert_eq!(network("::1"), None);
        assert_eq!(
            network_of("", "10.0.0.2".parse().expect("an address")),
            None
        );
    }

    #[test]
    fn ufw_is_asked_to_open_the_port_to_that_network_alone() {
        assert_eq!(
            ufw(Some("192.168.1.0/24"), 8090),
            "sudo ufw allow from 192.168.1.0/24 to any port 8090 proto tcp"
        );
        assert_eq!(ufw(None, 8090), "sudo ufw allow 8090/tcp");
    }

    #[test]
    fn a_firewall_that_is_off_is_not_one_to_open() {
        assert!(ufw_is_on("# comment\nENABLED=yes\nLOGLEVEL=low\n"));
        assert!(!ufw_is_on("ENABLED=no\n"));
        assert!(!ufw_is_on("# ENABLED=yes\n"));
        assert!(!ufw_is_on(""));
    }
}
