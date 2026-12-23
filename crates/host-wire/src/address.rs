//! Which of this machine's addresses another device at home can reach (#468).
//!
//! Asking the system where a packet would leave from answers with a VPN's tunnel
//! while one is on, so the interfaces are listed and the choice is made here.

use std::net::{Ipv4Addr, UdpSocket};

use if_addrs::{IfAddr, IfOperStatus};

/// One IPv4 address of the machine, as much of it as the choice reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interface {
    /// The system's name for it: `wlan0` on Linux, `Wi-Fi` on Windows.
    pub name: String,
    pub ip: Ipv4Addr,
    /// How many bits of `ip` name the network.
    pub prefix: u8,
    pub up: bool,
    /// Whether the system calls it point to point, which a tunnel is.
    pub p2p: bool,
}

/// The addresses to offer, the first being the one to carry in a QR code.
/// `routed` is the address the system would leave the machine from.
///
/// Every private address of an interface that is neither a tunnel nor a
/// container's or virtual machine's own network. Where there is none, the routed
/// one: a VPN's address still serves whoever is on the VPN.
pub fn choose(interfaces: &[Interface], routed: Option<Ipv4Addr>) -> Vec<Ipv4Addr> {
    let mut local: Vec<&Interface> = interfaces
        .iter()
        .filter(|interface| at_home(interface))
        .collect();
    // By name after that, never by the order the system lists them in, which
    // would move the QR code between two looks.
    local.sort_by_key(|interface| {
        (
            Some(interface.ip) != routed,
            rank(&interface.name),
            &interface.name,
            interface.ip,
        )
    });
    let mut ips: Vec<Ipv4Addr> = Vec::new();
    for interface in local {
        if !ips.contains(&interface.ip) {
            ips.push(interface.ip);
        }
    }
    if ips.is_empty() {
        ips.extend(routed);
    }
    ips
}

/// What this machine's addresses are now, as [`choose`] orders them.
pub fn lan_addresses() -> Vec<Ipv4Addr> {
    let listed = if_addrs::get_if_addrs()
        .inspect_err(|error| tracing::warn!(%error, "the network interfaces could not be listed"))
        .unwrap_or_default();
    let interfaces: Vec<Interface> = listed
        .into_iter()
        .filter_map(|interface| {
            let IfAddr::V4(v4) = interface.addr else {
                return None;
            };
            Some(Interface {
                name: interface.name,
                ip: v4.ip,
                prefix: v4.prefixlen,
                up: interface.oper_status == IfOperStatus::Up,
                p2p: interface.is_p2p,
            })
        })
        .collect();
    choose(&interfaces, routed())
}

/// The local address a packet to a documentation address would leave from. No
/// packet is sent.
fn routed() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    // TEST-NET-1 (RFC 5737): routed nowhere on purpose, so this only ever asks
    // the routing table a question.
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 80)).ok()?;
    match socket.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}

/// Whether a phone on the same network as this machine could reach it there.
fn at_home(interface: &Interface) -> bool {
    interface.up
        && !interface.p2p
        // A network of one address is a tunnel's, whatever it is called.
        && interface.prefix < 31
        && interface.ip.is_private()
        && !is_virtual(&interface.name)
}

/// Whether the name is a tunnel's, a container's or a virtual machine's. A
/// `vEthernet` of any other name stays: where Hyper-V bridges the network card,
/// it is the one that holds the machine's address.
fn is_virtual(name: &str) -> bool {
    const STARTS: &[&str] = &[
        "tun",
        "tap",
        "wg",
        "ppp",
        "utun",
        "ipsec",
        "zt",
        "docker",
        "br-",
        "veth",
        "virbr",
        "vboxnet",
        "vmnet",
        "lxc",
        "lxd",
        "incusbr",
        "podman",
        "cni",
        "flannel",
        "cali",
        "waydroid",
        "vnet",
        "vethernet (wsl",
        "vethernet (default switch",
        "vethernet (nat",
    ];
    const HOLDS: &[&str] = &[
        "vpn",
        "tailscale",
        "wireguard",
        "zerotier",
        "wintun",
        "nordlynx",
        "mullvad",
        "proton",
        "warp",
        "hamachi",
        "virtualbox",
        "vmware",
    ];
    let name = name.to_ascii_lowercase();
    STARTS.iter().any(|start| name.starts_with(start))
        || HOLDS.iter().any(|part| name.contains(part))
}

/// Which leads where the system names none: Wi-Fi, where the phone is, then
/// cable, then the rest.
fn rank(name: &str) -> u8 {
    let name = name.to_ascii_lowercase();
    if name.starts_with("wl") || name.contains("wi-fi") || name.contains("wireless") {
        0
    } else if name.starts_with("en") || name.starts_with("eth") {
        1
    } else {
        2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(name: &str, ip: &str, prefix: u8) -> Interface {
        Interface {
            name: name.to_owned(),
            ip: ip.parse().expect("an address"),
            prefix,
            up: true,
            p2p: false,
        }
    }

    fn ips(expected: &[&str]) -> Vec<Ipv4Addr> {
        expected
            .iter()
            .map(|ip| ip.parse().expect("an address"))
            .collect()
    }

    fn chosen(interfaces: &[Interface], routed: &str) -> Vec<Ipv4Addr> {
        choose(interfaces, routed.parse().ok())
    }

    #[test]
    fn a_vpn_the_traffic_leaves_by_is_not_offered_beside_wifi() {
        for tunnel in ["tun0", "wg0", "tailscale0", "proton0", "ppp0"] {
            let list = [
                on("lo", "127.0.0.1", 8),
                on(tunnel, "10.8.0.2", 24),
                on("wlan0", "192.168.1.20", 24),
            ];
            assert_eq!(
                chosen(&list, "10.8.0.2"),
                ips(&["192.168.1.20"]),
                "{tunnel}"
            );
        }
        for tunnel in [
            "NordLynx",
            "OpenVPN Wintun",
            "Tailscale",
            "Cloudflare WARP",
            "ZeroTier One [abc]",
            "WireGuard Tunnel",
        ] {
            let list = [on(tunnel, "10.8.0.2", 24), on("Wi-Fi", "192.168.1.20", 24)];
            assert_eq!(
                chosen(&list, "10.8.0.2"),
                ips(&["192.168.1.20"]),
                "{tunnel}"
            );
        }
    }

    #[test]
    fn a_tunnel_of_any_name_is_one_when_its_network_is_itself_alone() {
        let list = [
            on("home", "10.2.0.2", 32),
            on("Ethernet", "192.168.1.20", 24),
        ];
        assert_eq!(chosen(&list, "10.2.0.2"), ips(&["192.168.1.20"]));
    }

    #[test]
    fn a_point_to_point_interface_is_a_tunnel_whatever_it_is_called() {
        let tunnel = Interface {
            p2p: true,
            ..on("office", "10.8.0.2", 24)
        };
        assert_eq!(
            chosen(&[tunnel, on("wlan0", "192.168.1.20", 24)], "10.8.0.2"),
            ips(&["192.168.1.20"])
        );
    }

    #[test]
    fn wifi_and_cable_are_both_offered_the_routed_one_first() {
        let list = [
            on("enp5s0", "192.168.1.30", 24),
            on("wlan0", "10.0.0.20", 24),
        ];
        assert_eq!(
            chosen(&list, "192.168.1.30"),
            ips(&["192.168.1.30", "10.0.0.20"])
        );
    }

    #[test]
    fn with_no_routed_candidate_wifi_leads_whatever_order_they_are_listed_in() {
        let list = [
            on("Ethernet", "192.168.1.30", 24),
            on("Ethernet 2", "192.168.56.1", 24),
            on("Wi-Fi", "192.168.1.20", 24),
        ];
        let mut reversed = list.clone();
        reversed.reverse();
        let expected = ips(&["192.168.1.20", "192.168.1.30", "192.168.56.1"]);

        assert_eq!(chosen(&list, "10.8.0.2"), expected);
        assert_eq!(chosen(&reversed, "10.8.0.2"), expected);
    }

    #[test]
    fn container_and_virtual_machine_networks_are_not_offered() {
        let linux = [
            on("docker0", "172.17.0.1", 16),
            on("br-0f1e2d3c4b5a", "172.18.0.1", 16),
            on("veth12ab", "172.19.0.1", 16),
            on("virbr0", "192.168.122.1", 24),
            on("vmnet8", "192.168.80.1", 24),
            on("vboxnet0", "192.168.56.1", 24),
            on("podman0", "10.88.0.1", 16),
            on("br0", "192.168.1.20", 24),
        ];
        assert_eq!(chosen(&linux, "172.17.0.1"), ips(&["192.168.1.20"]));

        let windows = [
            on("vEthernet (WSL (Hyper-V firewall))", "172.20.0.1", 20),
            on("vEthernet (Default Switch)", "172.21.0.1", 20),
            on("vEthernet (nat)", "172.22.0.1", 20),
            on("VirtualBox Host-Only Network", "192.168.56.1", 24),
            on("VMware Network Adapter VMnet8", "192.168.80.1", 24),
            // Where Hyper-V bridges the card, this is the one on the network.
            on("vEthernet (External Switch)", "192.168.1.20", 24),
        ];
        assert_eq!(chosen(&windows, "192.168.1.20"), ips(&["192.168.1.20"]));
    }

    #[test]
    fn only_a_vpn_leaves_the_address_the_system_names() {
        let list = [on("lo", "127.0.0.1", 8), on("tun0", "10.8.0.2", 24)];

        assert_eq!(chosen(&list, "10.8.0.2"), ips(&["10.8.0.2"]));
        assert_eq!(chosen(&list, "off the network"), ips(&[]));
    }

    #[test]
    fn a_network_that_is_not_private_is_offered_only_where_there_is_no_private_one() {
        let public = on("eth0", "203.0.113.7", 24);
        let link_local = on("eth1", "169.254.3.4", 16);
        let home = on("wlan0", "192.168.1.20", 24);

        assert_eq!(
            chosen(&[public.clone(), link_local, home], "203.0.113.7"),
            ips(&["192.168.1.20"])
        );
        assert_eq!(chosen(&[public], "203.0.113.7"), ips(&["203.0.113.7"]));
    }

    #[test]
    fn an_interface_that_is_down_is_not_offered() {
        let down = Interface {
            up: false,
            ..on("eth0", "192.168.1.30", 24)
        };
        assert_eq!(
            chosen(&[down, on("wlan0", "192.168.1.20", 24)], "192.168.1.20"),
            ips(&["192.168.1.20"])
        );
    }
}
