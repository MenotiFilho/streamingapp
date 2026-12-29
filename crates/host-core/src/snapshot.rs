use serde::{Deserialize, Serialize};

use crate::addon::{Addon, AddonId, BehaviorHints, Catalog, Manifest, Resource};
use crate::addon_sync::Notice;
use crate::autoplay::AutoplaySnapshot;
use crate::device::DeviceSummary;
use crate::limits::DeviceLimits;
use crate::mode::ModeSnapshot;
use crate::pairing::PairingCode;
use crate::playback::{Picture, PlaybackSession, PlaybackSnapshot};
use crate::preferences::{
    FeaturedCatalog, Language, Preferences, StreamBuffer, SubtitleColor, SubtitleScale,
    TorrentCache, UpNextPlayback,
};
use crate::profile::ProfileId;
use crate::progress::{ContinueEntry, ResumeEntry};
use crate::secret::SecretBackend;
use crate::state::State;
use crate::title_cache::CachedTitle;
use crate::title_link::{known_aliases, TitleLink};

/// The Host's state as it travels outward: the only shape state leaves in.
///
/// A Snapshot is built by a pure function of the state, and it is chosen so that a
/// credential cannot be represented in it — there is no field a key could occupy,
/// and no free-form map one could be smuggled through. Whatever later tickets add
/// here has to keep that true; `the_snapshot_declares_only_fields_it_can_safely_carry`
/// holds the line.
///
/// The same rule covers a Stream's URL, which is a credential by the same
/// presumption an Addon's manifest URL is: what a Snapshot says about playback
/// is the candidate's own words, never where its bytes are (ADR-0009, ADR-0013).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Snapshot {
    /// Moves forward by one with every Action that changes state, so a client can
    /// tell a newer Snapshot from an older one and ignore the older.
    pub revision: u64,
    /// Moves when this Host saves a Title to the Library or removes one, and
    /// when the account does: what a
    /// client drew of the Library is then read again. No item travels here
    /// (ADR-0029 §2).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub library_revision: u64,
    /// Moves when the Stremio account is signed in or out of: what a client was
    /// answered about it is then stale. Nothing of the account travels here.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub account_revision: u64,
    /// What is playing, where it is, and how the last open went — the one
    /// genuinely shared state the spec names, which is why it is a Snapshot and
    /// not an answer.
    pub playback: PlaybackSnapshot,
    /// The account's profiles as it last listed them: empty signed out. Names
    /// are the one thing that travels with none open (ADR-0063 §2).
    pub profiles: Vec<ProfileSnapshot>,
    /// The Open profile; `null` with none open, and for the local place.
    pub open_profile: Option<ProfileId>,
    /// The Host holds no key of the main profile, which switching needs.
    pub sign_in_again_to_switch: bool,
    pub preferences: PreferencesSnapshot,
    /// Full mode or Receiver mode (ADR-0056 §2); `null` on a Host with no modes.
    pub mode: Option<ModeSnapshot>,
    /// The configured Addons, as what they say they offer and whether each is
    /// enabled. Never where they live: an Addon's manifest URL can carry its
    /// credentials, and a Snapshot reaches every paired client (ADR-0009,
    /// ADR-0044 §1–§2).
    pub addons: Vec<AddonSnapshot>,
    /// The one Catalog the owner has marked as the Host's featured feed, where
    /// there is one: the row a client's Home hero is drawn from, its first items
    /// in the Addon's own order. A preference of the Host's rather than a
    /// client's, so every client draws the same hero — and one that names an
    /// Addon the Host no longer has is cleared in the same change that removes it
    /// (#74, and CONTEXT.md's "Featured catalog").
    pub featured_catalog: Option<FeaturedCatalog>,
    /// Which Metadata source is chosen, which is in effect and which Addons may
    /// be chosen, so that no client repeats the rule (ADR-0054).
    pub metadata_source: MetadataSourceSnapshot,
    /// Where the Host's credentials live, and which it knows it holds — the one
    /// thing about credentials that is not itself one, and is what the interface
    /// shows when it says how exposed they are.
    pub protection: ProtectionSnapshot,
    /// Keeping the Addons in step with the Stremio account (ADR-0060). Never
    /// an address.
    pub addon_sync: AddonSyncSnapshot,
    /// Continue watching: one entry per Title the Host has Watch progress in,
    /// the Title's card — the Video it played last, or that Video's Up next once
    /// it is finished — most recently played first, the row every client draws.
    /// This is the shared state the spec names beside playback, so it travels as
    /// a Snapshot rather than as an answer (#273, #274).
    pub continue_watching: Vec<ContinueEntry>,
    /// The Watch progress itself, one entry per Video: where each Video was
    /// left, which the playback view and the episode lookup still read. It is
    /// not the Continue watching row — that is one card per Title, above.
    pub watch_progress: Vec<ResumeEntry>,
    /// The devices the Host has paired, in the order they paired. Enough to list
    /// them and to name one when revoking; what a device *holds* is not here, and
    /// there is no field in a [`DeviceSummary`] it could occupy (#31).
    pub devices: Vec<DeviceSummary>,
    /// The code the Host is showing, which a client that has not paired redeems
    /// once. It travels in the Snapshot because the window that displays it is a
    /// client of the same Snapshot stream as everything else and has no private
    /// path to it (ADR-0002); it is not a credential, it is what a credential is
    /// minted from, it is single-use, and it rotates the moment it is redeemed.
    pub pairing_code: PairingCode,
    /// Where this Host answers on the network, as `host:port` — a fact about the
    /// machine the Host is running on, like where the picture is drawn, and what
    /// the window reads out so a person knows where to point a browser. Nothing
    /// when the Host has no wire server (a test, or a Host that could not bind).
    pub address: Option<String>,
    /// Where else it answers, as `host:port`, on a machine that is on more than
    /// one local network. `address` is the first choice.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_addresses: Vec<String>,
    /// The same place by the name the Host announces, as `name.local:port`: it
    /// outlives a change of address, where the other device can resolve it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named_address: Option<String>,
    /// The command that lets other devices through this machine's firewall, where
    /// one is running and the Host knows how it is spoken to. The Host never runs
    /// it: opening a port is the owner's to decide.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub firewall_command: Option<String>,
    /// Whether the Host runs on Windows, which a phone cannot know by itself and
    /// which decides what it is told to check when its page does not open.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on_windows: bool,
    /// The version of the running app, as its shell told the Host: a release
    /// numbers itself when it is built, so no client can know it by itself.
    /// Absent where nothing told the Host.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host_version: Option<String>,
}

fn is_zero(count: &u64) -> bool {
    *count == 0
}

/// One Account profile as a client is told of it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProfileSnapshot {
    pub id: ProfileId,
    pub name: String,
    pub has_pin: bool,
    pub can_manage_addons: bool,
    /// An address each client loads for itself; absent, initials are drawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
}

// No name: a Snapshot's Debug output can end up in a log.
impl std::fmt::Debug for ProfileSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProfileSnapshot")
            .field("has_pin", &self.has_pin)
            .finish_non_exhaustive()
    }
}

/// Where a Host answers remote clients, as the shell that bound it found out.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Serving {
    pub address: String,
    pub other_addresses: Vec<String>,
    pub named_address: Option<String>,
    pub firewall_command: Option<String>,
    pub on_windows: bool,
}

/// One configured Addon as a Snapshot carries it: what its manifest says it
/// offers, and whether the owner has it enabled (ADR-0009, ADR-0044 §1–§2).
///
/// Never where its manifest lives: the URL is a credential by presumption and
/// has no field here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddonSnapshot {
    pub id: AddonId,
    pub name: String,
    pub version: String,
    pub resources: Vec<Resource>,
    pub types: Vec<String>,
    pub catalogs: Vec<Catalog>,
    pub id_prefixes: Vec<String>,
    pub behavior_hints: BehaviorHints,
    /// An `http`/`https` address of a picture, for show.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    pub enabled: bool,
}

impl AddonSnapshot {
    pub(crate) fn from_addon(addon: &Addon) -> Self {
        let Manifest {
            id,
            name,
            version,
            resources,
            types,
            catalogs,
            id_prefixes,
            behavior_hints,
            logo: _,
        } = addon.manifest().clone();
        Self {
            id,
            name,
            version,
            resources,
            types,
            catalogs,
            id_prefixes,
            behavior_hints,
            logo: addon.public_logo().map(str::to_owned),
            enabled: addon.is_enabled(),
        }
    }
}

/// The Metadata source (ADR-0054). `None` is TMDB in both `chosen` and
/// `in_effect`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MetadataSourceSnapshot {
    /// The preference, kept while its Addon is absent or disabled.
    pub chosen: Option<AddonId>,
    /// What Titles are read from now.
    pub in_effect: Option<AddonId>,
    /// The configured Addons that may be chosen, in configured order, disabled
    /// ones included.
    pub choices: Vec<AddonId>,
}

/// Where keeping the Addons in step with the account stands.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddonSyncSnapshot {
    /// The permission.
    pub on: bool,
    /// A first sync waits for **Join** or **Use the account's**.
    pub choice_owed: bool,
    /// A sync is queued or running.
    pub running: bool,
    /// Why the last one did not finish, in the Host's words.
    pub failure: Option<String>,
    /// When one last succeeded in this run, in milliseconds since the epoch.
    pub last_synced: Option<i64>,
    /// What the last one has to say about single Addons.
    pub notices: Vec<Notice>,
}

/// The preference fields a client may see.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreferencesSnapshot {
    /// The Subtitle languages, first the most wanted: up to three, and empty
    /// when the Host follows the file. Language tags by construction, so the wire
    /// cannot carry anything else here (ADR-0041).
    pub subtitle_languages: Vec<Language>,
    /// The Audio languages: the same, for the soundtrack.
    pub audio_languages: Vec<Language>,
    /// The colour the Player draws subtitles in where a track leaves the colour
    /// open. Always a value — white is the default rather than an absence — so a
    /// client never has to invent one (ADR-0024).
    pub subtitle_color: SubtitleColor,
    /// How large the Player draws subtitles, relative to its own size. Always a
    /// value, for the same reason.
    pub subtitle_scale: SubtitleScale,
    /// How much of a Stream the Player keeps read ahead: the time it aims for
    /// and the memory that look-ahead may take. Always values — a Host that has
    /// never been told keeps the default pair (ADR-0026).
    pub stream_buffer: StreamBuffer,
    /// The most disk a playing torrent may take. Always a value: 2 GB for a Host
    /// that has never been told (ADR-0042 §3).
    pub torrent_cache: TorrentCache,
    /// What Play does for a Title's Up next: play it directly, or open the
    /// Streams picker. Always a value — direct is the default, and the choice
    /// governs only Up next, never Resume (#276).
    pub up_next_playback: UpNextPlayback,
    /// Whether the Host advances on its own to a Title's Up next after a short
    /// countdown when an episode's Stream ends, or waits until someone asks.
    /// Always a value — on is the default (#302, #314).
    pub autoplay: bool,
    /// Whether anime ids (`kitsu:`, `mal:`, `anilist:`, `anidb:`) may be looked
    /// up through ARM when a Title is opened. Always a value — on is the
    /// default (ADR-0049).
    pub arm_enabled: bool,
    pub show_addon_text: bool,
    /// Whether the Title page draws its cast row, and *More like this*. Both on
    /// by default.
    pub show_cast: bool,
    pub show_more_like_this: bool,
    /// The most the Stream buffer and the Torrent cache may be on this Host's
    /// device; absent on a computer, which has no ceiling but each
    /// preference's own range (ADR-0058 §3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ceilings: Option<DeviceLimits>,
}

/// Where the Host's credentials are held, as the secret store reports itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProtectionSnapshot {
    /// Which backend is actually holding them: the OS keyring, or the owner-only
    /// (0600) file where no keyring exists.
    pub backend: SecretBackend,
    /// Whether a TMDB key is held. A fact about what was set, not the key.
    pub tmdb_held: bool,
    /// Whether a Stremio account is signed in — a fact about what was set, not
    /// the `authKey`, and what the interface reads as "sync is on" (#30).
    pub stremio_held: bool,
}

impl Snapshot {
    /// Build the Snapshot for a state. Pure: the same state, cached Titles,
    /// revision and picture always build the same Snapshot.
    ///
    /// `cached` is the Host's cached Titles, which is where Continue watching's
    /// Up next is read from; it is not state, so a cached Title gaining episodes
    /// moves the row without an Action (#274, ADR-0038).
    ///
    /// `autoplay` is the countdown the Host is running, read off its clock at
    /// the moment of the build: it is the Host's own record beside the state, not
    /// part of it (ADR-0040).
    ///
    /// `picture` is the Player's answer to where it draws: a fact about the
    /// machine the Host was built on, like which backend holds a credential, and
    /// not something any Action changes.
    // Each is something a Snapshot is read off that the state does not hold.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn build(
        state: &State,
        cached: &[CachedTitle],
        links: &[TitleLink],
        revision: u64,
        picture: Picture,
        serving: Option<&Serving>,
        autoplay: Option<AutoplaySnapshot>,
        host_version: Option<&str>,
        addon_sync: AddonSyncSnapshot,
    ) -> Self {
        let mut playback = state.playback().snapshot(picture);
        playback.autoplay = autoplay;
        let continue_watching = crate::progress::continue_watching(state.watch(), cached)
            .into_iter()
            .map(|mut entry| {
                entry.aliases = known_aliases(entry.title.r#type(), entry.title.id(), links);
                entry
            })
            .collect();
        let watch_progress = state
            .watch()
            .iter()
            .map(|progress| {
                let mut entry = progress.resume_entry();
                // The player's opening draws from these.
                crate::progress::fill_art(&mut entry.title, cached);
                entry.aliases = known_aliases(entry.title.r#type(), entry.title.id(), links);
                entry
            })
            .collect();

        Self {
            revision,
            profiles: Vec::new(),
            open_profile: None,
            sign_in_again_to_switch: false,
            library_revision: 0,
            account_revision: 0,
            playback,
            preferences: PreferencesSnapshot {
                subtitle_languages: state.preferences().subtitle_languages().to_vec(),
                audio_languages: state.preferences().audio_languages().to_vec(),
                subtitle_color: state.preferences().subtitle_color().clone(),
                subtitle_scale: state.preferences().subtitle_scale(),
                stream_buffer: state.preferences().stream_buffer(),
                torrent_cache: state.preferences().torrent_cache(),
                up_next_playback: state.preferences().up_next_playback(),
                autoplay: state.preferences().autoplay(),
                arm_enabled: state.preferences().arm_enabled(),
                show_addon_text: state.preferences().show_addon_text(),
                show_cast: state.preferences().show_cast(),
                show_more_like_this: state.preferences().show_more_like_this(),
                ceilings: state.limits(),
            },
            mode: ModeSnapshot::of(state.modes(), state.preferences().mode()),
            addons: state
                .addons()
                .iter()
                .map(AddonSnapshot::from_addon)
                .collect(),
            // Keep the stored preference when its Addon is disabled, but hide
            // it from the published Snapshot so no client draws a Home hero
            // from a disabled Addon; re-enabling restores it (ADR-0044 §2).
            featured_catalog: state
                .preferences()
                .featured_catalog()
                .filter(|featured| state.is_addon_enabled(&featured.addon))
                .cloned(),
            metadata_source: MetadataSourceSnapshot {
                chosen: state.preferences().metadata_source().cloned(),
                in_effect: state.metadata_source().map(|addon| addon.id().clone()),
                choices: state
                    .addons()
                    .iter()
                    .filter(|addon| addon.manifest().can_be_metadata_source())
                    .map(|addon| addon.id().clone())
                    .collect(),
            },
            protection: ProtectionSnapshot {
                backend: state.protection().backend,
                tmdb_held: state.protection().tmdb_held,
                stremio_held: state.protection().stremio_held,
            },
            addon_sync,
            continue_watching,
            watch_progress,
            devices: state
                .devices()
                .iter()
                .map(|device| device.summary())
                .collect(),
            pairing_code: state.pairing().clone(),
            address: serving.map(|serving| serving.address.clone()),
            other_addresses: serving
                .map(|serving| serving.other_addresses.clone())
                .unwrap_or_default(),
            named_address: serving.and_then(|serving| serving.named_address.clone()),
            firewall_command: serving.and_then(|serving| serving.firewall_command.clone()),
            on_windows: serving.is_some_and(|serving| serving.on_windows),
            host_version: host_version.map(str::to_owned),
        }
    }

    /// Take out everything that is a profile's, for a Host with none open
    /// (ADR-0063 §2). Every field is named, so that a new one has to be judged
    /// here.
    pub(crate) fn redact(&mut self) {
        let Self {
            // Counters, the chooser, the device and the machine: these stay.
            revision: _,
            library_revision: _,
            account_revision: _,
            profiles: _,
            open_profile: _,
            sign_in_again_to_switch: _,
            mode: _,
            protection: _,
            devices: _,
            pairing_code: _,
            address: _,
            other_addresses: _,
            named_address: _,
            firewall_command: _,
            on_windows: _,
            host_version: _,
            // A profile's.
            playback,
            preferences,
            addons,
            featured_catalog,
            metadata_source,
            addon_sync,
            continue_watching,
            watch_progress,
        } = self;
        let mut idle = PlaybackSession::idle().snapshot(playback.picture);
        idle.lacks = std::mem::take(&mut playback.lacks);
        *playback = idle;
        preferences.redact();
        addons.clear();
        *featured_catalog = None;
        *metadata_source = MetadataSourceSnapshot {
            chosen: None,
            in_effect: None,
            choices: Vec::new(),
        };
        *addon_sync = AddonSyncSnapshot::default();
        continue_watching.clear();
        watch_progress.clear();
    }
}

impl PreferencesSnapshot {
    /// The profile's preferences read as their defaults; the device's stay.
    fn redact(&mut self) {
        let unset = Preferences::new();
        let Self {
            stream_buffer: _,
            torrent_cache: _,
            arm_enabled: _,
            ceilings: _,
            subtitle_languages,
            audio_languages,
            subtitle_color,
            subtitle_scale,
            up_next_playback,
            autoplay,
            show_addon_text,
            show_cast,
            show_more_like_this,
        } = self;
        *subtitle_languages = unset.subtitle_languages().to_vec();
        *audio_languages = unset.audio_languages().to_vec();
        *subtitle_color = unset.subtitle_color().clone();
        *subtitle_scale = unset.subtitle_scale();
        *up_next_playback = unset.up_next_playback();
        *autoplay = unset.autoplay();
        *show_addon_text = unset.show_addon_text();
        *show_cast = unset.show_cast();
        *show_more_like_this = unset.show_more_like_this();
    }
}
