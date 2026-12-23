//! Where the Host answers remote clients: the wire server's corner of the shell.
//!
//! The rules live in `host-wire` and the Host; what is here is the facts about
//! this machine — which port is free, which address the LAN knows this machine
//! by, and what to call it in an mDNS announcement. None of it decides anything a
//! client can see beyond the address it publishes.

use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use host_core::Serving;
use host_wire::{lan_addresses, Advertisement, Broadcast, Discovery, Mdns, Server, DEFAULT_PORT};
use tauri::Manager;

use crate::firewall;
use crate::ipc::{self, HostHandle, WireSurface};

/// How often the machine is asked whether its address changed.
const LOOK: Duration = Duration::from_secs(5);

/// Start the wire server, and tell the Host where it answers.
pub fn start(app: &tauri::AppHandle, broadcast: Broadcast) -> Result<Server, std::io::Error> {
    let surface = WireSurface::new(app.clone());

    // The preferred port first, then whatever the operating system offers: a
    // number worth remembering is worth trying to keep, and a Host that cannot
    // have it is not a Host that cannot serve.
    let on = |port| SocketAddr::from((Ipv4Addr::UNSPECIFIED, port));
    let server = match Server::start(surface.clone(), broadcast.clone(), on(DEFAULT_PORT)) {
        Ok(server) => server,
        Err(error) => {
            tracing::warn!(
                %error,
                port = DEFAULT_PORT,
                "the preferred port is taken; letting the operating system choose one",
            );
            Server::start(surface, broadcast, on(0))?
        }
    };

    let mut place = Place::find(lan_addresses(), server.address().port());
    app.state::<HostHandle>().set_serving(place.serving.clone());

    // A router hands out addresses for a while, not for good, and a laptop changes
    // networks: what the window reads out follows, rather than going stale.
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(LOOK);
        if place.look_again(lan_addresses()) {
            let host = app.state::<HostHandle>();
            host.set_serving(place.serving.clone());
            ipc::publish(&app, &[host.snapshot()]);
        }
    });
    Ok(server)
}

/// Where the Host is on the network now: its addresses, and the announcement
/// keeping it discoverable there.
struct Place {
    /// The first choice first; `lan_addresses` says how they are chosen.
    ips: Vec<Ipv4Addr>,
    port: u16,
    /// `None` where mDNS could not be spoken — a machine with no multicast, or a
    /// platform that refused. Manual `host:port` is what the owner uses then, and
    /// it must work first (#31).
    advertisement: Option<Advertisement>,
    /// What the window reads out.
    serving: Serving,
}

impl Place {
    fn find(ips: Vec<Ipv4Addr>, port: u16) -> Self {
        let label = label();
        let announced = ips.iter().map(Ipv4Addr::to_string).collect::<Vec<_>>();
        let advertisement = (!ips.is_empty()).then_some(()).and_then(|()| {
            Mdns.advertise(&label, &announced.join(","), port)
                // Not fatal, and said in the log rather than shown: everything
                // still works by address.
                .inspect_err(|error| {
                    tracing::warn!(%error, "the Host could not announce itself; use host:port");
                })
                .ok()
        });
        let mut addresses = ips.iter().map(|ip| format!("{ip}:{port}"));
        let serving = Serving {
            // No interface to name: the Host still serves, and the address a
            // person reads is the wildcard one to be replaced with whatever
            // their machine is.
            address: addresses
                .next()
                .unwrap_or_else(|| format!("0.0.0.0:{port}")),
            other_addresses: addresses.collect(),
            // Only a name that is announced is one another device can find.
            named_address: advertisement
                .as_ref()
                .map(|_| named_address(&host_wire::host_name(&label), port)),
            firewall_command: (!ips.is_empty())
                .then(|| firewall::command(&ips, port))
                .flatten(),
            on_windows: cfg!(windows),
        };
        tracing::info!(
            address = %serving.address,
            others = serving.other_addresses.len(),
            name = serving.named_address.as_deref(),
            firewall = serving.firewall_command.is_some(),
            "the Host answers remote clients",
        );
        Self {
            ips,
            port,
            advertisement,
            serving,
        }
    }

    /// Whether what the window reads out has changed since.
    fn look_again(&mut self, now: Vec<Ipv4Addr>) -> bool {
        if let Some(ips) = moved(&self.ips, now) {
            // Withdrawn first, or the new announcement finds its name taken.
            self.advertisement = None;
            *self = Self::find(ips, self.port);
            return true;
        }
        let Some(name) = self.advertisement.as_ref().and_then(Advertisement::renamed) else {
            return false;
        };
        tracing::info!(%name, "the Host is announced by another name");
        self.serving.named_address = Some(named_address(&name, self.port));
        true
    }
}

/// The addresses to move to. A machine that is off the network for a moment has
/// none, and keeps the ones it had.
fn moved(held: &[Ipv4Addr], now: Vec<Ipv4Addr>) -> Option<Vec<Ipv4Addr>> {
    (!now.is_empty() && now != held).then_some(now)
}

/// An announced name as a browser takes it: lower case, as it will show it, and
/// without the final dot only DNS writes.
fn named_address(host: &str, port: u16) -> String {
    format!("{}:{port}", host.trim_end_matches('.').to_ascii_lowercase())
}

/// What this Host calls itself on the network: the machine's own name on Windows,
/// and the application's elsewhere. There the machine's `.local` name is already
/// answered for by the system (Avahi, Bonjour), with every address the machine
/// has, a container bridge's among them, and that is not one to send a phone to.
fn label() -> String {
    let raw = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "streamingapp".to_owned());
    label_of(&raw)
}

/// The same, from a name: a DNS-SD instance name is mostly free, but a name that
/// looks like a host name avoids asking every browser to guess — letters, digits
/// and hyphens, with runs of anything else collapsed to one hyphen.
///
/// Pure, so what the Host will call itself is a thing a test can hold.
fn label_of(raw: &str) -> String {
    let mut label = String::with_capacity(raw.len());
    for c in raw.chars() {
        let squashed = if c.is_ascii_alphanumeric() { c } else { '-' };
        if squashed == '-' && label.ends_with('-') {
            continue;
        }
        label.push(squashed);
    }
    let label = label.trim_matches('-');

    if label.is_empty() {
        "streamingapp".to_owned()
    } else {
        label.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_address_is_followed_and_a_lost_one_is_kept() {
        let ips = |last: &[u8]| -> Vec<Ipv4Addr> {
            last.iter()
                .map(|&last| Ipv4Addr::new(192, 168, 1, last))
                .collect()
        };

        assert_eq!(moved(&ips(&[7]), ips(&[8])), Some(ips(&[8])));
        assert_eq!(
            moved(&[], ips(&[8])),
            Some(ips(&[8])),
            "a Host opened before the network"
        );
        assert_eq!(
            moved(&ips(&[7]), ips(&[7, 8])),
            Some(ips(&[7, 8])),
            "a second network joined"
        );
        assert_eq!(moved(&ips(&[7]), ips(&[7])), None);
        assert_eq!(moved(&ips(&[7]), ips(&[])), None);
    }

    #[test]
    fn an_announced_name_is_spelled_as_a_browser_takes_it() {
        assert_eq!(
            named_address("DESKTOP-4K7Q2M.local.", 8090),
            "desktop-4k7q2m.local:8090"
        );
    }

    #[test]
    fn a_machine_name_becomes_a_usable_network_label() {
        assert_eq!(label_of("living-room"), "living-room");
        assert_eq!(label_of("DESKTOP-4K7Q2M"), "DESKTOP-4K7Q2M");
        assert_eq!(
            label_of("Menoti's laptop (work)"),
            "Menoti-s-laptop-work",
            "a name a browser would have to guess at is squashed into one it will not"
        );
        assert_eq!(label_of("  ---  "), "streamingapp");
        assert_eq!(label_of(""), "streamingapp");
    }
}
