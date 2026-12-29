//! The committed JSON the clients' types are checked against
//! (`src/core/wireContract.test.ts` reads the same files).
//!
//! Every value here is a struct literal with no `..`, so a new field does not
//! compile until it has a value, and every enum goes through [`every_variant`],
//! so a new variant does not compile either.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::account::StremioAccount;
use crate::limits::DeviceLimits;
use crate::secret::InvalidStremioLogin;
use crate::*;

/// One value per variant. The same list makes the values and an exhaustive
/// `match`, so a variant cannot be added to one without the other.
macro_rules! every_variant {
    ($($pattern:pat => $value:expr),+ $(,)?) => {{
        let values = vec![$($value),+];
        let mut each = values.iter();
        $(assert!(matches!(each.next(), Some($pattern)), "a value under another variant's name");)+
        if let Some(value) = values.first() {
            match value {
                $($pattern => {})+
            }
        }
        values
    }};
}

/// Compare a value with its committed file, or rewrite the file when asked to.
fn check<T: Serialize>(name: &str, value: &T) {
    let path = format!(
        "{}/../../src/core/testing/wire/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let written = serde_json::to_string_pretty(value).expect("it serializes") + "\n";
    if std::env::var_os("UPDATE_WIRE_FIXTURES").is_some() {
        std::fs::write(&path, &written).expect("the fixture can be written");
    }
    let committed = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        committed == written,
        "src/core/testing/wire/{name}.json is not what the Host writes. If the change is meant, \
         regenerate with `UPDATE_WIRE_FIXTURES=1 cargo test -p host-core wire_fixtures`, then \
         make `pnpm typecheck` and `pnpm test` agree.\nThe Host writes:\n{written}"
    );
}

fn named() -> Named {
    Named {
        id: addon_id(),
        name: "Example".into(),
    }
}

#[test]
fn a_full_snapshot() {
    check("snapshot-full", &full_snapshot());
}

#[test]
fn a_minimal_snapshot() {
    check("snapshot-minimal", &minimal_snapshot());
}

#[test]
fn a_response() {
    let response = Response {
        snapshots: vec![minimal_snapshot()],
        answer: Some(Answer::Title(Box::new(title()))),
    };
    check("response", &response);
}

#[test]
fn every_answer() {
    let answers = every_variant![
        Answer::Catalogs(_) => Answer::Catalogs(vec![CatalogRow {
            addon: addon_id(),
            r#type: "movie".into(),
            id: "top".into(),
            name: "Popular".into(),
            sent: 2,
            metas: vec![meta_preview(), sparse_meta_preview()],
            failure: Some(ActionError::Fetch { detail: "timed out".into() }),
        }]),
        Answer::Discover(_) => Answer::Discover(vec![DiscoverRow {
            r#type: "movie".into(),
            sent: 1,
            metas: vec![meta_preview()],
            failure: None,
        }]),
        Answer::Search(_) => Answer::Search(SearchRow {
            r#type: "series".into(),
            sent: 0,
            metas: Vec::new(),
            failure: Some(ActionError::NoTmdbCredential),
        }),
        Answer::Title(_) => Answer::Title(Box::new(title())),
        Answer::Revision(_) => Answer::Revision(Box::new(title())),
        Answer::Streams(_) => Answer::Streams(vec![addon_streams()]),
        Answer::StreamsSoFar(_) => Answer::StreamsSoFar(StreamsSoFar {
            video: video_ref(),
            groups: vec![addon_streams()],
            waiting: vec![addon_id()],
        }),
        Answer::Preview { .. } => Answer::Preview {
            at: 12.5,
            image: Some("data:image/jpeg;base64,AAAA".into()),
        },
        Answer::Library(_) => Answer::Library(Library {
            entries: vec![LibraryEntry {
                id: "tt0903747".into(),
                name: "A Series".into(),
                r#type: "series".into(),
                poster: Some("https://example.com/poster.jpg".into()),
                poster_shape: Some("poster".into()),
                mtime: 1_700_000_000_000,
                video_id: Some("tt0903747:1:1".into()),
                position: Some(61.5),
                duration: Some(2700.0),
                continue_watching: true,
                aliases: vec!["tmdb:1396".into()],
            }],
            failure: Some(ActionError::Library { detail: "the session expired".into() }),
        }),
        Answer::StremioAccount(_) => Answer::StremioAccount(StremioAccount {
            name: None,
            email: Some("someone@example.org".into()),
            avatar: Some("https://example.com/avatar.png".into()),
            additional_profile: true,
        }),
        Answer::StremioCode(_) => Answer::StremioCode(StremioCode {
            code: "AB12".into(),
            link: "https://link.example.com/AB12".into(),
            wait_seconds: 300,
        }),
        Answer::AddonSyncPreview(_) => Answer::AddonSyncPreview(Preview {
            coming_in: vec![named()],
            going_out: vec![named()],
            only_here: vec![named()],
        }),
        Answer::Paired { .. } => Answer::Paired {
            device: device(),
            token: DeviceToken::parse(&"a".repeat(43)).expect("a token"),
        },
    ];
    check("answers", &answers);
}

#[test]
fn every_refusal() {
    use ActionError as E;

    let text = || "text".to_owned();
    let refusals = every_variant![
        E::Malformed { .. } => E::Malformed { detail: text() },
        E::UnsupportedVersion { .. } => E::UnsupportedVersion { got: 1, supported: ACTION_VERSION },
        E::InvalidLanguage(_) => E::InvalidLanguage(InvalidLanguage { language: text() }),
        E::DuplicateLanguage(_) => E::DuplicateLanguage(DuplicateLanguage { language: text() }),
        E::TooManyLanguages(_) => E::TooManyLanguages(TooManyLanguages { count: 4, max: 3 }),
        E::InvalidSubtitleColor(_) => E::InvalidSubtitleColor(InvalidSubtitleColor { color: text() }),
        E::InvalidSubtitleScale(_) => E::InvalidSubtitleScale(InvalidSubtitleScale { scale: text() }),
        E::InvalidStreamBuffer(_) => E::InvalidStreamBuffer(InvalidStreamBuffer { detail: text() }),
        E::InvalidTorrentCache(_) => E::InvalidTorrentCache(InvalidTorrentCache { detail: text() }),
        E::InvalidMode(_) => E::InvalidMode(InvalidMode { detail: text() }),
        E::InvalidManifestUrl(_) => E::InvalidManifestUrl(InvalidManifestUrl { url: text() }),
        E::InvalidAddonId(_) => E::InvalidAddonId(InvalidAddonId { id: text() }),
        E::InvalidTmdbKey(_) => E::InvalidTmdbKey(InvalidTmdbKey { detail: "text" }),
        E::InvalidCatalogRef(_) => E::InvalidCatalogRef(InvalidCatalogRef { which: "type", value: text() }),
        E::InvalidTitleRef(_) => E::InvalidTitleRef(InvalidTitleRef { which: "type", value: text() }),
        E::InvalidVideoRef(_) => E::InvalidVideoRef(InvalidVideoRef { which: "type", value: text() }),
        E::InvalidSeekTarget(_) => E::InvalidSeekTarget(InvalidSeekTarget { seconds: text() }),
        E::InvalidPreviewAt(_) => E::InvalidPreviewAt(InvalidPreviewAt { seconds: text() }),
        E::InvalidSpeed(_) => E::InvalidSpeed(InvalidSpeed { rate: text() }),
        E::InvalidVolume(_) => E::InvalidVolume(InvalidVolume { level: text() }),
        E::InvalidSubtitleDelay(_) => E::InvalidSubtitleDelay(InvalidSubtitleDelay { seconds: text() }),
        E::InvalidAspect(_) => E::InvalidAspect(InvalidAspect { value: text() }),
        E::InvalidCrop(_) => E::InvalidCrop(InvalidCrop { crop: text() }),
        E::Manifest { .. } => E::Manifest { detail: text() },
        E::Fetch { .. } => E::Fetch { detail: text() },
        E::UnknownAddon { .. } => E::UnknownAddon { id: text() },
        E::AddonDisabled { .. } => E::AddonDisabled { id: text() },
        E::NotAMetadataSource { .. } => E::NotAMetadataSource { id: text() },
        E::UnknownCatalog { .. } => E::UnknownCatalog { addon: addon_id(), catalog: catalog_ref() },
        E::UnknownTitle { .. } => E::UnknownTitle { addon: addon_id(), title: title_ref() },
        E::NotDiscoveredTitle { .. } => E::NotDiscoveredTitle { detail: text() },
        E::InvalidDiscover { .. } => E::InvalidDiscover { detail: text() },
        E::InvalidSearch { .. } => E::InvalidSearch { detail: text() },
        E::NoTmdbCredential => E::NoTmdbCredential,
        E::TmdbKeyRefused => E::TmdbKeyRefused,
        E::Tmdb { .. } => E::Tmdb { detail: text() },
        E::UnknownTrack { .. } => E::UnknownTrack { control: Control::AudioTrack, id: 7 },
        E::UnknownChapter { .. } => E::UnknownChapter { index: 7 },
        E::InvalidPosition { .. } => E::InvalidPosition { id: text(), position: 7, count: 2 },
        E::NoNextEpisode { .. } => E::NoNextEpisode { detail: text() },
        E::NoPreviousEpisode { .. } => E::NoPreviousEpisode { detail: text() },
        E::NoUpNext { .. } => E::NoUpNext { detail: text() },
        E::NotOnContinueWatching { .. } => E::NotOnContinueWatching { detail: text() },
        E::NoUpNextStream { .. } => E::NoUpNextStream { detail: text() },
        E::NoProgress { .. } => E::NoProgress { video: video_ref() },
        E::Extra { .. } => E::Extra { detail: text() },
        E::Query { .. } => E::Query { detail: text() },
        E::Catalog { .. } => E::Catalog { detail: text() },
        E::Meta { .. } => E::Meta { detail: text() },
        E::Stream { .. } => E::Stream { detail: text() },
        E::Subtitles { .. } => E::Subtitles { detail: text() },
        E::Unplayable(_) => E::Unplayable(Unplayable { detail: text() }),
        E::NothingPlaying { .. } => E::NothingPlaying { control: Control::Pause },
        E::MissingControl { .. } => E::MissingControl { control: PlayerControl::Autocrop },
        E::Playback { .. } => E::Playback { detail: text() },
        E::Store { .. } => E::Store { detail: text() },
        E::Secret { .. } => E::Secret { detail: text() },
        E::InvalidStremioLogin(_) => E::InvalidStremioLogin(InvalidStremioLogin { detail: "text" }),
        E::SyncUnavailable => E::SyncUnavailable,
        E::SignOutWhilePlaying => E::SignOutWhilePlaying,
        E::AddonsNotAllowed => E::AddonsNotAllowed,
        E::NoProfileOpen => E::NoProfileOpen,
        E::UnknownProfile => E::UnknownProfile,
        E::PinNeeded => E::PinNeeded,
        E::PinNotAccepted => E::PinNotAccepted,
        E::ProfileNotEntered => E::ProfileNotEntered,
        E::ProfileNeedsInternet => E::ProfileNeedsInternet,
        E::SignInAgainToSwitch => E::SignInAgainToSwitch,
        E::SwitchWhilePlaying => E::SwitchWhilePlaying,
        E::ProfileCheckRunning => E::ProfileCheckRunning,
        E::ProfileChanged => E::ProfileChanged,
        E::Sync { .. } => E::Sync { detail: text() },
        E::Library { .. } => E::Library { detail: text() },
        E::UnsaveableTitle { .. } => E::UnsaveableTitle { title: TitleRef { r#type: text(), id: text() } },
        E::InvalidPairingCode(_) => E::InvalidPairingCode(InvalidPairingCode { code: text() }),
        E::InvalidDeviceId(_) => E::InvalidDeviceId(InvalidDeviceId { id: text() }),
        E::InvalidDeviceName(_) => E::InvalidDeviceName(InvalidDeviceName { name: text() }),
        E::Pairing => E::Pairing,
        E::UnknownDevice { .. } => E::UnknownDevice { id: text() },
        E::Unpaired => E::Unpaired,
        E::AlreadyPaired => E::AlreadyPaired,
        E::TooManyQuestions { .. } => E::TooManyQuestions { limit: 8 },
    ];
    // The window does not name this one yet: it goes in with the profile
    // screen (#598), which takes this line out.
    let mut refusals = refusals;
    refusals.retain(|refusal| !matches!(refusal, E::AddonsNotAllowed));
    check("refusals", &refusals);
}

/// The enums a full Snapshot can only show one variant of.
#[test]
fn every_nested_variant() {
    use PlaybackState as S;

    let mut names: BTreeMap<&str, serde_json::Value> = BTreeMap::new();
    let mut add = |name, values: serde_json::Result<serde_json::Value>| {
        names.insert(name, values.expect("it serializes"));
    };

    add(
        "playbackState",
        serde_json::to_value(every_variant![
            S::Idle => S::Idle,
            S::Opening => S::Opening,
            S::Playing => S::Playing,
            S::Paused => S::Paused,
            S::Ended => S::Ended,
        ]),
    );
    {
        use NoticeReason as N;
        add(
            "noticeReason",
            serde_json::to_value(every_variant![
                N::ThisMachineOnly => N::ThisMachineOnly,
                N::NotSent => N::NotSent,
                N::UnusableAddress => N::UnusableAddress,
                N::NoUsableId => N::NoUsableId,
                N::RepeatedId => N::RepeatedId,
                N::Protected => N::Protected,
                N::ReadOnly => N::ReadOnly,
                N::NotFetched => N::NotFetched,
            ]),
        );
    }
    add(
        "ratingSource",
        serde_json::to_value(every_variant![
            RatingSource::Imdb => RatingSource::Imdb,
            RatingSource::Tomatoes => RatingSource::Tomatoes,
            RatingSource::TomatoesAudience => RatingSource::TomatoesAudience,
            RatingSource::Metacritic => RatingSource::Metacritic,
            RatingSource::Letterboxd => RatingSource::Letterboxd,
            RatingSource::Rogerebert => RatingSource::Rogerebert,
            RatingSource::Trakt => RatingSource::Trakt,
            RatingSource::Tmdb => RatingSource::Tmdb,
            RatingSource::Mal => RatingSource::Mal,
        ]),
    );
    add(
        "picture",
        serde_json::to_value(every_variant![
            Picture::InWindow => Picture::InWindow,
            Picture::OwnWindow => Picture::OwnWindow,
            Picture::Nowhere => Picture::Nowhere,
        ]),
    );
    add(
        "trackKind",
        serde_json::to_value(every_variant![
            TrackKind::Audio => TrackKind::Audio,
            TrackKind::Subtitle => TrackKind::Subtitle,
        ]),
    );
    add(
        "torrentPhase",
        serde_json::to_value(every_variant![
            TorrentPhase::Finding => TorrentPhase::Finding,
            TorrentPhase::Fetching => TorrentPhase::Fetching,
        ]),
    );
    add(
        "secretBackend",
        serde_json::to_value(every_variant![
            SecretBackend::Keyring => SecretBackend::Keyring,
            SecretBackend::File => SecretBackend::File,
        ]),
    );
    add(
        "upNextPlayback",
        serde_json::to_value(every_variant![
            UpNextPlayback::Direct => UpNextPlayback::Direct,
            UpNextPlayback::Picker => UpNextPlayback::Picker,
        ]),
    );
    add(
        "playerControl",
        serde_json::to_value(every_variant![
            PlayerControl::Crop => PlayerControl::Crop,
            PlayerControl::Autocrop => PlayerControl::Autocrop,
            PlayerControl::Aspect => PlayerControl::Aspect,
            PlayerControl::SubtitleDelay => PlayerControl::SubtitleDelay,
            PlayerControl::Speed => PlayerControl::Speed,
            PlayerControl::Volume => PlayerControl::Volume,
            PlayerControl::Chapters => PlayerControl::Chapters,
            PlayerControl::SeekPreview => PlayerControl::SeekPreview,
        ]),
    );
    add(
        "control",
        serde_json::to_value(every_variant![
            Control::Pause => Control::Pause,
            Control::Seek => Control::Seek,
            Control::Stop => Control::Stop,
            Control::AudioTrack => Control::AudioTrack,
            Control::SubtitleTrack => Control::SubtitleTrack,
            Control::SubtitleDelay => Control::SubtitleDelay,
            Control::Speed => Control::Speed,
            Control::Volume => Control::Volume,
            Control::Mute => Control::Mute,
            Control::Chapter => Control::Chapter,
            Control::Crop => Control::Crop,
            Control::Autocrop => Control::Autocrop,
            Control::Aspect => Control::Aspect,
            Control::NextEpisode => Control::NextEpisode,
            Control::PreviousEpisode => Control::PreviousEpisode,
            Control::SwitchStream => Control::SwitchStream,
        ]),
    );
    add(
        "playback",
        serde_json::to_value(every_variant![
            Playback::Direct { .. } => Playback::Direct { url: "https://example.com/film.mkv".into() },
            Playback::Torrent { .. } => Playback::Torrent {
                info_hash: info_hash(),
                file_idx: None,
                sources: Vec::new(),
            },
            Playback::Unsupported { .. } => Playback::Unsupported { location: "ytId".into() },
        ]),
    );
    add(
        "titleKey",
        serde_json::to_value(every_variant![
            TitleKey::Tmdb { .. } => TitleKey::Tmdb { id: 1396 },
            TitleKey::Addon { .. } => TitleKey::Addon { addon: addon_id(), id: "tt0903747".into() },
        ]),
    );
    add(
        "autoplay",
        serde_json::to_value(
            every_variant![
                AutoplayPhase::Countdown { .. } => AutoplayPhase::Countdown { remaining: 7.5, duration: 10.0 },
                AutoplayPhase::UnattendedLimit {} => AutoplayPhase::UnattendedLimit {},
                AutoplayPhase::NoStream { .. } => AutoplayPhase::NoStream { detail: "no candidate".into() },
            ]
            .into_iter()
            .map(autoplay)
            .collect::<Vec<_>>(),
        ),
    );
    add(
        "crop",
        serde_json::to_value(every_variant![
            Crop::Off => Crop::Off,
            Crop::Rectangle { .. } => Crop::Rectangle { width: 1920, height: 800, x: 0, y: 140 },
        ]),
    );
    add(
        "aspect",
        serde_json::to_value(every_variant![
            Aspect::Source => Aspect::Source,
            Aspect::Ratio { .. } => Aspect::Ratio { value: 2.35 },
        ]),
    );
    check("variants", &names);
}

/// A Host with none open holds no profile's data, and this is the second lock:
/// a Snapshot full of it says none of it.
#[test]
fn a_redacted_snapshot_keeps_nothing_of_a_profile() {
    let full = full_snapshot();
    let mut said = full.clone();

    said.redact();

    let defaults = minimal_snapshot();
    assert_eq!(said.playback.picture, full.playback.picture);
    assert_eq!(said.playback.lacks, full.playback.lacks);
    said.playback.picture = defaults.playback.picture;
    said.playback.lacks.clear();
    assert_eq!(said.playback, defaults.playback);
    let preferences = &said.preferences;
    assert!(preferences.subtitle_languages.is_empty());
    assert!(preferences.audio_languages.is_empty());
    assert_eq!(preferences.subtitle_color, SubtitleColor::default());
    assert_eq!(preferences.subtitle_scale, SubtitleScale::default());
    assert_eq!(preferences.up_next_playback, UpNextPlayback::default());
    assert!(preferences.autoplay && preferences.show_cast);
    assert!(preferences.show_more_like_this && !preferences.show_addon_text);
    assert_eq!(preferences.stream_buffer, full.preferences.stream_buffer);
    assert_eq!(preferences.ceilings, full.preferences.ceilings);
    assert!(said.addons.is_empty());
    assert_eq!(said.featured_catalog, None);
    assert_eq!(said.metadata_source, defaults.metadata_source);
    assert_eq!(said.addon_sync, AddonSyncSnapshot::default());
    assert!(said.continue_watching.is_empty());
    assert!(said.watch_progress.is_empty());
    assert_eq!(said.profiles, full.profiles);
    assert_eq!(said.devices, full.devices);
}

fn full_snapshot() -> Snapshot {
    Snapshot {
        revision: 42,
        library_revision: 2,
        account_revision: 1_700_000_000_000,
        profiles: vec![ProfileSnapshot {
            id: ProfileId::parse("0123456789abcdef01234567").expect("an id"),
            name: "Ada".into(),
            has_pin: true,
            can_manage_addons: false,
        }],
        open_profile: ProfileId::parse("0123456789abcdef01234567"),
        sign_in_again_to_switch: true,
        playback: PlaybackSnapshot {
            state: PlaybackState::Playing,
            picture: Picture::InWindow,
            failure: Some("the Stream stopped answering".into()),
            now_playing: Some(NowPlaying {
                video: video_ref(),
                addon: addon_id(),
                name: Some("1080p".into()),
                description: Some("a release".into()),
                filename: Some("episode.mkv".into()),
                binge_group: Some("example-1080p".into()),
            }),
            episode: Some(Episode {
                season: 1,
                episode: 1,
            }),
            position: Some(61.5),
            duration: Some(2700.0),
            buffered: Some(Buffered {
                start: 60.0,
                end: 360.0,
            }),
            stalled: true,
            torrent: Some(TorrentStatus {
                phase: TorrentPhase::Fetching,
                peers: 12,
                rate: 1_500_000,
            }),
            tracks: vec![Track {
                id: TrackId::new(1).unwrap(),
                kind: TrackKind::Audio,
                language: Some("en".into()),
                title: Some("Surround".into()),
                codec: Some("aac".into()),
                embedded: true,
                selected: true,
                default: true,
                forced: false,
                hearing_impaired: false,
            }],
            chapters: vec![Chapter {
                index: 0,
                title: Some("Opening".into()),
                time: 0.0,
            }],
            chapter: Some(0),
            speed: Some(1.25),
            volume: Some(80.0),
            muted: Some(false),
            subtitle_delay: Some(-0.5),
            crop: Some(CropRectangle {
                width: 1920,
                height: 800,
                x: 0,
                y: 140,
            }),
            aspect: Some(Aspect::Ratio { value: 2.35 }),
            resolution: Some(VideoSize {
                width: 1920,
                height: 1080,
            }),
            statistics: Some(Statistics {
                bitrate: Some(8_000_000),
                dropped_frames: Some(3),
                hardware_decode: Some("vaapi".into()),
            }),
            autoplay: Some(autoplay(AutoplayPhase::Countdown {
                remaining: 7.5,
                duration: 10.0,
            })),
            // What a computer's Player never says, filled so that the full
            // twin covers the field.
            lacks: vec![PlayerControl::Autocrop, PlayerControl::SeekPreview],
        },
        preferences: PreferencesSnapshot {
            subtitle_languages: vec![language("pt-BR")],
            audio_languages: vec![language("en")],
            subtitle_color: SubtitleColor::parse("#FFFF00").expect("a colour"),
            subtitle_scale: SubtitleScale::parse(1.5).expect("a size"),
            stream_buffer: StreamBuffer::parse(300, 512).expect("a buffer"),
            torrent_cache: TorrentCache::parse(2000).expect("a cache"),
            up_next_playback: UpNextPlayback::Picker,
            autoplay: true,
            arm_enabled: true,
            show_addon_text: true,
            show_cast: true,
            show_more_like_this: true,
            ceilings: Some(DeviceLimits::for_memory(2_000_000_000)),
        },
        mode: Some(ModeSnapshot {
            offered: vec![Mode::Full, Mode::Receiver],
            chosen: Some(Mode::Receiver),
        }),
        addons: vec![AddonSnapshot {
            id: addon_id(),
            name: "Example".into(),
            version: "1.0.0".into(),
            resources: vec![Resource {
                name: "stream".into(),
                types: Some(vec!["movie".into()]),
                id_prefixes: Some(vec!["tt".into()]),
            }],
            types: vec!["movie".into()],
            catalogs: vec![Catalog {
                r#type: "movie".into(),
                id: "top".into(),
                name: "Popular".into(),
                extra: vec![ExtraProp {
                    name: "genre".into(),
                    is_required: true,
                    options: vec!["Drama".into()],
                }],
            }],
            id_prefixes: vec!["tt".into()],
            behavior_hints: BehaviorHints {
                configurable: true,
                configuration_required: false,
            },
            logo: Some("https://example.com/logo.png".into()),
            enabled: true,
        }],
        featured_catalog: Some(FeaturedCatalog {
            addon: addon_id(),
            catalog: catalog_ref(),
        }),
        metadata_source: MetadataSourceSnapshot {
            chosen: Some(addon_id()),
            in_effect: Some(addon_id()),
            choices: vec![addon_id()],
        },
        addon_sync: AddonSyncSnapshot {
            on: true,
            choice_owed: true,
            running: true,
            failure: Some("Stremio could not be reached.".into()),
            last_synced: Some(1_700_000_000_000),
            notices: vec![Notice {
                id: Some(addon_id()),
                name: "Example".into(),
                reason: NoticeReason::NotFetched,
            }],
        },
        protection: ProtectionSnapshot {
            backend: SecretBackend::Keyring,
            tmdb_held: true,
            stremio_held: true,
        },
        continue_watching: vec![ContinueEntry {
            video: video(),
            title: title_stub(),
            position: Some(61.5),
            duration: Some(2700.0),
            watched: false,
            up_next: true,
            aliases: vec!["kitsu:1".into()],
        }],
        watch_progress: vec![ResumeEntry {
            video: video(),
            title: title_stub(),
            position: Some(61.5),
            duration: Some(2700.0),
            watched: false,
            aliases: vec!["kitsu:1".into()],
        }],
        devices: vec![device()],
        pairing_code: pairing_code(),
        address: Some("192.0.2.1:8090".into()),
        other_addresses: vec!["198.51.100.1:8090".into()],
        named_address: Some("host.local:8090".into()),
        firewall_command: Some("sudo ufw allow 8090/tcp".into()),
        on_windows: true,
        host_version: Some("0.1.0".into()),
    }
}

fn minimal_snapshot() -> Snapshot {
    Snapshot {
        revision: 0,
        library_revision: 0,
        account_revision: 0,
        profiles: Vec::new(),
        open_profile: None,
        sign_in_again_to_switch: false,
        playback: PlaybackSnapshot {
            state: PlaybackState::Idle,
            picture: Picture::Nowhere,
            failure: None,
            now_playing: None,
            episode: None,
            position: None,
            duration: None,
            buffered: None,
            stalled: false,
            torrent: None,
            tracks: Vec::new(),
            chapters: Vec::new(),
            chapter: None,
            speed: None,
            volume: None,
            muted: None,
            subtitle_delay: None,
            crop: None,
            aspect: None,
            resolution: None,
            statistics: None,
            autoplay: None,
            lacks: Vec::new(),
        },
        preferences: PreferencesSnapshot {
            subtitle_languages: Vec::new(),
            audio_languages: Vec::new(),
            subtitle_color: SubtitleColor::default(),
            subtitle_scale: SubtitleScale::default(),
            stream_buffer: StreamBuffer::default(),
            torrent_cache: TorrentCache::default(),
            up_next_playback: UpNextPlayback::Direct,
            autoplay: false,
            arm_enabled: false,
            show_addon_text: false,
            show_cast: false,
            show_more_like_this: false,
            ceilings: None,
        },
        mode: None,
        addons: Vec::new(),
        featured_catalog: None,
        metadata_source: MetadataSourceSnapshot {
            chosen: None,
            in_effect: None,
            choices: Vec::new(),
        },
        addon_sync: AddonSyncSnapshot::default(),
        protection: ProtectionSnapshot {
            backend: SecretBackend::File,
            tmdb_held: false,
            stremio_held: false,
        },
        continue_watching: Vec::new(),
        watch_progress: Vec::new(),
        devices: Vec::new(),
        pairing_code: pairing_code(),
        address: None,
        other_addresses: Vec::new(),
        named_address: None,
        firewall_command: None,
        on_windows: false,
        host_version: None,
    }
}

fn addon_id() -> AddonId {
    AddonId::parse("org.example.addon").expect("an id")
}

fn catalog_ref() -> CatalogRef {
    CatalogRef::parse("movie", "top").expect("a catalog")
}

fn title_ref() -> TitleRef {
    TitleRef::parse("series", "tt0903747").expect("a Title")
}

fn video_ref() -> VideoRef {
    VideoRef::parse("series", "tt0903747:1:1").expect("a Video")
}

fn language(tag: &str) -> Language {
    Language::parse(tag).expect("a tag")
}

fn pairing_code() -> PairingCode {
    PairingCode::parse("4K7Q2M").expect("a code")
}

fn info_hash() -> InfoHash {
    InfoHash::parse("0123456789abcdef0123456789abcdef01234567").expect("an infoHash")
}

fn device() -> DeviceSummary {
    DeviceSummary {
        id: DeviceId::parse("device-1").expect("an id"),
        name: DeviceName::parse("Phone").expect("a name"),
        paired_at: 1_700_000_000_000,
        last_connected_at: Some(1_700_000_100_000),
    }
}

fn autoplay(phase: AutoplayPhase) -> AutoplaySnapshot {
    AutoplaySnapshot {
        next: UpNextEpisode {
            title: title_ref(),
            video: video_ref(),
            episode: Episode {
                season: 1,
                episode: 2,
            },
            name: Some("Second".into()),
            still: Some("https://example.com/still.jpg".into()),
        },
        phase,
    }
}

fn video() -> Video {
    Video {
        id: "tt0903747:1:1".into(),
        name: Some("First".into()),
        season: Some(1),
        episode: Some(1),
        thumbnail: Some("https://example.com/still.jpg".into()),
        air_date: Some("2008-01-20".into()),
        description: Some("It begins.".into()),
    }
}

fn title_stub() -> TitleStub {
    TitleStub::parse(&TitleCard {
        addon: Some(addon_id()),
        id: "tt0903747".into(),
        r#type: "series".into(),
        name: "A Series".into(),
        poster: Some("https://example.com/poster.jpg".into()),
        background: Some("https://example.com/background.jpg".into()),
        logo: Some("https://example.com/logo.png".into()),
    })
    .expect("a Title")
}

fn title() -> Title {
    Title {
        addon: Some(addon_id()),
        id: "tt0903747".into(),
        key: TitleKey::Tmdb { id: 1396 },
        r#type: "series".into(),
        name: "A Series".into(),
        poster: Some("https://example.com/poster.jpg".into()),
        background: Some("https://example.com/background.jpg".into()),
        logo: Some("https://example.com/logo.png".into()),
        description: Some("A story.".into()),
        release_info: Some("2008".into()),
        runtime: Some("47 min".into()),
        imdb_rating: Some("9.0".into()),
        genres: vec!["Drama".into()],
        videos: vec![video()],
        ratings: vec![Rating {
            source: RatingSource::Letterboxd,
            value: Score::new(4.2).expect("a score"),
            scale: Score::new(5.0).expect("a scale"),
        }],
        certification: Some("12".into()),
        tagline: Some("A line.".into()),
        cast: vec![Person {
            name: "An Actor".into(),
            character: Some("A Part".into()),
            photo: Some("https://example.com/face.jpg".into()),
            tmdb_id: Some(1),
        }],
        directors: vec![crew("A Director", 2)],
        writers: vec![crew("A Writer", 3)],
    }
}

fn crew(name: &str, tmdb_id: u32) -> Person {
    Person {
        name: name.into(),
        character: None,
        photo: Some("https://example.com/face.jpg".into()),
        tmdb_id: Some(tmdb_id),
    }
}

fn meta_preview() -> MetaPreview {
    MetaPreview {
        id: "tt0133093".into(),
        r#type: "movie".into(),
        name: "A Film".into(),
        poster: Some("https://example.com/poster.jpg".into()),
        poster_shape: Some("poster".into()),
        background: Some("https://example.com/background.jpg".into()),
        logo: Some("https://example.com/logo.png".into()),
        release_info: Some("1999".into()),
        imdb_rating: Some("8.7".into()),
        genres: vec!["Action".into()],
        description: Some("A story.".into()),
    }
}

fn sparse_meta_preview() -> MetaPreview {
    MetaPreview {
        id: "tmdb:1".into(),
        r#type: "movie".into(),
        name: "Another Film".into(),
        poster: None,
        poster_shape: None,
        background: None,
        logo: None,
        release_info: None,
        imdb_rating: None,
        genres: Vec::new(),
        description: None,
    }
}

fn addon_streams() -> AddonStreams {
    AddonStreams {
        addon: addon_id(),
        streams: vec![
            Stream {
                name: Some("1080p".into()),
                description: Some("a release".into()),
                playback: Playback::Torrent {
                    info_hash: info_hash(),
                    file_idx: Some(1),
                    sources: vec!["tracker:udp://example.com:1337".into()],
                },
                filename: Some("episode.mkv".into()),
                binge_group: Some("example-1080p".into()),
                video_size: Some(1_500_000_000),
            },
            Stream {
                name: None,
                description: None,
                playback: Playback::Direct {
                    url: "https://example.com/film.mkv".into(),
                },
                filename: None,
                binge_group: None,
                video_size: None,
            },
        ],
        failure: Some(ActionError::Stream {
            detail: "one item was not a Stream".into(),
        }),
    }
}
