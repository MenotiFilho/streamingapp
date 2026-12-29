//! Where the Host answers remote clients: the wire server's start-up and its
//! address.
//!
//! The rules live in `host-wire` and the Host; what is here is the facts about
//! the machine — which port is free, which address the LAN knows it by, and what
//! to call it in an mDNS announcement. None of it decides anything a client can
//! see beyond the address it publishes.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use host_core::{
    Action, ActionError, DeviceId, DeviceSummary, DeviceToken, Response, RevisionSink, Serving,
    Snapshot,
};
use host_wire::{lan_addresses, Advertisement, Discovery, Mdns, Server, Surface, DEFAULT_PORT};

use crate::{HostHandle, Shell};

/// How often the machine is asked whether its address changed.
const LOOK: Duration = Duration::from_secs(5);

/// Start the wire server, and tell the Host where it answers. `port_file` is
/// where the port is kept between runs.
pub(crate) fn start(host: &HostHandle, port_file: &Path) -> Result<Server, std::io::Error> {
    let surface = Arc::new(WireSurface(host.clone()));

    // A Host that cannot have the port it wants is not a Host that cannot serve.
    let known = known_ports(port_file);
    let server = bind_first(&ports(&known), |port| {
        let on = SocketAddr::from((Ipv4Addr::UNSPECIFIED, port));
        Server::start(surface.clone(), host.broadcast(), on)
    })?;
    keep(port_file, &known, server.address().port());

    let mut place = Place::find(
        lan_addresses(),
        server.address().port(),
        label(host.device_name()),
        host.shell(),
    );
    host.set_serving(place.serving.clone());

    // A router hands out addresses for a while, not for good, and a laptop changes
    // networks: what the window reads out follows, rather than going stale.
    let host = host.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(LOOK);
        if place.look_again(lan_addresses(), host.shell()) {
            host.set_serving(place.serving.clone());
            host.publish(&[host.snapshot()]);
        }
    });
    Ok(server)
}

/// The Action surface, as the wire server reaches it (#31).
///
/// The same handle the shell's own client uses, and the same `publish`: a remote
/// client is the window's equal, and the only thing this adds is that the
/// Snapshots also go out over the WebSocket.
pub(crate) struct WireSurface(pub(crate) HostHandle);

impl Surface for WireSurface {
    fn dispatch(
        &self,
        action: Action,
        revisions: Arc<dyn RevisionSink>,
    ) -> Result<Response, ActionError> {
        let response = self.0.dispatch_remote(action, Some(revisions))?;
        self.0.publish(&response.snapshots);
        Ok(response)
    }

    fn device(&self, token: &DeviceToken) -> Option<DeviceSummary> {
        self.0.device(token)
    }

    fn device_id(&self, token: &DeviceToken) -> Option<DeviceId> {
        self.0.device_id(token)
    }

    fn snapshot(&self) -> Snapshot {
        self.0.snapshot()
    }

    fn connected(&self, device: &DeviceId) {
        if let Some(snapshot) = self.0.connected(device) {
            self.0.publish(&[snapshot]);
        }
    }

    fn new_pairing_code(&self) {
        if let Some(snapshot) = self.0.new_pairing_code() {
            self.0.publish(&[snapshot]);
        }
    }
}

/// How many ports are kept. More than a few means none of them is steady.
const KEPT_PORTS: usize = 4;

/// The ports to try, in order: the ones of earlier runs, the oldest first, the
/// preferred one, then 0, which is whatever the operating system offers.
///
/// A phone keeps its token for one `address:port`. The oldest is the one most
/// phones know, so a port that was busy for one run is taken again at the next.
fn ports(known: &[u16]) -> Vec<u16> {
    let mut order = known.to_vec();
    if !order.contains(&DEFAULT_PORT) {
        order.push(DEFAULT_PORT);
    }
    order.push(0);
    order
}

/// What `bind` makes of the first of `ports` it takes, or else what it said of
/// the last one.
fn bind_first<T, E: std::fmt::Display>(
    ports: &[u16],
    mut bind: impl FnMut(u16) -> Result<T, E>,
) -> Result<T, E> {
    let (&last, others) = ports.split_last().expect("there is a port to try");
    for &port in others {
        match bind(port) {
            Ok(bound) => return Ok(bound),
            Err(error) => tracing::warn!(%error, port, "the port is taken; trying another"),
        }
    }
    bind(last)
}

/// The ports earlier runs left in `file`, one a line. A line that is not a port
/// a program can have without privileges is left out, and a file that cannot be
/// read holds none.
fn known_ports(file: &Path) -> Vec<u16> {
    let mut known = Vec::new();
    for line in std::fs::read_to_string(file).unwrap_or_default().lines() {
        match line.trim().parse::<u16>() {
            Ok(port) if port >= 1024 && !known.contains(&port) => known.push(port),
            _ => {}
        }
    }
    known.truncate(KEPT_PORTS);
    known
}

/// Write `bound` down after the ports already known, where it is news.
fn keep(file: &Path, known: &[u16], bound: u16) {
    if known.contains(&bound) {
        return;
    }
    // Full, the newest gives way: the older ones have the phones.
    let older = &known[..known.len().min(KEPT_PORTS - 1)];
    let lines: String = older
        .iter()
        .chain([&bound])
        .map(|port| format!("{port}\n"))
        .collect();
    if let Err(error) = std::fs::write(file, lines) {
        tracing::warn!(%error, port = bound, "the port could not be kept for the next run");
    }
}

/// Where the Host is on the network now: its addresses, and the announcement
/// keeping it discoverable there.
struct Place {
    /// The first choice first; `lan_addresses` says how they are chosen.
    ips: Vec<Ipv4Addr>,
    port: u16,
    /// What this Host is announced as.
    label: String,
    /// `None` where mDNS could not be spoken — a machine with no multicast, or a
    /// platform that refused. Manual `host:port` is what the owner uses then, and
    /// it must work first (#31).
    advertisement: Option<Advertisement>,
    /// What the window reads out.
    serving: Serving,
}

impl Place {
    fn find(ips: Vec<Ipv4Addr>, port: u16, label: String, shell: &dyn Shell) -> Self {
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
                .then(|| shell.firewall_command(&ips, port))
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
            label,
            advertisement,
            serving,
        }
    }

    /// Whether what the window reads out has changed since.
    fn look_again(&mut self, now: Vec<Ipv4Addr>, shell: &dyn Shell) -> bool {
        if let Some(ips) = moved(&self.ips, now) {
            // Withdrawn first, or the new announcement finds its name taken.
            self.advertisement = None;
            *self = Self::find(ips, self.port, std::mem::take(&mut self.label), shell);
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

/// What this Host calls itself on the network: the name the shell has for the
/// device, and the application's where it has none.
fn label(device_name: Option<&str>) -> String {
    label_of(device_name.unwrap_or("streamingapp"))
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
    use crate::Parts;
    use host_core::{
        AccountProfile, Clock, FixtureClock, FixturePlayer, InMemorySecretStore, NoPreviewer,
        ProfileId, ProfileRecord, SinceBoot, Store, ACTION_VERSION,
    };
    use host_sqlite::SqliteStore;
    use std::net::TcpListener;
    use std::path::PathBuf;

    /// A file of this test's own, gone when the test is.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let file = format!("streamingapp-{name}-{}", std::process::id());
            let path = std::env::temp_dir().join(file);
            let _ = std::fs::remove_file(&path);
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    /// A TV with two profiles, main open, left this moment.
    fn a_tv(directory: &Path) -> (HostHandle, Arc<FixtureClock>) {
        let profile = |id: char, main| AccountProfile {
            id: ProfileId::parse(&id.to_string().repeat(24)).expect("an id"),
            name: String::new(),
            has_pin: false,
            can_manage_addons: true,
            main,
            picture: None,
        };
        let clock = Arc::new(FixtureClock::new().on_tv());
        let record = ProfileRecord {
            account: Some("a".repeat(24)),
            owner_known: true,
            local_adopted: true,
            list: vec![profile('a', true), profile('b', false)],
            open: Some(profile('a', true).id),
            left_at: match clock.since_boot() {
                SinceBoot::At(moment) => Some(moment),
                _ => None,
            },
            ..ProfileRecord::default()
        };
        SqliteStore::open(directory.join("host.sqlite3"))
            .expect("a store")
            .write_profiles(&record)
            .expect("written");
        let parts = Parts {
            data_dir: directory.to_owned(),
            local_data_dir: directory.to_owned(),
            version: "0.0.0".to_owned(),
            device_name: None,
            secrets: Arc::new(InMemorySecretStore::default()),
            player: Arc::new(FixturePlayer::new()),
            previewer: Arc::new(NoPreviewer),
            torrent_engine: None,
            limits: None,
            modes: Vec::new(),
            clock: clock.clone(),
        };
        (HostHandle::open(parts, Silent).expect("a Host"), clock)
    }

    struct Silent;

    impl Shell for Silent {
        fn show(&self, _snapshot: &Snapshot) {}
    }

    struct Unheard;

    impl RevisionSink for Unheard {
        fn revise(&self, _answer: host_core::Answer) {}
    }

    #[test]
    fn only_what_comes_over_the_wire_keeps_a_tvs_profile_open() {
        let change = || {
            Action::parse(&format!(
                r#"{{"version":{ACTION_VERSION},"action":{{"type":"set_show_cast","show":false}}}}"#
            ))
            .expect("an Action")
        };
        for over_the_wire in [true, false] {
            let directory = tempfile::tempdir().expect("a directory");
            let (host, clock) = a_tv(directory.path());
            clock.tick(29 * 60_000);
            if over_the_wire {
                WireSurface(host.clone())
                    .dispatch(change(), Arc::new(Unheard))
                    .expect("taken");
            } else {
                host.dispatch_asking(change(), None).expect("taken");
            }
            clock.tick(29 * 60_000);

            assert_eq!(host.snapshot().open_profile.is_some(), over_the_wire);
        }
    }

    #[test]
    fn the_known_ports_are_tried_oldest_first_then_the_preferred_one_then_any() {
        for (known, order) in [
            (vec![], vec![8090, 0]),
            (vec![8090], vec![8090, 0]),
            (vec![50123], vec![50123, 8090, 0]),
            (vec![8090, 50123], vec![8090, 50123, 0]),
            (vec![50123, 8090], vec![50123, 8090, 0]),
        ] {
            assert_eq!(ports(&known), order, "known {known:?}");
        }
    }

    #[test]
    fn the_known_ports_are_read_back_and_nonsense_is_left_out() {
        let file = Scratch::new("known-ports");
        assert_eq!(known_ports(&file.0), [0; 0], "no file yet");
        for (held, known) in [
            ("8090\n50123\n", vec![8090, 50123]),
            ("1024\r\n65535", vec![1024, 65535]),
            ("50123\n50123\n", vec![50123]),
            ("\n0\n1023\n65536\n-1\nthe port\n50123", vec![50123]),
            ("2001\n2002\n2003\n2004\n2005", vec![2001, 2002, 2003, 2004]),
        ] {
            std::fs::write(&file.0, held).expect("written");
            assert_eq!(known_ports(&file.0), known, "{held:?}");
        }
    }

    #[test]
    fn a_port_is_written_after_the_older_ones_and_only_when_it_is_news() {
        let file = Scratch::new("written-ports");
        for (bound, known) in [
            (8090, vec![8090]),
            (50123, vec![8090, 50123]),
            (8090, vec![8090, 50123]),
            (50124, vec![8090, 50123, 50124]),
            (50125, vec![8090, 50123, 50124, 50125]),
            (50126, vec![8090, 50123, 50124, 50126]),
        ] {
            keep(&file.0, &known_ports(&file.0), bound);
            assert_eq!(known_ports(&file.0), known, "after {bound}");
        }

        std::fs::remove_file(&file.0).expect("removed");
        keep(&file.0, &[8090], 8090);
        assert!(
            !file.0.exists(),
            "what is already known is not written again"
        );
    }

    #[test]
    fn a_port_busy_for_one_run_is_taken_again_at_the_next() {
        let file = Scratch::new("busy-once");
        let run = |busy: &[u16]| {
            let known = known_ports(&file.0);
            let bound = bind_first(&ports(&known), |port| match port {
                0 => Ok(50123),
                port if busy.contains(&port) => Err("busy"),
                port => Ok(port),
            })
            .expect("a port");
            keep(&file.0, &known, bound);
            bound
        };

        assert_eq!(run(&[]), 8090);
        assert_eq!(run(&[8090]), 50123);
        assert_eq!(run(&[8090]), 50123, "the same second choice every time");
        assert_eq!(
            run(&[]),
            8090,
            "the phones paired first find the Host again"
        );
    }

    #[test]
    fn a_port_that_cannot_be_written_does_not_stop_the_host() {
        keep(&Scratch::new("no-directory").0.join("ports"), &[], 50123);
    }

    #[test]
    fn with_the_preferred_port_taken_a_restart_keeps_the_previous_one() {
        // Ours, or already someone else's: taken either way.
        let _taken = TcpListener::bind((Ipv4Addr::LOCALHOST, DEFAULT_PORT));
        let file = Scratch::new("restart-port");
        let start = || {
            let known = known_ports(&file.0);
            let listener = bind_first(&ports(&known), |port| {
                TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            })
            .expect("a loopback port");
            let bound = listener.local_addr().expect("an address").port();
            keep(&file.0, &known, bound);
            bound
        };

        let first = start();
        assert_ne!(first, DEFAULT_PORT);
        assert_eq!(start(), first);
    }

    #[test]
    fn a_host_that_can_bind_nothing_says_what_the_last_try_said() {
        let bound: Result<(), String> =
            bind_first(&[50123, 8090, 0], |port| Err(format!("{port} refused")));
        assert_eq!(bound, Err("0 refused".to_owned()));
    }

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
    fn a_shell_with_no_name_for_the_device_is_announced_by_the_applications() {
        assert_eq!(label(None), "streamingapp");
        assert_eq!(label(Some("Living room")), "Living-room");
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
